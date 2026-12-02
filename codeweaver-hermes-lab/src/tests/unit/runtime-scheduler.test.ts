import test from "node:test";
import assert from "node:assert/strict";
import { AgentRuntimeRegistry } from "../../adapters/runtime-registry.js";
import { RuntimeScheduler } from "../../adapters/runtime-scheduler.js";
import {
  AgentAdapterError,
  NO_CAPABILITIES,
  type AgentCapability,
  type AgentRuntimeAdapter
} from "../../types/adapter.js";

function adapter(options: {
  healthy?: boolean;
  capabilities?: Partial<AgentCapability>;
  capabilityThrows?: boolean;
} = {}): AgentRuntimeAdapter {
  return {
    async getCapabilities() {
      if (options.capabilityThrows) throw new Error("capabilities unavailable");
      return { ...NO_CAPABILITIES, ...options.capabilities };
    },
    async healthCheck() { return options.healthy ?? true; },
    async start() { throw new Error("not used"); },
    async getStatus() { throw new Error("not used"); },
    async cancel() { throw new Error("not used"); },
    async resume() { throw new Error("not used"); },
    async subscribe() { throw new Error("not used"); },
    async terminate() { throw new Error("not used"); }
  };
}

function registryWith(entries: Array<{ id: string; adapter: AgentRuntimeAdapter; priority?: number }>): AgentRuntimeRegistry {
  const registry = new AgentRuntimeRegistry();
  for (const entry of entries) {
    registry.register({
      id: entry.id,
      runtimeType: "hermes",
      adapter: entry.adapter,
      ...(entry.priority !== undefined ? { priority: entry.priority } : {})
    });
  }
  return registry;
}

test("picks the runtime with the least load and tracks busy/idle", async () => {
  const registry = registryWith([
    { id: "a", adapter: adapter() },
    { id: "b", adapter: adapter() }
  ]);
  const scheduler = new RuntimeScheduler(registry, { strategy: "least_loaded" });

  const first = await scheduler.select();
  scheduler.markBusy(first.runtimeId);
  scheduler.markBusy(first.runtimeId);

  const second = await scheduler.select();
  assert.notEqual(second.runtimeId, first.runtimeId);
  assert.equal(scheduler.loadOf(first.runtimeId), 2);

  scheduler.markIdle(first.runtimeId);
  scheduler.markIdle(first.runtimeId);
  assert.equal(scheduler.loadOf(first.runtimeId), 0);
});

test("rotates through candidates in round-robin order", async () => {
  const registry = registryWith([
    { id: "a", adapter: adapter() },
    { id: "b", adapter: adapter() },
    { id: "c", adapter: adapter() }
  ]);
  const scheduler = new RuntimeScheduler(registry, { strategy: "round_robin" });

  const picked: string[] = [];
  for (let index = 0; index < 4; index += 1) {
    picked.push((await scheduler.select()).runtimeId);
  }

  assert.deepEqual(picked, ["a", "b", "c", "a"]);
});

test("skips unhealthy runtimes", async () => {
  const registry = registryWith([
    { id: "sick", adapter: adapter({ healthy: false }) },
    { id: "well", adapter: adapter() }
  ]);
  const scheduler = new RuntimeScheduler(registry, { strategy: "first_healthy" });

  assert.equal((await scheduler.select()).runtimeId, "well");
});

test("never schedules a disabled runtime", async () => {
  const registry = registryWith([
    { id: "disabled", adapter: adapter() },
    { id: "enabled", adapter: adapter() }
  ]);
  registry.setEnabled("disabled", false);
  const scheduler = new RuntimeScheduler(registry, { strategy: "first_healthy" });

  assert.equal((await scheduler.select()).runtimeId, "enabled");
});

test("requires the requested capabilities", async () => {
  const registry = registryWith([
    { id: "plain", adapter: adapter() },
    { id: "streamer", adapter: adapter({ capabilities: { streaming: true } }) }
  ]);
  const scheduler = new RuntimeScheduler(registry, { strategy: "first_healthy" });

  const selected = await scheduler.select({ requiredCapabilities: { streaming: true } });
  assert.equal(selected.runtimeId, "streamer");

  await assert.rejects(
    scheduler.select({ requiredCapabilities: { sessionResume: true } }),
    (error: unknown) => error instanceof AgentAdapterError && error.code === "unsupported_capability"
  );
});

test("reports why no runtime can serve the request", async () => {
  const empty = new RuntimeScheduler(new AgentRuntimeRegistry());
  await assert.rejects(empty.select(), /No runtime is registered/);

  const registry = registryWith([{ id: "a", adapter: adapter({ capabilityThrows: true }) }]);
  const scheduler = new RuntimeScheduler(registry);
  await assert.rejects(
    scheduler.select({ requiredCapabilities: { streaming: true } }),
    (error: unknown) => error instanceof AgentAdapterError && error.code === "unsupported_capability"
  );
});

test("fails closed when every candidate is unhealthy", async () => {
  const registry = registryWith([
    { id: "a", adapter: adapter({ healthy: false }) },
    { id: "b", adapter: adapter({ healthy: false }) }
  ]);
  const scheduler = new RuntimeScheduler(registry);

  await assert.rejects(
    scheduler.select(),
    (error: unknown) => error instanceof AgentAdapterError && error.code === "runtime_unreachable"
  );
});

test("filters by runtime type before scheduling", async () => {
  const registry = new AgentRuntimeRegistry();
  registry.register({ id: "h", runtimeType: "hermes", adapter: adapter() });
  registry.register({ id: "n", runtimeType: "native", adapter: adapter() });
  const scheduler = new RuntimeScheduler(registry, { strategy: "first_healthy" });

  assert.equal((await scheduler.select({ runtimeType: "native" })).runtimeId, "n");
  await assert.rejects(scheduler.select({ runtimeType: "acp" }), /No runtime is registered/);
});

