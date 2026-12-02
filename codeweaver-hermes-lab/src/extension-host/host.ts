/**
 * The host of the extensions, as a program of its own.
 *
 * The editor starts this program and talks to it in JSON-RPC, one message
 * per line. The host is the one that loads the extensions: only it knows
 * which file of an extension is the program, and how that program is to be
 * loaded.
 *
 * The first version of the extension API is the smallest one that lets a
 * real extension do one real thing:
 *
 * ```js
 * export function activate(context) {
 *   context.registerCommand("one.go", async () => {
 *     context.log("running");
 *     context.showInformationMessage("跑完了");
 *   });
 * }
 * ```
 *
 * The context is what the extension is given when it is loaded. It has four
 * things: which extension it is, where it lives, how it adds a command, and
 * how it says something. The whole of the API — reading files, reaching the
 * editor, side bar views — comes later.
 */

import { pathToFileURL } from "node:url";
import path from "node:path";

/** A question of the editor. */
export interface HostRequest {
  jsonrpc: "2.0";
  id: number;
  method: string;
  params?: Record<string, unknown>;
}

/** The answer of the host. */
export interface HostReply {
  jsonrpc: "2.0";
  id: number;
  result?: unknown;
  error?: { code: number; message: string };
}

/** Something the host says without being asked. */
export interface HostNotification {
  jsonrpc: "2.0";
  method: string;
  params: Record<string, unknown>;
}

/** A question of the host, in the other direction: the host asks the editor. */
export interface HostQuestion {
  jsonrpc: "2.0";
  id: number;
  method: string;
  params: Record<string, unknown>;
}

/** What the host says about one request. */
export interface HostOutcome {
  reply: HostReply;
  notifications: HostNotification[];
}

/** The function that runs a command of an extension. */
export type CommandHandler = (args: unknown) => unknown;

/** The file the editor has open, or the one on the disk. */
export interface ExtensionFile {
  /** Where the file is. */
  path: string;
  /** What is in it. */
  text: string;
}

/**
 * One change of the text of a file.
 *
 * The places are counted the way the editor counts them: the line and the
 * column both start at one, and the column counts characters, not bytes.
 *
 * The two columns are **places**: the column is the place *before* the
 * character of that number, the same way the status bar counts the column of
 * a caret. The characters between the two places are the ones that change —
 * to replace five characters, the end is the sixth column.
 */
export interface TextEdit {
  /** The line the change starts at, counted from one. */
  startLine: number;
  /** The column the change starts at, counted from one. */
  startColumn: number;
  /** The line the change ends at, counted from one. */
  endLine: number;
  /** The column the change ends at, counted from one. */
  endColumn: number;
  /** The text that goes there. */
  text: string;
}

/** What an extension is given when it is loaded. */
export interface ExtensionContext {
  /** The id of the extension. */
  readonly extensionId: string;
  /** The folder the extension lives in. */
  readonly extensionPath: string;
  /** Adds a command to the editor. */
  registerCommand(command: string, handler: CommandHandler): void;
  /** Writes a line into the log of the editor. */
  log(message: string): void;
  /** Says something to the person who is using the editor. */
  showInformationMessage(message: string): void;
  /** The roots of the workspace the editor has open. */
  workspaceFolders(): Promise<string[]>;
  /** The text of a file of the workspace. */
  readFile(path: string): Promise<ExtensionFile>;
  /** The file that is open in the editor now, when there is one. */
  activeFile(): Promise<ExtensionFile | null>;
  /**
   * Replaces the selection of the file that is open with `text`.
   *
   * The change is one transaction: the person undoes the whole of it with
   * one undo.
   */
  replaceSelection(text: string): Promise<void>;
  /** Moves the caret to the line and the column, both counted from one. */
  setSelection(line: number, column: number): Promise<void>;
  /**
   * Writes a file on the disk.
   *
   * A file that is open in the editor cannot be written this way: the text
   * on the screen and the text on the disk would not be the same text.
   */
  writeFile(path: string, text: string): Promise<void>;
  /**
   * Changes the text of a file.
   *
   * The file may be any file: one that is open in the editor is changed in
   * the editor (the person undoes the whole of it with one undo), and one
   * that is not open is changed on the disk (and that cannot be undone in
   * the editor).
   *
   * The changes are put in at once: they are one change, and they either all
   * happen or none of them does.
   */
  editFile(path: string, edits: TextEdit[]): Promise<void>;
  /**
   * Puts rows into a view of the side bar.
   *
   * The rows are the whole content of the view: a call replaces what was
   * there, it does not add to it.
   */
  setViewItems(view: string, items: ViewItem[]): Promise<void>;
}

