import { resolve } from "node:path";
import { randomUUID } from "node:crypto";
import { HermesAdapter } from "../adapters/hermes-adapter.js";
import { AgentRuntimeRegistry } from "../adapters/runtime-registry.js";
import { RuntimeScheduler } from "../adapters/runtime-scheduler.js";
import { RuntimeConfigService } from "../adapters/runtime-config-service.js";
import { collectRuntimeScores } from "../adapters/runtime-score-report.js";
import { RuntimeConfigStore } from "../persistence/runtime-config.js";
import { RuntimeConfigAuditLog } from "../persistence/runtime-config-audit.js";
import { createApiServer, type ApiDependencies } from "../api/app.js";
import { EventBus, journalEntryToEvent } from "../api/event-bus.js";
import { UsageLedger, type UsageRecord } from "../accounting/usage.js";
import { HermesHttpClient } from "../clients/http/hermes-http-client.js";
import { CodeChangePipeline } from "../code-engine/code-change-pipeline.js";
import { SpawnGitRunner } from "../code-engine/git-runner.js";
import { BoundaryCommandRunner } from "../evaluation/boundary-runner.js";
import { Wsl2BoundaryProvider } from "../security/wsl2-boundary.js";
import { WorktreeManager } from "../code-engine/worktree-manager.js";
import { JsonlJournalStore, type JournalEntry, type JournalStore } from "../journal/journal.js";
import { ExecutionCoordinator } from "../orchestrator/execution-coordinator.js";
import { SubagentManager } from "../orchestrator/subagent-manager.js";
import { ImmutableRecordStore } from "../persistence/record-store.js";
import { IdempotencyStore } from "../persistence/idempotency-store.js";
import { IdempotencyService } from "../tasks/idempotency.js";
import {
  assertContextSnapshot,
  assertPolicySnapshot,
  assertPromptSnapshot,
  type ContextSnapshotRecord,
  type PolicySnapshotRecord,
  type PromptSnapshotRecord
} from "../persistence/records.js";
import { TraceabilityQuery } from "../persistence/traceability.js";
import { TaskExecutionService } from "../tasks/task-execution-service.js";
import { createPiRuntime } from "./pi-runtime.js";
import { CODEWEAVER_TOOL_NAMES } from "../tools/codeweaver-tools.js";
import { CodeWeaverToolBinder } from "../tools/execution-tool-binding.js";
import { createPolicyPermissionHandler } from "../tools/runtime-permission-handler.js";
import { SkillRegistry, type SkillManifestRecord } from "../skills/skill-registry.js";
import { SkillBindingStore, type SkillBindingEvent } from "../skills/skill-bindings.js";
import type { ChangeRecord } from "../code-engine/change-record.js";
import type { EvaluationResult } from "../evaluation/evaluation.js";
import { AgentAdapterError, type AgentTaskInput } from "../types/adapter.js";

/**
 * Composition root.
 *
 * Everything here is wiring and configuration validation; behavior stays in the modules. The server
 * boots even when Hermes is unreachable, because "runtime is down" is a state the API must be able
 * to report (health check 503) rather than a reason to refuse to start.
 */
export interface RuntimeConfig {
  host: string;
  port: number;
  token?: string;
  dataDir: string;
  worktreeRoot: string;
  repository: string;
  hermesBaseUrl: string;
  hermesApiKey?: string;
  hermesTimeoutMs: number;
  /**
   * Pi runtime configuration. When present, a second runtime is registered next to Hermes and a
   * task may name it with `runtimeId`. Absent means this server runs Hermes only.
   */
  pi?: { provider: string; model: string };
  /**
   * The host path boundary, when the server has one.
   *
   * A check that declares `boundary: true` runs in it: a guest where the
   * host's directories are not mounted and the network has no route. Without a
   * boundary such a check is blocked rather than run on the host.
   */
  boundary?: { backend: "wsl2"; distro?: string };
}

