import {
  AgentAdapterError,
  type AgentCapability,
  type AgentRuntimeAdapter,
  type AgentRuntimeType
} from "../types/adapter.js";
import type { AgentRuntimeRegistration, AgentRuntimeRegistry } from "./runtime-registry.js";
import { MIN_SCORED_EXECUTIONS } from "../persistence/runtime-config.js";

/**
 * Multi-runtime selection (design 12.1 / Phase 4).
 *
 * Selection is health- and capability-aware before it considers load: sending work to a runtime that
 * cannot stream or is unreachable is worse than an unbalanced queue.
 */
export type SchedulingStrategy = "round_robin" | "least_loaded" | "first_healthy";

export interface SelectOptions {
  runtimeType?: AgentRuntimeType;
  requiredCapabilities?: Partial<AgentCapability>;
  /** Skip the health probe when the caller just performed one. */
  skipHealthCheck?: boolean;
}

export interface Selection {
  runtimeId: string;
  adapter: AgentRuntimeAdapter;
  registration: AgentRuntimeRegistration;
}

/**
 * What the records say about one runtime.
 *
 * The scheduler does not compute the score; it asks for it. Keeping the shape this small is what
 * lets the scheduler stay a routing decision instead of a scoring implementation.
 */
export interface RuntimeScoreSnapshot {
  runtimeId: string;
  /** 0..100, or null when no dimension had any evidence. */
  score: number | null;
  /** How many recorded executions the score rests on. */
  executions: number;
}

export class RuntimeScheduler {
  private cursor = 0;
  private readonly load = new Map<string, number>();
  private readonly strategy: SchedulingStrategy;
  private readonly healthTimeoutMs: number;
  private readonly defaultRuntimeId: (() => string | undefined) | undefined;
  private readonly scores: (() => Promise<readonly RuntimeScoreSnapshot[]>) | undefined;
  private readonly scoreAware: (() => boolean) | undefined;
  private readonly minScoredExecutions: number;
  private readonly scoreTtlMs: number;
  private scoreCache: { at: number; byId: Map<string, RuntimeScoreSnapshot> } | undefined;
  private scoreError: string | undefined;

  constructor(
    private readonly registry: AgentRuntimeRegistry,
    options: {
      strategy?: SchedulingStrategy;
      healthTimeoutMs?: number;
      /**
       * The runtime that unnamed work goes to.
       *
       * It is a getter because the default is a configuration value that can change while the
       * server runs, and a scheduler that captured it once would keep routing work to the runtime
       * the operator just replaced.
       */
      defaultRuntimeId?: () => string | undefined;
      /**
       * The recorded scores of the runtimes.
       *
       * A getter for the same reason as the default runtime: the scores change as the runtimes
       * run, and a scheduler that captured them once would route on a stale picture.
       */
      scores?: () => Promise<readonly RuntimeScoreSnapshot[]>;
      /**
       * Whether the score may decide. Off by default: a score is a comparison of what was
       * measured, and with a handful of recorded runs it is not a ranking.
       */
      scoreAware?: () => boolean;
      /** How many recorded executions a runtime needs before its score may decide anything. */
      minScoredExecutions?: number;
      /** How long a fetched score stays usable. The journal is re-read, so this is a cache. */
      scoreTtlMs?: number;
    } = {}
  ) {
    this.strategy = options.strategy ?? "least_loaded";
    this.healthTimeoutMs = options.healthTimeoutMs ?? 5_000;
    this.defaultRuntimeId = options.defaultRuntimeId;
    this.scores = options.scores;
    this.scoreAware = options.scoreAware;
    this.minScoredExecutions = options.minScoredExecutions ?? MIN_SCORED_EXECUTIONS;
    this.scoreTtlMs = options.scoreTtlMs ?? 30_000;
  }

  async select(options: SelectOptions = {}): Promise<Selection> {
    const candidates = this.registry
      .list()
      .filter(entry => entry.enabled !== false)
      .filter(entry => !options.runtimeType || entry.runtimeType === options.runtimeType);
    if (candidates.length === 0) {
      throw new AgentAdapterError(
        "invalid_state",
        `No runtime is registered${options.runtimeType ? ` for type '${options.runtimeType}'` : ""}`
      );
    }

    let healthy = candidates;
    if (!options.skipHealthCheck) {
      const report = await this.registry.healthCheckAll(this.healthTimeoutMs);
      const healthyIds = new Set(report.runtimes.filter(item => item.healthy).map(item => item.id));
      healthy = candidates.filter(entry => healthyIds.has(entry.id));
      if (healthy.length === 0) {
        throw new AgentAdapterError(
          "runtime_unreachable",
          `Every candidate runtime is unhealthy: ${candidates.map(entry => entry.id).join(", ")}`
        );
      }
    }

    const capable = await this.filterByCapabilities(healthy, options.requiredCapabilities);
    if (capable.length === 0) {
      throw new AgentAdapterError(
        "unsupported_capability",
        `No healthy runtime satisfies ${describeRequirements(options.requiredCapabilities)}`
      );
    }

    const chosen = await this.choose(capable);
    return { runtimeId: chosen.id, adapter: chosen.adapter, registration: chosen };
  }