/**
 * One row of a view of the side bar.
 */
export interface ViewItem {
  /** What the row says. */
  title: string;
  /** What is written on the right of it. */
  detail?: string;
  /** The command that runs when the row is clicked. */
  command?: string;
}

/** The program of an extension, in either of the two shapes it may have. */
interface ExtensionModule {
  activate?: (context: ExtensionContext) => unknown;
  default?: {
    activate?: (context: ExtensionContext) => unknown;
  };
}

/** The text of a mistake, in one line. */
export function messageOf(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}

/**
 * The host: the conversation, and the extensions it has loaded.
 *
 * The class knows nothing about the editor's window: it answers what it is
 * asked and says what it has to say. That is what makes it testable without
 * a screen.
 */
export class ExtensionHost {
  private readonly handlers = new Map<string, CommandHandler>();
  private readonly loaded = new Set<string>();
  private readonly pending: HostNotification[] = [];
  private readonly outgoing: HostQuestion[] = [];
  private readonly questions = new Map<
    number,
    { resolve: (value: unknown) => void; reject: (reason: unknown) => void }
  >();
  private nextQuestion = 1;

  /** The commands the loaded extensions have added. */
  commands(): string[] {
    return [...this.handlers.keys()];
  }

  /** The extensions that are loaded. */
  loadedExtensions(): string[] {
    return [...this.loaded];
  }

  /** Says something to the editor, without being asked. */
  note(message: string): void {
    this.pending.push({
      jsonrpc: "2.0",
      method: "log",
      params: { level: "info", message }
    });
  }

  /** The notifications that were made since the last time. */
  takeNotifications(): HostNotification[] {
    return this.pending.splice(0, this.pending.length);
  }

  /**
   * Asks the editor something, and waits for the answer.
   *
   * The question is not sent right away: it is put aside, and the program
   * writes it when it gets to it. The answer carries the number of the
   * question, so that it finds its own question — the host may have more
   * than one question waiting at the same time.
   */
  ask(method: string, params: Record<string, unknown> = {}): Promise<unknown> {
    const id = this.nextQuestion;
    this.nextQuestion += 1;
    return new Promise((resolve, reject) => {
      this.questions.set(id, { resolve, reject });
      this.outgoing.push({ jsonrpc: "2.0", id, method, params });
    });
  }

  /** The questions that are to be sent to the editor. */
  takeOutgoing(): HostQuestion[] {
    return this.outgoing.splice(0, this.outgoing.length);
  }

  /** The answer of the editor to a question. */
  resolve(id: number, result: unknown): void {
    const waiting = this.questions.get(id);
    if (waiting === undefined) return;
    this.questions.delete(id);
    waiting.resolve(result);
  }

  /** The answer of the editor that says the question could not be answered. */
  refuse(id: number, message: string): void {
    const waiting = this.questions.get(id);
    if (waiting === undefined) return;
    this.questions.delete(id);
    waiting.reject(new Error(message));
  }

  /** Answers one request of the editor. */
  async handle(request: HostRequest): Promise<HostOutcome> {
    const outcome = await this.answer(request);
    // Whatever the extension said while the request was answered goes with
    // it: the editor hears the extension in the same breath.
    outcome.notifications = this.takeNotifications();
    return outcome;
  }

  /** The answer itself, without the notifications. */
  private async answer(request: HostRequest): Promise<HostOutcome> {
    switch (request.method) {
      case "initialize":
        return this.outcome(request, { ok: true, name: "codeweaver-hermes" });
      case "activate":
        return this.activate(request);
      case "executeCommand":
        return this.execute(request);
      case "shutdown":
        return this.outcome(request, { ok: true });
      default:
        return this.failure(request, -32601, `没有这个方法：${request.method}`);
    }
  }