export function loadConfigFromEnv(env: NodeJS.ProcessEnv = process.env): RuntimeConfig {
  const dataDir = resolve(env["CODEWEAVER_DATA_DIR"] ?? ".codeweaver-data");
  const hermesBaseUrl = env["HERMES_HTTP_BASE_URL"]?.trim();
  if (!hermesBaseUrl) {
    throw new Error("HERMES_HTTP_BASE_URL is required to start the lab server");
  }
  const port = Number(env["CODEWEAVER_API_PORT"] ?? 8787);
  if (!Number.isInteger(port) || port < 0 || port > 65535) {
    throw new Error("CODEWEAVER_API_PORT must be an integer between 0 and 65535");
  }
  const timeout = Number(env["HERMES_TIMEOUT_MS"] ?? 30_000);
  if (!Number.isFinite(timeout) || timeout <= 0) {
    throw new Error("HERMES_TIMEOUT_MS must be a positive number");
  }
  const token = env["CODEWEAVER_API_TOKEN"]?.trim();
  const piModel = env["PI_MODEL"]?.trim();

  return {
    host: env["CODEWEAVER_API_HOST"] ?? "127.0.0.1",
    port,
    ...(token ? { token } : {}),
    dataDir,
    worktreeRoot: resolve(env["CODEWEAVER_WORKTREE_ROOT"] ?? `${dataDir}/worktrees`),
    repository: resolve(env["CODEWEAVER_REPOSITORY"] ?? process.cwd()),
    hermesBaseUrl,
    ...(env["HERMES_API_KEY"] ? { hermesApiKey: env["HERMES_API_KEY"] } : {}),
    hermesTimeoutMs: timeout,
    // A Pi runtime needs a model. The provider defaults to the one this lab has evidence for.
    ...(piModel ? { pi: { provider: env["PI_PROVIDER"]?.trim() ?? "minimax-cn", model: piModel } } : {})
  };
}

export interface Runtime {
  deps: ApiDependencies;
  /** Loads durable indexes (usage) before serving; safe to call once at startup. */
  ready(): Promise<void>;
  close(): Promise<void>;
}