/**
 * Score-aware routing (DF-1114).
 *
 * The score may decide only when the operator turned it on, when the runtime has enough recorded
 * executions to be a ranking at all, and when there is no tie. Everything else falls back to the
 * strategy that was already there.
 */

function scoreSnapshot(runtimeId: string, score: number | null, executions: number) {
  return { runtimeId, score, executions };
}

test("the score does not decide while score-aware routing is off", async () => {
  const registry = registryWith([
    { id: "a", adapter: adapter() },
    { id: "b", adapter: adapter() }
  ]);
  const scheduler = new RuntimeScheduler(registry, {
    strategy: "first_healthy",
    scoreAware: () => false,
    scores: async () => [scoreSnapshot("a", 10, 50), scoreSnapshot("b", 90, 50)]
  });

  assert.equal((await scheduler.select()).runtimeId, "a");
});

test("the highest score decides inside the top tier when score-aware routing is on", async () => {
  const registry = registryWith([
    { id: "a", adapter: adapter() },
    { id: "b", adapter: adapter() }
  ]);
  const scheduler = new RuntimeScheduler(registry, {
    strategy: "first_healthy",
    scoreAware: () => true,
    scores: async () => [scoreSnapshot("a", 10, 50), scoreSnapshot("b", 90, 50)]
  });

  assert.equal((await scheduler.select()).runtimeId, "b");
});

test("too few recorded executions do not decide anything", async () => {
  const registry = registryWith([
    { id: "a", adapter: adapter() },
    { id: "b", adapter: adapter() }
  ]);
  const scheduler = new RuntimeScheduler(registry, {
    strategy: "first_healthy",
    scoreAware: () => true,
    minScoredExecutions: 3,
    scores: async () => [scoreSnapshot("a", 10, 50), scoreSnapshot("b", 90, 2)]
  });

  // "b" has the better score but only two recorded runs: a score is not a ranking yet.
  assert.equal((await scheduler.select()).runtimeId, "a");
});

test("a runtime without a score is not pushed down by the missing measurement", async () => {
  const registry = registryWith([
    { id: "a", adapter: adapter() },
    { id: "b", adapter: adapter() }
  ]);
  const scheduler = new RuntimeScheduler(registry, {
    strategy: "first_healthy",
    scoreAware: () => true,
    scores: async () => [scoreSnapshot("a", 10, 50), scoreSnapshot("b", null, 50)]
  });

  assert.equal((await scheduler.select()).runtimeId, "a");
});

test("the default runtime still wins over a higher score", async () => {
  const registry = registryWith([
    { id: "a", adapter: adapter() },
    { id: "b", adapter: adapter() }
  ]);
  const scheduler = new RuntimeScheduler(registry, {
    strategy: "first_healthy",
    defaultRuntimeId: () => "a",
    scoreAware: () => true,
    scores: async () => [scoreSnapshot("a", 10, 50), scoreSnapshot("b", 90, 50)]
  });

  assert.equal((await scheduler.select()).runtimeId, "a");
});

test("a score does not pull work out of a lower tier", async () => {
  const registry = registryWith([
    { id: "top", adapter: adapter(), priority: 10 },
    { id: "bottom", adapter: adapter(), priority: 0 }
  ]);
  const scheduler = new RuntimeScheduler(registry, {
    strategy: "first_healthy",
    scoreAware: () => true,
    scores: async () => [scoreSnapshot("top", 10, 50), scoreSnapshot("bottom", 99, 50)]
  });

  // The tier is a deliberate choice to keep a runtime idle; a score does not overrule it.
  assert.equal((await scheduler.select()).runtimeId, "top");
});

test("a tie leaves the decision to the strategy", async () => {
  const registry = registryWith([
    { id: "a", adapter: adapter() },
    { id: "b", adapter: adapter() }
  ]);
  const scheduler = new RuntimeScheduler(registry, {
    strategy: "first_healthy",
    scoreAware: () => true,
    scores: async () => [scoreSnapshot("a", 80, 50), scoreSnapshot("b", 80, 50)]
  });

  assert.equal((await scheduler.select()).runtimeId, "a");
});

test("a score that cannot be read does not break the routing", async () => {
  const registry = registryWith([
    { id: "a", adapter: adapter() },
    { id: "b", adapter: adapter() }
  ]);
  const scheduler = new RuntimeScheduler(registry, {
    strategy: "first_healthy",
    scoreAware: () => true,
    scores: async () => {
      throw new Error("journal unreadable");
    }
  });

  assert.equal((await scheduler.select()).runtimeId, "a");
  // The reason is kept, so the console can say why the score did not decide.
  assert.equal(scheduler.lastScoreError, "journal unreadable");
});

test("the scores are read once per cache window", async () => {
  const registry = registryWith([
    { id: "a", adapter: adapter() },
    { id: "b", adapter: adapter() }
  ]);
  let reads = 0;
  const scheduler = new RuntimeScheduler(registry, {
    strategy: "first_healthy",
    scoreAware: () => true,
    scoreTtlMs: 60_000,
    scores: async () => {
      reads += 1;
      return [scoreSnapshot("a", 10, 50), scoreSnapshot("b", 90, 50)];
    }
  });

  await scheduler.select();
  await scheduler.select();

  assert.equal(reads, 1);
  assert.equal((await scheduler.currentScores()).get("b")?.score, 90);
  assert.equal(reads, 1);
});
