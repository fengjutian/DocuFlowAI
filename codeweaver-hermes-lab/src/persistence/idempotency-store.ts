import { mkdir, readFile, rename, unlink, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { createHash } from "node:crypto";

/**
 * The answers a request key has already produced (DF-1107).
 *
 * A client that retries a request whose answer it never received must not start a second
 * execution. The key is the client's promise that two requests are one intent; this file is
 * where the server's answer to that intent is kept.
 *
 * Two rules:
 * 1. The write is atomic: a temporary file is written and then renamed over the target, so a
 *    process that dies mid-write leaves the previous index intact instead of half a file.
 * 2. The read is strict: every field is validated, and an index that cannot be understood is an
 *    error with a path and a reason — the same posture the runtime configuration takes (DF-0302).
 *    A half-understood index would either drop a key (a duplicate execution) or answer the wrong
 *    request (an execution that belongs to somebody else's intent).
 */

export const IDEMPOTENCY_VERSION = 1;

/** How long a key is remembered: long enough to cover a retry, short enough to keep the file small. */
export const IDEMPOTENCY_TTL_MS = 24 * 60 * 60 * 1000;

/** The most keys the index keeps. The oldest are dropped first. */
export const IDEMPOTENCY_MAX_RECORDS = 500;

export interface IdempotencyRecord {
  /** The task the request was for. A key is scoped to the task it was used with. */
  taskId: string;
  /** The client-supplied key. */
  key: string;
  /** The execution this key produced. */
  executionId: string;
  /** The fingerprint of the request the key was first used with. */
  fingerprint: string;
  /** The runtime that ran it, so a replayed answer can name it without asking the registry. */
  runtimeType: string;
  contextSnapshotId: string;
  policySnapshotId: string;
  promptSnapshotId: string;
  createdAt: string;
}

export interface IdempotencyDocument {
  version: number;
  records: IdempotencyRecord[];
}

/**
 * An index that could not be read or could not be understood.
 *
 * The path and the reason are part of the error, because "the index is broken" is not actionable.
 */
export class IdempotencyError extends Error {
  constructor(
    message: string,
    public readonly path: string,
    public readonly reason: string
  ) {
    super(message);
    this.name = "IdempotencyError";
  }
}

/**
 * Two requests are the same intent when their bodies are the same — the fingerprint is what
 * makes "same key, different body" a conflict instead of a replay.
 */
export function fingerprintOf(value: unknown): string {
  return createHash("sha256").update(canonicalJson(value)).digest("hex");
}

/** A stable JSON rendering: object keys sorted, so key order never changes the fingerprint. */
function canonicalJson(value: unknown): string {
  if (value === null || typeof value !== "object") return JSON.stringify(value) ?? "null";
  if (Array.isArray(value)) return `[${value.map(canonicalJson).join(",")}]`;
  const entries = Object.entries(value as Record<string, unknown>)
    .filter(([, item]) => item !== undefined)
    .sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0));
  return `{${entries.map(([key, item]) => `${JSON.stringify(key)}:${canonicalJson(item)}`).join(",")}}`;
}

export function parseIdempotencyDocument(raw: string, path: string): IdempotencyDocument {
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch (error) {
    throw new IdempotencyError(
      `Idempotency index at ${path} is not valid JSON: ${error instanceof Error ? error.message : String(error)}`,
      path,
      "invalid_json"
    );
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    throw new IdempotencyError(`Idempotency index at ${path} must be a JSON object`, path, "not_an_object");
  }
  const document = parsed as Record<string, unknown>;
  if (document["version"] !== IDEMPOTENCY_VERSION) {
    throw new IdempotencyError(
      `Idempotency index at ${path} has version ${JSON.stringify(document["version"])}, but this build reads version ${IDEMPOTENCY_VERSION}`,
      path,
      "unsupported_version"
    );
  }
  const records = document["records"];
  if (!Array.isArray(records)) {
    throw new IdempotencyError(`Idempotency index at ${path} must have a 'records' array`, path, "invalid_records");
  }
  return { version: IDEMPOTENCY_VERSION, records: records.map((entry, index) => parseRecord(entry, index, path)) };
}

