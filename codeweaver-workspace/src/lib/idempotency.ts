/**
 * The name of one submission intent (DF-1107).
 *
 * The server answers a repeated key with the execution it already started, so the console can
 * retry a request whose answer it never received without starting the work twice.
 *
 * The key is random rather than derived from the payload: the user is allowed to run the same
 * prompt twice, and a key derived from the content would make the second run a replay of the
 * first. Which key belongs to which payload is decided by the dialog that issues it.
 */
export function newIdempotencyKey(): string {
  const source = globalThis.crypto;
  if (source && typeof source.randomUUID === "function") return source.randomUUID();
  // `randomUUID` needs a secure context; `getRandomValues` does not, so this path keeps the
  // console working in a plain http window instead of failing at the moment of submission.
  const bytes = new Uint8Array(16);
  if (source && typeof source.getRandomValues === "function") {
    source.getRandomValues(bytes);
    return Array.from(bytes, byte => byte.toString(16).padStart(2, "0")).join("");
  }
  return `key-${Date.now().toString(16)}-${Math.random().toString(16).slice(2)}`;
}