export function createRuntime(config: RuntimeConfig): Runtime {
  const stores = {
    contextSnapshots: new ImmutableRecordStore<ContextSnapshotRecord>(
      config.dataDir, "contexts", assertContextSnapshot
    ),
    policySnapshots: new ImmutableRecordStore<PolicySnapshotRecord>(
      config.dataDir, "policies", assertPolicySnapshot
    ),
    promptSnapshots: new ImmutableRecordStore<PromptSnapshotRecord>(
      config.dataDir, "prompts", assertPromptSnapshot
    ),
    changeRecords: new ImmutableRecordStore<ChangeRecord>(config.dataDir, "changes"),
    evaluations: new ImmutableRecordStore<EvaluationResult>(config.dataDir, "evaluations")
  };
  const journal = new JsonlJournalStore(resolve(config.dataDir, "journal"));
  const bus = new EventBus();
  // The idempotency index (DF-1107): which request keys already produced an execution. It is
  // loaded at startup like the runtime configuration, because an index that cannot be read would
  // make a retry start the work twice.
  const idempotencyStore = new IdempotencyStore(config.dataDir);
  const idempotency = new IdempotencyService(idempotencyStore);
  const usage = new UsageLedger(
    new ImmutableRecordStore<UsageRecord>(config.dataDir, "usage")
  );

  const TERMINAL = new Set(["execution.completed", "execution.failed", "execution.cancelled"]);
  /**
   * Accounts a run from the journal.
   *
   * The accounting reads the record, not the live event stream: the journal is where the run's
   * history actually is, and it is the only thing that survives a restart. The timing comes from the
   * same journal, so the duration in the ledger and the span in the audit trail are the same number
   * rather than two measurements of the same run.
   */
  const recordUsage = async (entry: JournalEntry): Promise<void> => {
    if (!TERMINAL.has(entry.category)) return;
    const entries = await journal.read(entry.executionId);
    const started = entries.find(item => item.category === "execution.started");
    const startedAt = started?.recordedAt;
    const finishedAt = entry.recordedAt;
    const durationMs =
      startedAt && finishedAt ? Math.max(0, Date.parse(finishedAt) - Date.parse(startedAt)) : 0;
    await usage.recordFromPayload(entry.executionId, entry.payload, {
      durationMs,
      ...(startedAt ? { startedAt } : {}),
      finishedAt
    });
  };

  const client = new HermesHttpClient({
    baseUrl: config.hermesBaseUrl,
    ...(config.hermesApiKey ? { apiKey: config.hermesApiKey } : {}),
    timeoutMs: config.hermesTimeoutMs
  });
  const adapter = new HermesAdapter(client);
  const registry = new AgentRuntimeRegistry();
  registry.register({ id: "hermes-local", runtimeType: "hermes", adapter, version: "pinned" });

  // The persistent configuration of the runtimes: what the operator decided, kept on disk so it
  // survives a restart (DF-0301). The service owns the file, the registry and the audit log.
  const runtimeConfig = new RuntimeConfigService({
    registry,
    store: new RuntimeConfigStore(config.dataDir),
    audit: new RuntimeConfigAuditLog(config.dataDir)
  });

  const coordinator = new ExecutionCoordinator({
    adapter,
    journal,
    // The live stream carries what was recorded, so its sequence is the journal position — the same
    // number a reconnect asks to resume from. Runtime events and CodeWeaver's own facts both go
    // through here, because both are on the timeline.
    onRecorded: async entry => {
      bus.publish(journalEntryToEvent(entry));
      // The ledger is written from the terminal entry and awaited, so "the run is over in the
      // journal" and "the run is accounted for" are the same moment — not a race with a write that
      // is still in flight.
      await recordUsage(entry);
    },
    // After a restart the session is gone, but the journal still says which runtime ran it and
    // what was asked. Both are needed to recover: the runtime to recover on, and the input to
    // rebuild from. Without the runtime id the rebuild would silently land on the default one.
    //
    // The adapter is found even for a disabled runtime: disabling stops new work, it does not cut
    // the sessions that are already running on it (DF-0303). A rebuild has to land on the runtime
    // the execution actually ran on.
    recoveringAdapter: async executionId => {
      const runtimeId = await journaledRuntimeId(journal, executionId);
      return runtimeId ? registry.adapterOf(runtimeId) : undefined;
    },
    // The reverse lookup, so an execution can carry the name of the runtime that ran it.
    runtimeIdOf: adapter => registry.list().find(entry => entry.adapter === adapter)?.id,
    recoveryInput: async checkpoint => {
      const input = await journaledTaskInput(journal, checkpoint.executionId);
      return input;
    }
  });

  const git = new SpawnGitRunner();
  const worktrees = new WorktreeManager(git, config.worktreeRoot, { repository: config.repository });
  const changes = new CodeChangePipeline(git, worktrees);
  const traceability = new TraceabilityQuery(stores, journal);
  // The registry keeps the manifest *and* its body, and it keeps them on disk: a skill library that
  // empties on every restart is a library the user cannot rely on.
  const skillRegistry = new SkillRegistry(
    new ImmutableRecordStore<SkillManifestRecord>(config.dataDir, "skills")
  );
  const skillBindings = new SkillBindingStore(
    new ImmutableRecordStore<SkillBindingEvent>(config.dataDir, "bindings")
  );
    // The scheduler reads the registry at call time, so a runtime registered later (Pi is created
    // during `ready()`) is still visible to it. The default runtime is read the same way: the
    // operator can replace it while the server runs.
    //
    // The score is read the same way, and only when the operator turned score-aware routing on
    // (DF-1114). The scheduler keeps a short-lived cache because the score is computed from the
    // whole journal, and re-reading it on every routing decision would cost more than the routing
    // itself.
    const scheduler = new RuntimeScheduler(registry, {
      defaultRuntimeId: () => runtimeConfig.defaultRuntimeId,
      scoreAware: () => runtimeConfig.scoreAware,
      scores: async () => {
        const report = await collectRuntimeScores({ registry, journal });
        return report.runtimes.map(score => ({
          runtimeId: score.runtimeId,
          score: score.score,
          executions: score.metrics.executions
        }));
      }
    });
  // The boundary runner is only built when a boundary is configured: a server
  // without one must not pretend that a check ran behind a boundary.
  const boundaryRunner = config.boundary
    ? new BoundaryCommandRunner({
        provider: new Wsl2BoundaryProvider({
          ...(config.boundary.distro ? { distro: config.boundary.distro } : {})
        })
      })
    : undefined;
    const taskService = new TaskExecutionService({
      git,
      coordinator,
      changes,
      stores,
      traceability,
      // The journal answers for the executions this service did not start: a delegated child is
      // started by the subagent manager, and its request is the only place its policy is named.
      journal,
      skills: { registry: skillRegistry, bindings: skillBindings },
      ...(boundaryRunner ? { boundaryRunner } : {}),
      // `auto` asks the scheduler to choose a healthy, capable runtime. Every other id names one
      // registered runtime exactly, so a task never lands on a runtime the caller did not pick.
      resolveRuntime: async runtimeId => {
        if (runtimeId === "auto") {
          const selection = await scheduler.select({ requiredCapabilities: { streaming: true } });
          return selection.adapter;
        }
        if (runtimeId === "default") {
          // The runtime the operator made the default one. When there is none, or when it is
          // disabled, the caller falls back to the server's own default runtime.
          const defaultId = runtimeConfig.defaultRuntimeId;
          if (!defaultId) return undefined;
          const registration = registry.registrationOf(defaultId);
          if (!registration || registration.enabled === false) return undefined;
          return registration.adapter;
        }
        const registration = registry.registrationOf(runtimeId);
        if (!registration) return undefined;
        if (registration.enabled === false) {
          // A disabled runtime is refused with a reason that says it is disabled. Answering
          // "unknown runtime" would send the operator looking for a runtime that is right there
          // (DF-0303).
          throw new AgentAdapterError(
            "invalid_state",
            `Runtime ${runtimeId} is disabled and does not accept new tasks`
          );
        }
        return registration.adapter;
      }
    });
  const subagents = new SubagentManager({ coordinator, worktrees });

  // The tool surface a runtime sees is bound to one execution: its worktree, its policy snapshot
  // and the acceptance checks its task declared. The binder is the only bridge from a runtime's
  // tool call to the Code Engine and the Evaluation Engine.
  const toolBinder = new CodeWeaverToolBinder({
    service: taskService,
    propose: patch => changes.propose(patch)
  });
  const permissionHandler = createPolicyPermissionHandler({
    policyFor: executionId => taskService.policyFor(executionId)
  });

  return {
    deps: {
      registry,
      coordinator,
      taskService,
      journal,
      bus,
      usage,
      scheduler,
      subagents,
      runtimeConfig,
      skills: { registry: skillRegistry, bindings: skillBindings },
      idempotency,
      ...(config.token ? { token: config.token } : {})
    },
    ready: async () => {
      // The configuration comes first. A configuration that cannot be read stops the server before
      // it accepts any work, instead of after it has already routed some (DF-0302).
      await runtimeConfig.load();
      // Same posture for the idempotency index: an unreadable index would let a retry start a
      // second execution, so the server says so instead of guessing.
      await idempotencyStore.load();
      await usage.load();
      await skillBindings.load();
      await skillRegistry.load();
      // Pi is created here rather than in `createRuntime` because the Pi packages are ESM-only
      // and are loaded dynamically. A server without `PI_MODEL` never loads them at all.
      if (config.pi) {
        const { adapter, modelId } = await createPiRuntime({
          ...config.pi,
          // The tools are built per execution, so the worktree and the policy snapshot the tool
          // enforces are the ones this run actually has.
          tools: (input, executionId) => toolBinder.bind(input, executionId),
          // CodeWeaver's own tools are their own enforcement point; everything else the runtime
          // brings is decided by the policy engine.
          selfEnforcedTools: [...CODEWEAVER_TOOL_NAMES],
          permissionHandler
        });
        registry.register({
          id: "pi-local",
          runtimeType: "native",
          adapter,
          version: modelId,
          metadata: { provider: config.pi.provider }
        });
      }
    },
    close: () => coordinator.stopAll()
  };
}

