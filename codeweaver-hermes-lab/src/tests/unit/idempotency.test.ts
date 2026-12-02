import test from "node:test";
import assert from "node:assert/strict";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { AgentRuntimeRegistry } from "../../adapters/runtime-registry.js";
import { createApiServer, type ApiDependencies } from "../../api/app.js";
import { EventBus } from "../../api/event-bus.js";
import { InMemoryJournalStore } from "../../journal/journal.js";
import { ExecutionCoordinator } from "../../orchestrator/execution-coordinator.js";
import {
  IdempotencyError,
  IdempotencyStore,
  fingerprintOf,
  prune
} from "../../persistence/idempotency-store.js";
import {
  IdempotencyConflictError,
  IdempotencyService,
  type IdempotentFacts
} from "../../tasks/idempotency.js";
import type { TaskExecutionService, StartTaskRequest } from "../../tasks/task-execution-service.js";
import { NO_CAPABILITIES, type AgentRuntimeAdapter } from "../../types/adapter.js";

/**
 * The idempotency key (DF-1107).
 *
 * A client that retries a request whose answer it never received must not start a second
 * execution. These tests cover the three things that can go wrong: the key is ignored, the key is
 * honored but the answer is wrong, and the key is honored but only half the time.
 */

interface StartResponse {
  status: number;
  body: {
    execution?: { executionId?: string; runtimeType?: string; status?: string };
    contextSnapshotId?: string;
    policySnapshotId?: string;
    promptSnapshotId?: string;
    idempotentReplay?: boolean;
    error?: string;
    message?: string;
  };
}

interface Harness {
  url: string;
  close(): Promise<void>;
  /** The requests that actually started an execution. */
  starts: StartTaskRequest[];
  root: string;
}

async function harness(options: { withIdempotency?: boolean } = {}): Promise<Harness> {
  const root = await mkdtemp(join(tmpdir(), "codeweaver-idempotency-"));
  const starts: StartTaskRequest[] = [];
  let counter = 0;

  const adapter: AgentRuntimeAdapter = {
    async getCapabilities() { return NO_CAPABILITIES; },
    async healthCheck() { return true; },
    async start() {
      counter += 1;
      return { executionId: `exec-${counter}`, runtimeType: "hermes", status: "running" };
    },
    async getStatus() { return "running"; },
    async cancel() { /* not used here */ },
    async resume() { throw new Error("not used"); },
    async subscribe() { return async () => undefined; },
    async terminate() { return undefined; }
  };

  const journal = new InMemoryJournalStore();
  const coordinator = new ExecutionCoordinator({ adapter, journal });
  const registry = new AgentRuntimeRegistry();
  registry.register({ id: "hermes-local", runtimeType: "hermes", adapter, version: "0.23.0" });

  const taskService = {
    async startTask(request: StartTaskRequest) {
      starts.push(request);
      const execution = await coordinator.start({
        projectId: request.projectId,
        taskId: request.taskId,
        runId: "run-1",
        prompt: request.prompt,
        contextSnapshotId: "ctx-1",
        policySnapshotId: "pol-1",
        worktreeId: "wt-1",
        workingDirectory: request.worktreePath,
        allowedTools: request.allowedTools,
        timeoutSeconds: request.timeoutSeconds,
        correlationId: request.correlationId
      });
      return {
        execution,
        contextSnapshot: { id: "ctx-1" },
        policySnapshot: { id: "pol-1" },
        promptSnapshot: { id: "prm-1" }
      } as never;
    },
    async completionGate() {
      return { allowed: false, reason: "not evaluated yet" };
    }
  } as unknown as TaskExecutionService;

  const deps: ApiDependencies = {
    registry,
    coordinator,
    taskService,
    journal,
    bus: new EventBus(),
    ...(options.withIdempotency === false
      ? {}
      : { idempotency: new IdempotencyService(new IdempotencyStore(root)) })
  };
  const server = await createApiServer(deps).listen(0);
  return { url: server.url, close: server.close, starts, root };
}

function startBody(overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    projectId: "proj-1",
    prompt: "implement the feature",
    worktreePath: "/tmp/wt-1",
    documents: ["spec.md"],
    selectedFiles: ["app.ts"],
    architectureVersion: "1.0",
    policy: {
      snapshotId: "snap-1",
      projectId: "proj-1",
      taskId: "task-1",
      executionId: "exec-1",
      worktreeId: "wt-1",
      policyVersion: "1.0.0",
      grantedCapabilities: ["*"],
      allowedPaths: ["/tmp/wt-1"],
      expiresAt: "2099-01-01T00:00:00.000Z"
    },
    template: { name: "coding-agent", version: "1.4.2", contentHash: "e".repeat(64) },
    modelConfig: { model: "hermes-default" },
    correlationId: "corr-1",
    timeoutSeconds: 30,
    allowedTools: ["read_file"],
    ...overrides
  };
}