  /**
   * The scores the scheduler may route on.
   *
   * The score is computed from the journal, so re-reading it on every selection would turn each
   * routing decision into a full history scan. The cache bounds that cost; it also means the
   * scheduler routes on a *picture* of the runtimes, not on their live state.
   *
   * A score that cannot be read does not break routing: the scheduler falls back to the strategy
   * and keeps the reason, so the console can say why the score did not decide instead of the
   * operator wondering why nothing changed.
   */
  async currentScores(): Promise<ReadonlyMap<string, RuntimeScoreSnapshot>> {
    if (!this.scores) return new Map();
    const now = Date.now();
    if (this.scoreCache && now - this.scoreCache.at < this.scoreTtlMs) return this.scoreCache.byId;
    try {
      const fetched = await this.scores();
      const byId = new Map<string, RuntimeScoreSnapshot>();
      for (const item of fetched) byId.set(item.runtimeId, item);
      this.scoreError = undefined;
      this.scoreCache = { at: now, byId };
      return byId;
    } catch (error) {
      this.scoreError = error instanceof Error ? error.message : String(error);
      const byId = new Map<string, RuntimeScoreSnapshot>();
      this.scoreCache = { at: now, byId };
      return byId;
    }
  }

  /** Why the last score fetch failed, when it did. */
  get lastScoreError(): string | undefined {
    return this.scoreError;
  }

  /** Called by the Runtime Manager when an execution starts/finishes on a runtime. */
  markBusy(runtimeId: string): void {
    this.load.set(runtimeId, this.loadOf(runtimeId) + 1);
  }

  markIdle(runtimeId: string): void {
    this.load.set(runtimeId, Math.max(0, this.loadOf(runtimeId) - 1));
  }

  loadOf(runtimeId: string): number {
    return this.load.get(runtimeId) ?? 0;
  }

  private async filterByCapabilities(
    candidates: readonly AgentRuntimeRegistration[],
    required: Partial<AgentCapability> | undefined
  ): Promise<AgentRuntimeRegistration[]> {
    if (!required || Object.keys(required).length === 0) return [...candidates];
    const result: AgentRuntimeRegistration[] = [];
    for (const candidate of candidates) {
      try {
        const capabilities = await candidate.adapter.getCapabilities();
        const satisfies = Object.entries(required).every(
          ([key, value]) => capabilities[key as keyof AgentCapability] === value
        );
        if (satisfies) result.push(candidate);
      } catch {
        // A runtime that cannot even answer the capability question is not a candidate.
      }
    }
    return result;
  }

  /**
   * Picks the runtime that runs the work.
   *
   * Three rules, in this order:
   *
   * 1. The default runtime wins. It is an explicit operator choice, so it is not bound by the
   *    priority tiers — the tiers decide who works when no default is configured. A default
   *    runtime that is disabled or unhealthy is not a candidate at all, so this cannot route work
   *    to a runtime the operator turned off.
   * 2. Otherwise only the highest priority tier is eligible, and the strategy decides inside it.
   *    Lower tiers are not a fallback: a tier is a deliberate choice to keep a runtime idle.
   * 3. Inside that tier the score may decide, but only when the operator turned score-aware
   *    routing on, the runtime has enough recorded executions, and the score is not a tie. The
   *    default runtime above still wins: an explicit choice beats a number.
   */
  private async choose(
    candidates: readonly AgentRuntimeRegistration[]
  ): Promise<AgentRuntimeRegistration> {
    const preferred = this.defaultRuntimeId?.();
    if (preferred) {
      const match = candidates.find(entry => entry.id === preferred);
      if (match) return match;
    }
    const topPriority = Math.max(...candidates.map(entry => entry.priority ?? 0));
    const tier = candidates.filter(entry => (entry.priority ?? 0) === topPriority);
    const byScore = await this.pickByScore(tier);
    if (byScore) return byScore;
    return this.pick(tier);
  }

  /**
   * Picks the runtime with the highest score, when the score is allowed to decide.
   *
   * Three things have to hold, and each of them exists because a score computed from a handful of
   * runs is not a ranking:
   *
   *  - score-aware routing is on (off by default),
   *  - the runtime has at least `minScoredExecutions` recorded executions,
   *  - the runtime has a score at all (an unmeasured runtime is not a bad one).
   *
   * A tie is not a ranking either: the strategy decides, exactly as it did before the score
   * existed.
   */
  private async pickByScore(
    candidates: readonly AgentRuntimeRegistration[]
  ): Promise<AgentRuntimeRegistration | undefined> {
    if (!this.scores) return undefined;
    if (!this.scoreAware?.()) return undefined;
    const scores = await this.currentScores();
    if (scores.size === 0) return undefined;
    const eligible = candidates
      .map(entry => ({ entry, snapshot: scores.get(entry.id) }))
      .filter(
        item =>
          item.snapshot !== undefined &&
          item.snapshot.score !== null &&
          item.snapshot.executions >= this.minScoredExecutions
      );
    if (eligible.length === 0) return undefined;
    const best = Math.max(...eligible.map(item => item.snapshot!.score!));
    const winners = eligible.filter(item => item.snapshot!.score === best).map(item => item.entry);
    if (winners.length === 1) return winners[0];
    return this.pick(winners);
  }

  private pick(candidates: readonly AgentRuntimeRegistration[]): AgentRuntimeRegistration {
    if (this.strategy === "first_healthy") return candidates[0]!;
    if (this.strategy === "round_robin") {
      const chosen = candidates[this.cursor % candidates.length]!;
      this.cursor = (this.cursor + 1) % candidates.length;
      return chosen;
    }
    return [...candidates].sort((a, b) => this.loadOf(a.id) - this.loadOf(b.id))[0]!;
  }
}

function describeRequirements(required: Partial<AgentCapability> | undefined): string {
  if (!required) return "the requested capabilities";
  return Object.entries(required)
    .map(([key, value]) => `${key}=${String(value)}`)
    .join(", ");
}
