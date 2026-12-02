# HTTP API (design 12) and live events (design 13)

`createApiServer(deps).listen(port)` returns `{ url, close }`. The layer is deliberately thin: it
authenticates, validates, delegates and maps errors; decisions stay in the services.

## Endpoints

| Method | Path | Behavior |
|---|---|---|
| GET | `/api/v1/runtimes` | registered runtimes (no adapter internals) |
| GET | `/api/v1/runtimes/{id}` | one runtime plus its health entry |
| GET | `/api/v1/runtimes/selection` | what the scheduler would pick (`?runtimeType=`, `?skipHealthCheck=`) |
| GET | `/api/v1/runtimes/scores` | the score report: per-runtime dimensions and the comparison |
| GET | `/api/v1/runtimes/config` | the persisted configuration, including the routing rules |
| POST | `/api/v1/runtimes/routing` | `{scoreAware: boolean}` — whether the score may pick the runtime |
| POST | `/api/v1/runtimes/{id}/health-check` | 200 healthy / 503 unhealthy |
| POST | `/api/v1/tasks/{taskId}/executions` | `startTask`: snapshots + run, 201 |
| GET | `/api/v1/executions/{id}` | status, checkpoint, pending approvals, completion gate |
| GET | `/api/v1/executions/{id}/events?since=|Last-Event-ID` | journal replay as unified events |
| GET | `/api/v1/executions/{id}/logs` | the raw journal entries |
| POST | `/api/v1/executions/{id}/changes` | `{patch, commitMessage?, approval?, allowedPaths?}` → apply outcome |
| POST | `/api/v1/executions/{id}/evaluation` | `{checks: [...]}` → evaluation result |
| GET | `/api/v1/executions/{id}/trace` | snapshots, change records and evaluations of the execution |
| GET | `/api/v1/policy-snapshots` | every policy snapshot that was recorded, newest first |
| POST | `/api/v1/executions/{id}/subagents` | spawn a child execution (501 without a subagent manager) |
| GET | `/api/v1/executions/{id}/subagents` | children, lineage and root execution |
| POST | `/api/v1/executions/{id}/cancel` | 202, audited |
| POST | `/api/v1/executions/{id}/retry` | recovery `rebuild`; 409 when recovery decides otherwise |
| POST | `/api/v1/executions/{id}/resume` | 501 unless the runtime can actually resume |
| GET | `/api/v1/executions/{id}/approvals` | pending runtime permission requests |
| GET | `/api/v1/approvals` | the same requests across every live execution — the inbox |
| POST | `/api/v1/approvals/{requestId}/approve` | approve a pending request (design 12.3) |
| POST | `/api/v1/approvals/{requestId}/reject` | reject a pending request (design 12.3) |
| POST | `/api/v1/executions/{id}/approvals/{requestId}` | `{decision: "approve"\|"deny", reason?}` |
| GET | `/api/v1/trace/commits/{sha}` | commit → change record → execution trace |
| GET | `/api/v1/usage` | usage summary and all records |
| GET | `/api/v1/executions/{id}/usage` | one execution's usage, 404 if none |
| GET | `/api/v1/skills` | registered skill versions with `deprecated` flags |
| POST | `/api/v1/skills` | register a manifest (400 invalid, 409 duplicate) |
| GET | `/api/v1/executions/{id}/skills` | skill bindings for the execution |
| GET | `/api/v1/events` | SSE stream, optional `?executionId=` |

`POST /api/v1/tasks/{taskId}/executions` also accepts:

```json
{
  "skills": [{ "skillId": "react-dev", "version": "1.0.0" }],
  "approvedSkills": ["deploy@1.0.0"],
  "runtimeId": "pi-local",
  "evaluationChecks": [
    { "id": "build", "name": "Build", "command": "npm", "args": ["run", "build"] }
  ]
}
```

A denied skill returns **403 `skill_denied`** and no execution is started; a skill needing approval but
absent from `approvedSkills` is also 403.

