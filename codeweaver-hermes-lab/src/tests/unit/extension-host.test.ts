import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { ExtensionHost } from "../../extension-host/host.js";
import type { HostOutcome, HostRequest } from "../../extension-host/host.js";

/** A folder of an extension, with the program that is given. */
function anExtension(program: string): string {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "codeweaver-extension-"));
  fs.writeFileSync(path.join(folder, "main.mjs"), program, "utf8");
  return folder;
}

function request(method: string, params: Record<string, unknown>, id = 1): HostRequest {
  return { jsonrpc: "2.0", id, method, params };
}

/** The result of a request, as a plain value. */
function result(outcome: HostOutcome): Record<string, unknown> {
  const reply = outcome.reply;
  assert.equal(reply.error, undefined, `the host said no: ${JSON.stringify(reply.error)}`);
  assert.ok(reply.result !== undefined, "the host answered with nothing");
  return reply.result as Record<string, unknown>;
}

test("host: the handshake is answered", async () => {
  const host = new ExtensionHost();
  const outcome = await host.handle(request("initialize", {}));
  const said = result(outcome);
  assert.equal(said["ok"], true);
  assert.equal(said["name"], "codeweaver-hermes");
});

test("host: an extension is loaded and the commands it brings are named", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => "ran");
}
`);
  const host = new ExtensionHost();
  const outcome = await host.handle(
    request("activate", { id: "one", folder, main: "./main.mjs" })
  );
  const said = result(outcome);
  assert.equal(said["ok"], true);
  assert.deepEqual(said["commands"], ["one.go"]);
  assert.deepEqual(host.loadedExtensions(), ["one"]);
});

test("host: a command of an extension is really run", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async (args) => "ran " + JSON.stringify(args));
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));
  const outcome = await host.handle(
    request("executeCommand", { command: "one.go", args: { n: 1 } })
  );
  const said = result(outcome);
  assert.equal(said["ok"], true);
  assert.equal(said["result"], 'ran {"n":1}');
});

test("host: what the extension says comes back as a notification", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => {
    context.log("a line of log");
    context.showInformationMessage("something for the person");
    return "done";
  });
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));
  const outcome = await host.handle(request("executeCommand", { command: "one.go" }));
  const methods = outcome.notifications.map((one) => one.method);
  assert.deepEqual(methods, ["log", "showMessage"]);
  assert.equal(outcome.notifications[0]?.params["message"], "a line of log");
  assert.equal(
    outcome.notifications[1]?.params["message"],
    "something for the person"
  );
});

test("host: a command that nobody has is said so", async () => {
  const host = new ExtensionHost();
  const outcome = await host.handle(request("executeCommand", { command: "none.go" }));
  assert.ok(outcome.reply.error !== undefined, "the host said no");
  assert.match(outcome.reply.error?.message ?? "", /none\.go/);
});

test("host: an extension that cannot be loaded says why", async () => {
  const host = new ExtensionHost();
  const outcome = await host.handle(
    request("activate", { id: "one", folder: "C:/nowhere", main: "./main.mjs" })
  );
  assert.ok(outcome.reply.error !== undefined, "the host said no");
  assert.match(outcome.reply.error?.message ?? "", /加载不了/);
});

test("host: an extension whose program has no activate is said so", async () => {
  const folder = anExtension("export const nothing = 1;\n");
  const host = new ExtensionHost();
  const outcome = await host.handle(
    request("activate", { id: "one", folder, main: "./main.mjs" })
  );
  assert.ok(outcome.reply.error !== undefined, "the host said no");
  assert.match(outcome.reply.error?.message ?? "", /activate/);
});

test("host: a command that fails says why", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => { throw new Error("it broke"); });
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));
  const outcome = await host.handle(request("executeCommand", { command: "one.go" }));
  assert.ok(outcome.reply.error !== undefined, "the host said no");
  assert.match(outcome.reply.error?.message ?? "", /it broke/);
});

test("host: a method that is not there is said so", async () => {
  const host = new ExtensionHost();
  const outcome = await host.handle(request("noSuchMethod", {}));
  assert.ok(outcome.reply.error !== undefined, "the host said no");
  assert.equal(outcome.reply.error?.code, -32601);
});
