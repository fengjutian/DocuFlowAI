/**
 * The extension host, as a program.
 *
 * The editor starts this program and talks to it in JSON-RPC, one message
 * per line: the editor writes to its input and reads its output. Nothing of
 * the host runs inside the editor — that is the point: a host that crashes
 * takes its own process with it, not the window.
 *
 * The conversation goes **both ways**. The editor asks the host to load an
 * extension and to run a command; the host asks the editor for the roots of
 * the workspace, for the text of a file, for the file that is open now.
 *
 * That is why the loop below does not wait for the answer before it reads
 * the next line: an extension that is running may be waiting for the
 * editor, and the editor is waiting for the host to read its question. The
 * two would wait for each other for ever. So the work of the editor's
 * questions is put aside, the loop keeps reading, and the questions of the
 * host are written out as they come.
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

function write(
  message: HostReply | { jsonrpc: "2.0"; method: string; params: Record<string, unknown> } | { jsonrpc: "2.0"; id: number; method: string; params: Record<string, unknown> }
): void {
  process.stdout.write(`${JSON.stringify(message)}\n`);
}

/** Writes the questions the host has for the editor. */
function writeTheQuestions(): void {
  for (const question of host.takeOutgoing()) {
    write(question);
  }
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

function isAnswer(value: unknown): value is {
  jsonrpc: "2.0";
  id: number;
  result?: unknown;
  error?: { code: number; message: string };
} {
  if (typeof value !== "object" || value === null) return false;
  const object = value as Record<string, unknown>;
  return object["jsonrpc"] === "2.0" && typeof object["id"] === "number" && object["method"] === undefined;
}

async function main(): Promise<void> {
  const lines = createInterface({ input: process.stdin, crlfDelay: Number.POSITIVE_INFINITY });
  // The questions of the host are written out as they come: an extension
  // that is running may be waiting for the editor, and the editor will not
  // answer what it has not been asked.
  const ticker = setInterval(writeTheQuestions, 10);
  // The questions of the editor are answered one after the other, so that
  // their answers come in the order the questions came.
  let chain: Promise<void> = Promise.resolve();
  try {
    for await (const line of lines) {
      if (line.trim() === "") continue;
      let parsed: unknown;
      try {
        parsed = JSON.parse(line);
      } catch (error) {
        write({
          jsonrpc: "2.0",
          id: 0,
          error: { code: -32700, message: `编辑器发来的不是 JSON：${messageOf(error)}` }
        });
        continue;
      }
      if (isAnswer(parsed)) {
        // The editor answered a question of the host: the answer wakes up
        // the extension that asked.
        const error = parsed.error;
        if (error === undefined) {
          host.resolve(parsed.id, parsed.result);
        } else {
          host.refuse(parsed.id, error.message);
        }
        continue;
      }
      if (!isRequest(parsed)) {
        write({
          jsonrpc: "2.0",
          id: 0,
          error: { code: -32700, message: "编辑器发来的不是一条请求" }
        });
        continue;
      }
      chain = chain
        .then(() => host.handle(parsed))
        .then((outcome) => {
          write(outcome.reply);
          for (const notification of outcome.notifications) {
            write(notification);
          }
        })
        .catch((error: unknown) => {
          write({
            jsonrpc: "2.0",
            id: parsed.id,
            error: { code: -32603, message: messageOf(error) }
          });
        });
      writeTheQuestions();
    }
    await chain;
  } finally {
    clearInterval(ticker);
  }
}

main().catch((error: unknown) => {
  process.stderr.write(`extension host failed: ${messageOf(error)}\n`);
  process.exitCode = 1;
});