export { createApiServer, journaledRuntimeId, journaledTaskInput };

/**
 * The runtime id journaled with an execution, if the execution recorded one.
 *
 * The journal is the only thing that survives a worker crash, so it is also the only place that
 * can still say which runtime ran a task.
 */
async function journaledRuntimeId(journal: JournalStore, executionId: string): Promise<string | undefined> {
  const entries = await journal.read(executionId);
  const fact = entries.find(entry => entry.category === "execution.runtime");
  const runtimeId = fact?.payload["runtimeId"];
  return typeof runtimeId === "string" && runtimeId !== "" ? runtimeId : undefined;
}

/**
 * The task as it was asked, recovered from the journal.
 *
 * A rebuild needs the original request; the checkpoint alone only says how far the last attempt
 * got. An execution that recorded no input cannot be rebuilt, and the caller is told so rather
 * than handed a task that is not the one it asked for.
 */
async function journaledTaskInput(
  journal: JournalStore,
  executionId: string
): Promise<AgentTaskInput | undefined> {
  const entries = await journal.read(executionId);
  const fact = entries.find(entry => entry.category === "execution.input");
  if (!fact) return undefined;
  const payload = fact.payload;
  const prompt = payload["prompt"];
  if (typeof prompt !== "string" || prompt === "") return undefined;
  const allowedTools = payload["allowedTools"];
  const featureId = payload["featureId"];
  return {
    projectId: readString(payload, "projectId"),
    ...(typeof featureId === "string" && featureId !== "" ? { featureId } : {}),
    taskId: readString(payload, "taskId"),
    // The rebuild is a new run of the same request, so it gets its own run id.
    runId: `run_${randomUUID()}`,
    prompt,
    contextSnapshotId: readString(payload, "contextSnapshotId"),
    policySnapshotId: readString(payload, "policySnapshotId"),
    worktreeId: readString(payload, "worktreeId"),
    workingDirectory: readString(payload, "workingDirectory"),
    allowedTools: Array.isArray(allowedTools) ? allowedTools.map(item => String(item)) : [],
    timeoutSeconds: Number(payload["timeoutSeconds"] ?? 60),
    correlationId: readString(payload, "correlationId")
  };
}

function readString(payload: Record<string, unknown>, key: string): string {
  const value = payload[key];
  return typeof value === "string" ? value : "";
}
