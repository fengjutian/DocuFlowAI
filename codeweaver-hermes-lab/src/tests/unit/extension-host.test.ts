import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { ExtensionHost } from "../../extension-host/host.js";
import type { HostOutcome, HostQuestion, HostRequest } from "../../extension-host/host.js";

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

/** Waits for the question the host has for the editor. */
async function waitForQuestion(host: ExtensionHost): Promise<HostQuestion> {
  const deadline = Date.now() + 2_000;
  while (Date.now() < deadline) {
    const questions = host.takeOutgoing();
    const question = questions[0];
    if (question !== undefined) return question;
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
  throw new Error("the host asked nothing");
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

test("host: an extension can ask the editor for the roots of the workspace", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => {
    const folders = await context.workspaceFolders();
    return "folders: " + folders.join(",");
  });
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));

  // The command waits for the answer of the editor: the host does not
  // answer it by itself.
  const running = host.handle(request("executeCommand", { command: "one.go" }));
  const question = await waitForQuestion(host);
  assert.equal(question.method, "workspace/workspaceFolders");

  host.resolve(question.id, { folders: ["C:/work"] });
  const outcome = await running;
  const said = result(outcome);
  assert.equal(said["result"], "folders: C:/work");
});

test("host: an extension can ask the editor for the text of a file", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => {
    const file = await context.readFile("C:/work/notes.txt");
    return "text: " + file.text;
  });
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));

  const running = host.handle(request("executeCommand", { command: "one.go" }));
  const question = await waitForQuestion(host);
  assert.equal(question.method, "workspace/readFile");
  assert.equal(question.params["path"], "C:/work/notes.txt");

  host.resolve(question.id, { path: "C:/work/notes.txt", text: "the notes" });
  const outcome = await running;
  const said = result(outcome);
  assert.equal(said["result"], "text: the notes");
});

test("host: a question the editor refuses says why to the extension", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => {
    const file = await context.readFile("C:/work/nowhere.txt");
    return "text: " + file.text;
  });
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));

  const running = host.handle(request("executeCommand", { command: "one.go" }));
  const question = await waitForQuestion(host);
  host.refuse(question.id, "读不了 C:/work/nowhere.txt：没有这个文件");

  const outcome = await running;
  assert.ok(outcome.reply.error !== undefined, "the host said no");
  assert.match(outcome.reply.error?.message ?? "", /读不了/);
});

test("host: the editor says when there is no file open", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => {
    const file = await context.activeFile();
    return file === null ? "no file" : "file: " + file.path;
  });
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));

  const running = host.handle(request("executeCommand", { command: "one.go" }));
  const question = await waitForQuestion(host);
  assert.equal(question.method, "editor/activeFile");

  host.resolve(question.id, null);
  const outcome = await running;
  const said = result(outcome);
  assert.equal(said["result"], "no file");
});

test("host: an extension can make the editor replace the selection", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => {
    await context.replaceSelection("new text");
    return "done";
  });
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));

  const running = host.handle(request("executeCommand", { command: "one.go" }));
  const question = await waitForQuestion(host);
  assert.equal(question.method, "editor/replaceSelection");
  assert.equal(question.params["text"], "new text");

  host.resolve(question.id, { ok: true });
  const outcome = await running;
  const said = result(outcome);
  assert.equal(said["result"], "done");
});

test("host: an extension can make the editor move the caret", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => {
    await context.setSelection(3, 5);
    return "done";
  });
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));

  const running = host.handle(request("executeCommand", { command: "one.go" }));
  const question = await waitForQuestion(host);
  assert.equal(question.method, "editor/setSelection");
  assert.equal(question.params["line"], 3);
  assert.equal(question.params["column"], 5);

  host.resolve(question.id, { ok: true });
  const outcome = await running;
  const said = result(outcome);
  assert.equal(said["result"], "done");
});

test("host: an extension can make the editor write a file", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => {
    await context.writeFile("C:/work/a.txt", "the text");
    return "done";
  });
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));

  const running = host.handle(request("executeCommand", { command: "one.go" }));
  const question = await waitForQuestion(host);
  assert.equal(question.method, "workspace/writeFile");
  assert.equal(question.params["path"], "C:/work/a.txt");
  assert.equal(question.params["text"], "the text");

  host.resolve(question.id, { ok: true });
  const outcome = await running;
  const said = result(outcome);
  assert.equal(said["result"], "done");
});