`runtimeId` names the runtime that runs the task. It is honoured exactly or refused — an unknown id
is an error, never a silent fallback to another runtime. `auto` asks the scheduler to choose
(D-047).

### Request idempotency (DF-1107)

`POST /api/v1/tasks/{taskId}/executions` accepts an `Idempotency-Key` header (the body may carry
`idempotencyKey` instead, for a client that cannot set headers). The key names **one request
intent**:

- The first request with a key starts an execution and answers `201`.
- The same key with the same request answers `200` with the execution the key already produced and
  `idempotentReplay: true`. No second execution is started.
- The same key with a *different* request is `409 idempotency_key_conflict` — answering with either
  request would be a guess.
- Two requests with the same key that arrive at the same time produce one execution; the second
  waits for the first.
- A request without a key starts a new execution every time.

The index lives in `<dataDir>/idempotency.json`, so a key still names the same execution after the
server restarts. An index that cannot be read stops the server at startup rather than letting a
retry start the work twice. A server without the idempotency service answers `501
idempotency_not_configured` instead of ignoring the header.

`evaluationChecks` are the task's acceptance checks. They are declared by the caller, not by the
model: the runtime may run them, but it may not write them. A task without declared checks has no
evidence and its completion gate stays closed (D-049).

## Score-aware routing (DF-1114)

`POST /api/v1/runtimes/routing` takes `{scoreAware: boolean}` and writes the switch to the
persisted configuration; the change is audited like any other configuration change. The answer
reports what the server stored: `{routing: {scoreAware: boolean}}`. A body that is not a boolean is
`400 invalid_body`, and a server without a runtime configuration answers `501`.

The switch is **off by default**, and three more conditions have to hold before a score may pick the
runtime:

- the runtime has at least `MIN_SCORED_EXECUTIONS` (3) recorded executions — a score computed from
  one or two runs describes those runs, it does not rank the runtimes;
- the runtime has a score at all — an unmeasured runtime is not a bad one;
- there is no tie — a tie is not a ranking, so the strategy decides as it did before.

The default runtime still wins over any score: an explicit operator choice beats a number. The tiers
decide first, so a score never pulls work out of a lower tier. When the scores cannot be read the
routing falls back to the strategy instead of failing, and the reason is kept on the scheduler.

## Approvals

`GET /api/v1/approvals` is the inbox: every permission request that is still waiting for an answer,
across all live executions. Each entry names the execution it belongs to and the runtime that waits
for the answer, because the runtime that raised a request is the one that has to receive it.

A runtime that cannot read its own pending list is reported in `warnings`, not as an empty list: a
dropped request is an agent that waits forever while nobody notices.

Only **live** executions appear. A restart empties the sessions, and a request raised by an earlier
process cannot be answered any more — the answer would go to a runtime that no longer holds it.

## Auth

When `token` is configured, every request needs `Authorization: Bearer <token>`; otherwise the
server is open, which is only acceptable on loopback in a lab.

## Live events

The envelope is exactly design 13:

```json
{ "id": "...", "type": "agent.execution.started", "projectId": "...", "executionId": "...",
  "sequence": 3, "timestamp": "...", "data": { } }
```

- Transport is SSE today (`text/event-stream`, `id:` per frame, `retry: 3000`, heartbeat comments).
  WebSocket would carry the same envelope; the client contract does not change.
- The bus is notification only. A reconnecting client replays from the journal with `since` or
  `Last-Event-ID`, which is why the socket is never the source of truth.
- Recent messages are not proof of success; only a terminal status plus evaluation evidence is.

## Deliberate deviations

- Approval resolution follows design 12.3 (`/approvals/{requestId}/approve|reject`). The server finds
  the owning execution from the request id, because the runtime that raised the request is the one
  that has to answer it (D-046). The execution-scoped path
  (`/executions/{id}/approvals/{requestId}`) is still accepted and routes to the same handler.
- `retry` and `resume` both go through `coordinator.recover()`; the plan decides. Resume returns 501
  when the runtime cannot resume rather than silently doing a retry.
- WebSocket is not implemented; live events travel over SSE with the design 13 envelope.
