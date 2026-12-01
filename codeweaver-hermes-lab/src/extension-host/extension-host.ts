/**
 * The extension host, as a program.
 *
 * The editor starts this program and talks to it in JSON-RPC, one message
 * per line: the editor writes to its input and reads its output. Nothing of
 * the host runs inside the editor — that is the point: a host that crashes
 * takes its own process with it, not the window.
 *
 * The program is thin on purpose: it reads the lines, hands them to the
 * host, and writes what the host said. Everything that can be wrong with
 * the conversation itself lives in `host.ts`, where it can be tested without
 * a process.
 */

import { createInterface } from "node:readline";
import { ExtensionHost, messageOf } from "./host.js";
import type { HostReply, HostRequest } from "./host.js";

const host = new ExtensionHost();

/**
 * The console of the program belongs to the protocol.
 *
 * The standard output carries the messages of the conversation, one line
 * each. An extension that writes to the console must not break it, so what
 * it writes goes into the log of the editor instead.
 */
console.log = (...args: unknown[]): void => {
  host.note(args.map((one) => String(one)).join(" "));
};

function write(message: HostReply | { jsonrpc: "2.0"; method: string; params: Record<string, unknown> }): void {
  process.stdout.write(`${JSON.stringify(message)}\n`);
}

function isRequest(value: unknown): value is HostRequest {
  if (typeof value !== "object" || value === null) return false;
  const object = value as Record<string, unknown>;
  return (
    object["jsonrpc"] === "2.0" &&
    typeof object["id"] === "number" &&
    typeof object["method"] === "string"
  );
}

async function main(): Promise<void> {
  const lines = createInterface({ input: process.stdin, crlfDelay: Number.POSITIVE_INFINITY });
  for await (const line of lines) {
    if (line.trim() === "") continue;
    let request: HostRequest;
    try {
      const parsed: unknown = JSON.parse(line);
      if (!isRequest(parsed)) {
        write({
          jsonrpc: "2.0",
          id: 0,
          error: { code: -32700, message: "编辑器发来的不是一条请求" }
        });
        continue;
      }
      request = parsed;
    } catch (error) {
      write({
        jsonrpc: "2.0",
        id: 0,
        error: { code: -32700, message: `编辑器发来的不是 JSON：${messageOf(error)}` }
      });
      continue;
    }
    const outcome = await host.handle(request);
    write(outcome.reply);
    for (const notification of outcome.notifications) {
      write(notification);
    }
    if (request.method === "shutdown") {
      return;
    }
  }
}

main().catch((error: unknown) => {
  process.stderr.write(`extension host failed: ${messageOf(error)}\n`);
  process.exitCode = 1;
});