function parseRecord(value: unknown, index: number, path: string): IdempotencyRecord {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    throw new IdempotencyError(
      `Idempotency index at ${path} has a record at position ${index} that is not an object`,
      path,
      "invalid_record"
    );
  }
  const record = value as Record<string, unknown>;
  const strings = ["taskId", "key", "executionId", "fingerprint", "runtimeType", "createdAt"] as const;
  for (const field of strings) {
    const item = record[field];
    if (typeof item !== "string" || item.trim() === "") {
      throw new IdempotencyError(
        `Idempotency index at ${path} has a record at position ${index} without a non-empty '${field}'`,
        path,
        `invalid_${field}`
      );
    }
  }
  if (Number.isNaN(Date.parse(record["createdAt"] as string))) {
    throw new IdempotencyError(
      `Idempotency index at ${path} has a record at position ${index} whose 'createdAt' is not a timestamp`,
      path,
      "invalid_created_at"
    );
  }
  const snapshotIds = ["contextSnapshotId", "policySnapshotId", "promptSnapshotId"] as const;
  const snapshots: Partial<Record<(typeof snapshotIds)[number], string>> = {};
  for (const field of snapshotIds) {
    const item = record[field];
    if (typeof item !== "string") {
      throw new IdempotencyError(
        `Idempotency index at ${path} has a record at position ${index} without a '${field}'`,
        path,
        `invalid_${field}`
      );
    }
    snapshots[field] = item;
  }
  return {
    taskId: record["taskId"] as string,
    key: record["key"] as string,
    executionId: record["executionId"] as string,
    fingerprint: record["fingerprint"] as string,
    runtimeType: record["runtimeType"] as string,
    contextSnapshotId: snapshots.contextSnapshotId!,
    policySnapshotId: snapshots.policySnapshotId!,
    promptSnapshotId: snapshots.promptSnapshotId!,
    createdAt: record["createdAt"] as string
  };
}

/**
 * The idempotency index on disk.
 *
 * A missing file is not an error: a server that has never been asked to start anything starts
 * with an empty index. A file that exists but cannot be read is an error, and it stops the
 * server — the same decision the runtime configuration makes (DF-0302), for the same reason: a
 * server that cannot tell whether a request was already answered would start it twice.
 */
export class IdempotencyStore {
  constructor(private readonly root: string, private readonly fileName = "idempotency.json") {}

  get path(): string {
    return join(this.root, this.fileName);
  }

  async load(): Promise<IdempotencyRecord[]> {
    let raw: string;
    try {
      raw = await readFile(this.path, "utf8");
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === "ENOENT") return [];
      throw new IdempotencyError(
        `Idempotency index at ${this.path} could not be read: ${error instanceof Error ? error.message : String(error)}`,
        this.path,
        "unreadable"
      );
    }
    return parseIdempotencyDocument(raw, this.path).records;
  }

  async find(taskId: string, key: string): Promise<IdempotencyRecord | undefined> {
    const records = await this.load();
    return records.find(record => record.taskId === taskId && record.key === key);
  }

  /** Writes the index atomically: a temporary file, then a rename over the target. */
  async save(records: readonly IdempotencyRecord[]): Promise<void> {
    const target = this.path;
    const temporary = `${target}.tmp`;
    await mkdir(dirname(target), { recursive: true });
    try {
      await writeFile(
        temporary,
        `${JSON.stringify({ version: IDEMPOTENCY_VERSION, records }, null, 2)}\n`,
        "utf8"
      );
      await rename(temporary, target);
    } catch (error) {
      await unlink(temporary).catch(() => undefined);
      throw new IdempotencyError(
        `Idempotency index at ${target} could not be written: ${error instanceof Error ? error.message : String(error)}`,
        target,
        "unwritable"
      );
    }
  }

  /** Records the answer a key produced, dropping the entries that expired or overflowed. */
  async remember(record: IdempotencyRecord, now: Date = new Date()): Promise<void> {
    const records = await this.load();
    const kept = records.filter(item => !(item.taskId === record.taskId && item.key === record.key));
    kept.push(record);
    await this.save(prune(kept, now));
  }
}

/**
 * Drops the entries that are older than the TTL and, if there are still too many, the oldest ones.
 *
 * The newest entries are the ones a retry is likely to need: a client that waits a day before
 * retrying is not retrying, it is starting something new.
 */
export function prune(records: readonly IdempotencyRecord[], now: Date = new Date()): IdempotencyRecord[] {
  const cutoff = now.getTime() - IDEMPOTENCY_TTL_MS;
  const fresh = records
    .filter(record => {
      const recordedAt = Date.parse(record.createdAt);
      return !Number.isNaN(recordedAt) && recordedAt > cutoff;
    })
    .sort((left, right) => Date.parse(left.createdAt) - Date.parse(right.createdAt));
  return fresh.slice(Math.max(0, fresh.length - IDEMPOTENCY_MAX_RECORDS));
}