async function post(
  url: string,
  body: Record<string, unknown>,
  headers: Record<string, string> = {}
): Promise<StartResponse> {
  const response = await fetch(`${url}/api/v1/tasks/task-1/executions`, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...headers },
    body: JSON.stringify(body)
  });
  return { status: response.status, body: (await response.json()) as StartResponse["body"] };
}

test("the same key twice starts one execution and answers with the first one", async () => {
  const app = await harness();
  try {
    const first = await post(app.url, startBody(), { "Idempotency-Key": "key-1" });
    const second = await post(app.url, startBody(), { "Idempotency-Key": "key-1" });

    assert.equal(first.status, 201);
    assert.equal(first.body.idempotentReplay, false);
    assert.equal(second.status, 200);
    assert.equal(second.body.idempotentReplay, true);
    assert.equal(second.body.execution?.executionId, first.body.execution?.executionId);
    assert.equal(second.body.contextSnapshotId, first.body.contextSnapshotId);
    assert.equal(app.starts.length, 1, "the retry must not start a second execution");
  } finally {
    await app.close();
    await rm(app.root, { recursive: true, force: true });
  }
});

test("the same key with a different request is a conflict, not a replay", async () => {
  const app = await harness();
  try {
    await post(app.url, startBody(), { "Idempotency-Key": "key-1" });
    const other = await post(app.url, startBody({ prompt: "a different feature" }), {
      "Idempotency-Key": "key-1"
    });

    assert.equal(other.status, 409);
    assert.equal(other.body.error, "idempotency_key_conflict");
    assert.match(other.body.message ?? "", /key-1/);
    assert.equal(app.starts.length, 1, "a conflicting request must not start anything");
  } finally {
    await app.close();
    await rm(app.root, { recursive: true, force: true });
  }
});

test("a request without a key starts a new execution every time", async () => {
  const app = await harness();
  try {
    const first = await post(app.url, startBody());
    const second = await post(app.url, startBody());

    assert.equal(first.status, 201);
    assert.equal(second.status, 201);
    assert.notEqual(first.body.execution?.executionId, second.body.execution?.executionId);
    assert.equal(app.starts.length, 2);
  } finally {
    await app.close();
    await rm(app.root, { recursive: true, force: true });
  }
});

test("the key may travel in the body when a client cannot set a header", async () => {
  const app = await harness();
  try {
    const first = await post(app.url, startBody({ idempotencyKey: "key-body" }));
    const second = await post(app.url, startBody({ idempotencyKey: "key-body" }));

    assert.equal(first.status, 201);
    assert.equal(second.status, 200);
    assert.equal(second.body.idempotentReplay, true);
    assert.equal(app.starts.length, 1);
  } finally {
    await app.close();
    await rm(app.root, { recursive: true, force: true });
  }
});

test("an empty key is refused instead of silently deduplicating everything", async () => {
  const app = await harness();
  try {
    const response = await post(app.url, startBody(), { "Idempotency-Key": "  " });
    assert.equal(response.status, 400);
    assert.equal(response.body.error, "invalid_idempotency_key");
    assert.equal(app.starts.length, 0);
  } finally {
    await app.close();
    await rm(app.root, { recursive: true, force: true });
  }
});

test("a server without the idempotency service says so instead of ignoring the key", async () => {
  const app = await harness({ withIdempotency: false });
  try {
    const response = await post(app.url, startBody(), { "Idempotency-Key": "key-1" });
    assert.equal(response.status, 501);
    assert.equal(response.body.error, "idempotency_not_configured");
    assert.equal(app.starts.length, 0);
  } finally {
    await app.close();
    await rm(app.root, { recursive: true, force: true });
  }
});