test("host: a change the editor refuses says why to the extension", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => {
    await context.writeFile("C:/work/open.txt", "the text");
    return "done";
  });
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));

  const running = host.handle(request("executeCommand", { command: "one.go" }));
  const question = await waitForQuestion(host);
  host.refuse(question.id, "C:/work/open.txt 正开着，请用编辑器改它");

  const outcome = await running;
  assert.ok(outcome.reply.error !== undefined, "the host said no");
  assert.match(outcome.reply.error?.message ?? "", /正开着/);
});

test("host: an extension can make the editor change the text of another file", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => {
    await context.editFile("C:/work/a.txt", [
      { startLine: 1, startColumn: 1, endLine: 1, endColumn: 6, text: "新的" }
    ]);
    return "done";
  });
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));

  const running = host.handle(request("executeCommand", { command: "one.go" }));
  const question = await waitForQuestion(host);
  assert.equal(question.method, "workspace/editFile");
  assert.equal(question.params["path"], "C:/work/a.txt");
  const edits = question.params["edits"] as Array<Record<string, unknown>>;
  assert.equal(edits.length, 1);
  assert.equal(edits[0]?.["startLine"], 1);
  assert.equal(edits[0]?.["startColumn"], 1);
  assert.equal(edits[0]?.["endLine"], 1);
  assert.equal(edits[0]?.["endColumn"], 6);
  assert.equal(edits[0]?.["text"], "新的");

  host.resolve(question.id, { ok: true });
  const outcome = await running;
  const said = result(outcome);
  assert.equal(said["result"], "done");
});

test("host: a change of another file that the editor refuses says why", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => {
    await context.editFile("C:/work/a.txt", [
      { startLine: 9, startColumn: 1, endLine: 9, endColumn: 2, text: "x" }
    ]);
    return "done";
  });
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));

  const running = host.handle(request("executeCommand", { command: "one.go" }));
  const question = await waitForQuestion(host);
  host.refuse(question.id, "第 1 处改动的起点：这个文件只有 2 行，没有第 9 行");

  const outcome = await running;
  assert.ok(outcome.reply.error !== undefined, "the host said no");
  assert.match(outcome.reply.error?.message ?? "", /第 9 行/);
});

test("host: an extension can put rows into a view of the side bar", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => {
    await context.setViewItems("one.panel", [
      { title: "第一条", detail: "说明", command: "one.go" },
      { title: "第二条" }
    ]);
    return "done";
  });
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));

  const running = host.handle(request("executeCommand", { command: "one.go" }));
  const question = await waitForQuestion(host);
  assert.equal(question.method, "view/setItems");
  assert.equal(question.params["view"], "one.panel");
  const items = question.params["items"] as Array<Record<string, unknown>>;
  assert.equal(items.length, 2);
  assert.equal(items[0]?.["title"], "第一条");
  assert.equal(items[0]?.["detail"], "说明");
  assert.equal(items[0]?.["command"], "one.go");
  assert.equal(items[1]?.["title"], "第二条");

  host.resolve(question.id, { ok: true });
  const outcome = await running;
  assert.equal(result(outcome)["result"], "done");
});

test("host: a view the editor refuses says why", async () => {
  const folder = anExtension(`
export function activate(context) {
  context.registerCommand("one.go", async () => {
    await context.setViewItems("nothing.likes.this", []);
    return "done";
  });
}
`);
  const host = new ExtensionHost();
  await host.handle(request("activate", { id: "one", folder, main: "./main.mjs" }));

  const running = host.handle(request("executeCommand", { command: "one.go" }));
  const question = await waitForQuestion(host);
  host.refuse(question.id, "没有这个视图：nothing.likes.this");

  const outcome = await running;
  assert.ok(outcome.reply.error !== undefined, "the host said no");
  assert.match(outcome.reply.error?.message ?? "", /没有这个视图/);
});