  /** Loads an extension and answers what it brought. */
  private async activate(request: HostRequest): Promise<HostOutcome> {
    const params = request.params ?? {};
    const id = String(params["id"] ?? "");
    const folder = String(params["folder"] ?? "");
    const main = String(params["main"] ?? "");
    if (id === "" || folder === "" || main === "") {
      return this.failure(request, -32602, "加载扩展要说清楚是哪一个");
    }
    if (this.loaded.has(id)) {
      return this.outcome(request, { ok: true, extension: id, commands: this.commands() });
    }
    const file = path.resolve(folder, main);
    let loaded: ExtensionModule;
    try {
      loaded = (await import(pathToFileURL(file).href)) as ExtensionModule;
    } catch (error) {
      return this.failure(
        request,
        -32000,
        `扩展 ${id} 的程序加载不了：${messageOf(error)}`
      );
    }
    const activate = loaded.activate ?? loaded.default?.activate;
    if (typeof activate !== "function") {
      return this.failure(request, -32000, `扩展 ${id} 的程序没有 activate`);
    }
    const registered: string[] = [];
    const context: ExtensionContext = {
      extensionId: id,
      extensionPath: folder,
      registerCommand: (command: string, handler: CommandHandler): void => {
        this.handlers.set(command, handler);
        registered.push(command);
      },
      log: (message: string): void => {
        this.pending.push({
          jsonrpc: "2.0",
          method: "log",
          params: { level: "info", message }
        });
      },
      showInformationMessage: (message: string): void => {
        this.pending.push({
          jsonrpc: "2.0",
          method: "showMessage",
          params: { level: "info", message }
        });
      },
      workspaceFolders: async (): Promise<string[]> => {
        const answer = (await this.ask("workspace/workspaceFolders")) as {
          folders?: string[];
        };
        return answer.folders ?? [];
      },
      readFile: async (path: string): Promise<ExtensionFile> => {
        return (await this.ask("workspace/readFile", { path })) as ExtensionFile;
      },
      activeFile: async (): Promise<ExtensionFile | null> => {
        return (await this.ask("editor/activeFile")) as ExtensionFile | null;
      },
      replaceSelection: async (text: string): Promise<void> => {
        await this.ask("editor/replaceSelection", { text });
      },
      setSelection: async (line: number, column: number): Promise<void> => {
        await this.ask("editor/setSelection", { line, column });
      },
      writeFile: async (path: string, text: string): Promise<void> => {
        await this.ask("workspace/writeFile", { path, text });
      },
      editFile: async (path: string, edits: TextEdit[]): Promise<void> => {
        await this.ask("workspace/editFile", { path, edits });
      },
      setViewItems: async (view: string, items: ViewItem[]): Promise<void> => {
        await this.ask("view/setItems", { view, items });
      }
    };
    try {
      await activate(context);
    } catch (error) {
      return this.failure(
        request,
        -32000,
        `扩展 ${id} 的 activate 跑失败了：${messageOf(error)}`
      );
    }
    this.loaded.add(id);
    return this.outcome(request, { ok: true, extension: id, commands: registered });
  }

  /** Runs a command of an extension and answers what it did. */
  private async execute(request: HostRequest): Promise<HostOutcome> {
    const params = request.params ?? {};
    const command = String(params["command"] ?? "");
    const args = params["args"];
    const handler = this.handlers.get(command);
    if (handler === undefined) {
      return this.failure(request, -32601, `没有叫 ${command} 的命令`);
    }
    try {
      const result = await handler(args);
      return this.outcome(request, { ok: true, result: result ?? null });
    } catch (error) {
      return this.failure(
        request,
        -32000,
        `命令 ${command} 跑失败了：${messageOf(error)}`
      );
    }
  }

  /** The answer of a request that worked. */
  private outcome(request: HostRequest, result: unknown): HostOutcome {
    return {
      reply: { jsonrpc: "2.0", id: request.id, result },
      notifications: []
    };
  }

  /** The answer of a request that did not work. */
  private failure(request: HostRequest, code: number, message: string): HostOutcome {
    return {
      reply: { jsonrpc: "2.0", id: request.id, error: { code, message } },
      notifications: []
    };
  }
}