test("two requests with the same key at the same time start one execution", async () => {
  const root = await mkdtemp(join(tmpdir(), "codeweaver-idempotency-race-"));
  try {
    const service = new IdempotencyService(new IdempotencyStore(root));
    let started = 0;
    const facts: IdempotentFacts = {
      executionId: "exec-race",
      runtimeType: "hermes",
      contextSnapshotId: "ctx-1",
      policySnapshotId: "pol-1",
      promptSnapshotId: "prm-1"
    };
    const start = async () => {
      started += 1;
      // A little delay: the second request has to arrive while the first one is still running.
      await new Promise(resolve => setTimeout(resolve, 20));
      return { facts, value: { ok: true } };
    };

    const [first, second] = await Promise.all([
      service.start({ taskId: "task-1", key: "key-1", fingerprint: "fp-1", start }),
      service.start({ taskId: "task-1", key: "key-1", fingerprint: "fp-1", start })
    ]);

    assert.equal(started, 1, "the second request must wait for the first one");
    assert.equal(first.replayed, false);
    assert.equal(second.replayed, true);
    assert.equal(second.facts.executionId, first.facts.executionId);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test("a key is still the same execution after the server restarts", async () => {
  const root = await mkdtemp(join(tmpdir(), "codeweaver-idempotency-restart-"));
  try {
    const facts: IdempotentFacts = {
      executionId: "exec-1",
      runtimeType: "hermes",
      contextSnapshotId: "ctx-1",
      policySnapshotId: "pol-1",
      promptSnapshotId: "prm-1"
    };
    const before = new IdempotencyService(new IdempotencyStore(root));
    await before.start({
      taskId: "task-1",
      key: "key-1",
      fingerprint: "fp-1",
      start: async () => ({ facts, value: { ok: true } })
    });

    // A new store over the same directory is what a restarted server sees.
    const after = new IdempotencyService(new IdempotencyStore(root));
    let started = 0;
    const replay = await after.start({
      taskId: "task-1",
      key: "key-1",
      fingerprint: "fp-1",
      start: async () => {
        started += 1;
        return { facts, value: { ok: true } };
      }
    });

    assert.equal(started, 0, "a restarted server must not start the work again");
    assert.equal(replay.replayed, true);
    assert.equal(replay.facts.executionId, "exec-1");
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test("the same key on another task is another request", async () => {
  const root = await mkdtemp(join(tmpdir(), "codeweaver-idempotency-task-"));
  try {
    const service = new IdempotencyService(new IdempotencyStore(root));
    let started = 0;
    const start = async (executionId: string) => {
      started += 1;
      return {
        facts: {
          executionId,
          runtimeType: "hermes",
          contextSnapshotId: "ctx-1",
          policySnapshotId: "pol-1",
          promptSnapshotId: "prm-1"
        },
        value: { ok: true }
      };
    };

    await service.start({ taskId: "task-1", key: "key-1", fingerprint: "fp-1", start: () => start("exec-1") });
    await service.start({ taskId: "task-2", key: "key-1", fingerprint: "fp-1", start: () => start("exec-2") });

    assert.equal(started, 2, "a key is scoped to the task it was used with");
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test("an index that cannot be understood is an error, not an empty index", async () => {
  const root = await mkdtemp(join(tmpdir(), "codeweaver-idempotency-broken-"));
  try {
    const store = new IdempotencyStore(root);
    await writeFile(store.path, "{ not json", "utf8");
    await assert.rejects(
      () => store.load(),
      (error: unknown) => error instanceof IdempotencyError && /not valid JSON/.test((error as Error).message)
    );
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test("the fingerprint ignores the order of the keys", () => {
  assert.equal(fingerprintOf({ a: 1, b: [2, 3] }), fingerprintOf({ b: [2, 3], a: 1 }));
  assert.notEqual(fingerprintOf({ a: 1 }), fingerprintOf({ a: 2 }));
});

test("an expired record is dropped instead of being replayed forever", () => {
  const now = new Date("2026-12-02T00:00:00.000Z");
  const old = {
    taskId: "task-1",
    key: "old",
    executionId: "exec-1",
    fingerprint: "fp-1",
    runtimeType: "hermes",
    contextSnapshotId: "ctx-1",
    policySnapshotId: "pol-1",
    promptSnapshotId: "prm-1",
    createdAt: "2026-11-01T00:00:00.000Z"
  };
  const fresh = { ...old, key: "fresh", createdAt: "2026-12-01T23:00:00.000Z" };

  const kept = prune([old, fresh], now);
  assert.deepEqual(kept.map(record => record.key), ["fresh"]);
});

test("a conflicting key is reported as a conflict, not as a server error", async () => {
  const root = await mkdtemp(join(tmpdir(), "codeweaver-idempotency-conflict-"));
  try {
    const service = new IdempotencyService(new IdempotencyStore(root));
    const facts: IdempotentFacts = {
      executionId: "exec-1",
      runtimeType: "hermes",
      contextSnapshotId: "ctx-1",
      policySnapshotId: "pol-1",
      promptSnapshotId: "prm-1"
    };
    await service.start({
      taskId: "task-1",
      key: "key-1",
      fingerprint: "fp-1",
      start: async () => ({ facts, value: { ok: true } })
    });

    await assert.rejects(
      () =>
        service.start({
          taskId: "task-1",
          key: "key-1",
          fingerprint: "fp-2",
          start: async () => ({ facts, value: { ok: true } })
        }),
      (error: unknown) => error instanceof IdempotencyConflictError && error.key === "key-1"
    );
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});
