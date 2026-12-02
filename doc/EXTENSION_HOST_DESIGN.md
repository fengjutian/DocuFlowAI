# 扩展生态（V0.10.0）设计

文档状态：草案（组件先行；产品版本仍是 `0.9.0`）
更新日期：2026-12-01

编辑器现在有命令、工作区、语言服务、调试、Git、Agent——**每一件都是编辑器自己写死的**。扩展生态要解决的是另一件事：**让别人往编辑器里加东西，而不用重新编译它**。

这份文档定三件事：扩展长什么样（清单）、扩展从哪里来（发现与启停）、扩展怎么跑起来（宿主与 API）。第三件还没开始，前两件的**纯计算部分**已经落地在 `editor/crates/extensions`。

## 1. 扩展是什么

一个扩展是**一个文件夹**，里面有一份 `extension.json`：

```json
{
  "name": "rust-tools",
  "displayName": "Rust Tools",
  "version": "1.2.0",
  "publisher": "codeweaver",
  "description": "A few commands for Rust projects",
  "engines": { "codeweaver": ">=0.10.0" },
  "main": "./main.js",
  "activationEvents": ["onCommand:rust-tools.format"],
  "contributes": {
    "commands": [
      { "command": "rust-tools.format", "title": "格式化 Rust 工程" }
    ],
    "views": {
      "sidebar": [
        { "id": "rust-tools.panel", "name": "Rust 工具" }
      ]
    },
    "menus": {
      "view/title": [
        { "command": "rust-tools.format", "when": "view == rust-tools.panel" }
      ]
    }
  }
}
```

| 字段 | 必填 | 含义 |
|---|---|---|
| `name` | 是 | 扩展自己的名字，只能用小写字母、数字、`-` `_` `.`——它会进每一条命令的 id |
| `version` | 是 | `主.次.修订`，三段数字 |
| `engines.codeweaver` | 是 | 给哪个版本的编辑器写的（现在只记录，不做版本比较） |
| `displayName` | 否 | 给人看的名字；缺省用 `name` |
| `publisher` | 否 | 作者；有它时扩展的 id 是 `publisher.name` |
| `main` | 否 | 扩展的程序（相对扩展文件夹）；**没有 `main` 的扩展只有清单，不启动** |
| `activationEvents` | 否 | 什么时候启动它（现在只记录） |
| `contributes.commands` | 否 | 它加进来的命令：`command`（id）与 `title`（面板里给人看的名字） |
| `contributes.views` | 否 | 它加进来的视图：`{ "sidebar": [ { "id": "…", "name": "…" } ] }`——**只有 `sidebar` 一个容器认识**，别的容器名是清单的错 |
| `contributes.menus` | 否 | 它加进来的菜单项：`{ "view/title": [ { "command": "…", "when": "view == …" } ] }`——**只有 `view/title` 一个菜单认识**，**条件只认 `view == <视图 id>` 一种** |

**读不出来的清单不是半个扩展**：缺 `name`、缺 `version`、缺 `engines`、`main` 写成绝对路径、命令重名——每一种都**逐条说清楚**，这份清单不被采用。

## 2. 扩展从哪里来

两个文件夹，按顺序读：

1. **用户的**：`%APPDATA%\CodeWeaver\extensions`；
2. **工程的**：`<工程根>\.codeweaver\extensions`。

每个子文件夹是**一个扩展**（里面有 `extension.json` 才算；没有清单的文件夹跳过，不报错）。同一个 id 装了两份时，**先读到的那份赢**，并说明另一份在哪。

**启停不写进扩展的文件夹**：扩展的文件夹是扩展自己的，删掉重装就是新的一份。启停单独记在 `%APPDATA%\CodeWeaver\extensions.json`：

```json
{ "disabled": ["codeweaver.rust-tools"] }
```

没被点名的扩展就是开着的。

## 3. 已经落地的组件

`editor/crates/extensions`（23 个单测，不认识窗口）：

- `manifest::{parse, read, Manifest, Contribution}`——清单的读取与校验；
- `discovery::{discover, user_folder, project_folder, Installed, Discovery}`——找文件夹、去重、按启停状态标记；
- `store::{read, write, Store, user_path}`——启停状态的文件读写。

`editor/crates/extension-host`（10 + 6 个单测，不认识窗口）：

- `protocol`——JSON-RPC 2.0，一行一条；`initialize` / `executeCommand` / `shutdown` / `log` / `showMessage`；
- `client`——起宿主进程、写一行、读一行（读在**自己的线程**上）、非阻塞 `drain`、关停超时后 kill；
- `fake-extension-host`——给检查用的假宿主：它会回答、会报未知方法、会秒退、会写坏行。

它**不启动任何程序**：这是有意的。清单与发现是纯计算，能不开窗口、不起进程地测；宿主是下一层。

**已经接上窗口的**（DF-0920）：侧边栏的「扩展」分区列出装了的扩展（名字、版本、开/停），点击切换并写盘，空列表说文件夹，坏清单在行里说原因。

## 4. 还没做的（按顺序）

### 4.1 扩展视图（已完成）

侧边栏的「扩展」分区现在是**真的列表**：

- 列出装了哪些扩展（名字、版本、开/停）；
- 点击切换开/停，立刻写进 `extensions.json`，写不进去要说；
- 清单读不出来时，**在列表里说哪一份、哪一条不对**；
- 一个都没装时，说清楚**把扩展放进哪个文件夹**。

**还没做的**：过滤/搜索、鼠标悬停的详情、安装/卸载。

### 4.2 扩展宿主（已接到窗口上，V0.10.0 DF-1001）

- 宿主是一个进程（Node/TypeScript，跑在已有的 Node 运行时里），编辑器通过 **JSON-RPC over stdio** 跟它说话——**协议、客户端、会话与真 Node 宿主都已经写好并验过**；
- 启动时机由 `activationEvents` 决定（第一版先支持 `onCommand` 与 `*`）；
- 编辑器发 `executeCommand`，宿主回结果；宿主可以发 `showMessage`、`applyEdit` 这类请求；
- **接到窗口上的部分**（V0.10.0）：编辑器起宿主进程（`--extension-host` / `CODEWEAVER_EXTENSION_HOST`）、把**开着且有 `main`** 的扩展交过去、扩展的命令进命令表（分组是扩展名）、跑一条命令先请宿主 `activate` 那个扩展再 `executeCommand`、宿主的 `showMessage` 进状态栏、`log` 进开发者面板；**关掉的扩展不交给宿主，命令也从命令表里拿掉**；宿主起不来、扩展加载不起来、命令没人接，**都要明说**。
- **还没有做的**：扩展 API 的完整面、扩展的安装与卸载、`activationEvents` 的完整语义、扩展的热重载、窗口级证据。

**环境约束**（写在 `AGENTS.md` 里）：仓库里的二进制是低完整性，**起不了中等完整性的 `node.exe`**。因此宿主的验收要么把二进制复制到工作区之外跑（像 `git-unit-check.ps1` / `dap-real-check.ps1`），要么先用一个**假的宿主进程**（仓库里的测试二进制）把协议钉住。后者能进 `cargo test`，前者才是「真 Node」的证据——两份证据分开记。真 Node 那一半的脚本是 `editor/tools/extension-host-check.ps1`（**不碰桌面**，本地就能跑）。

### 4.3 扩展 API 第一版

命令、菜单、侧边栏视图、文件读写、编辑器访问（读文本、设选区、插入文本）。第一版刻意小：**先让一个真实的扩展能做一件小事**，再扩展面。

**已经落地的那一小块**（V0.10.0 DF-1001 + DF-1002，够一个扩展真的跑起来、真的碰到编辑器）：

```js
export function activate(context) {
  context.registerCommand("one.go", async () => {
    const folders = await context.workspaceFolders();  // 工作区有几个根
    const file = await context.readFile("C:/proj/a.txt"); // { path, text }
    const open = await context.activeFile();             // { path, text } | null
    await context.replaceSelection("新的文本");           // 改当前打开的文件
    await context.setSelection(3, 5);                   // 第 3 行第 5 列
    await context.writeFile("C:/proj/b.txt", "内容");     // 写一个文件
    await context.editFile("C:/proj/c.txt", [            // 改另一个文件里的文本
      { startLine: 1, startColumn: 1, endLine: 1, endColumn: 6, text: "新的" }
    ]);
    await context.setViewItems("my-ext.panel", [        // 往自己的视图里放行
      { title: "第一条", detail: "说明", command: "my-ext.go" }
    ]);
    context.log("a line of log");             // → 开发者面板的日志
    context.showInformationMessage("跑完了");  // → 状态栏
    return "done";                             // → executeCommand 的结果
  });
}
```

`context` 上有十三样东西：扩展的 id、扩展的文件夹、`registerCommand`、`log`、`showInformationMessage`、`workspaceFolders`、`readFile`、`activeFile`、`replaceSelection`、`setSelection`、`writeFile`、`editFile`、`setViewItems`。

**对话是双向的**：后面这三个「问」的方法底下是**宿主反过来问编辑器**（`workspace/workspaceFolders`、`workspace/readFile`、`editor/activeFile`），编辑器**按编号回答**——所以扩展能同时等好几问，答案各自找各自的问题。**读不到的文件是被拒的，不是空文件**；**没有打开的文件是 `null`**。

**写的三条规矩**：

- **一次语义变更 = 一次事务**：扩展改了文本，**一次 `Ctrl+Z` 整体回退**（走编辑器自己的那套事务，不是绕过它改 buffer）。
- **行列从 1 起算，列按字符算**（一行中文里「第 3 列」是第三个字）；行或列不在那儿就**拒**，并说清楚是第几行、文件有几行。
- **开着的文件不能从外面写**：磁盘上的与屏幕上的会不是同一份文字，所以**拒**，并说清楚该用哪一个；没开着的写得成，而且**走编辑器自己的写路**（别人在磁盘上改过的文件不会被覆盖）。

**改别的文件里的文本**（`editFile(path, edits)`）另有一条规矩：**改当前文件是改编辑器手里的东西，改别的文件是改磁盘上的东西**——那个文件开着就改它的缓冲区，没开就写磁盘，**两种改法不能混**（混了屏幕上和磁盘上就是两份文字）。开着的那次**仍然是一次事务**（一次 `Ctrl+Z` 整体回退）；没开着的那次**撤销不回来**，状态栏**明说**。**起点与终点都是「位置」**：第 N 列是**第 N 个字之前**的那个位置，**终点是排他的**（要换掉五个字，终点写第 6 列）。

面再往两边长：**视图已经补上（DF-1006）**——清单里 `contributes.views` 声明的视图，**活动栏上多一个图标**，点它侧边栏就切过去，扩展用 `setViewItems` 把行推进来（**整份替换**），点一行跑它带的命令。**视图标题栏的按钮也补上了（DF-1007）**——清单里 `contributes.menus` 贡献的菜单项，在**那个视图的标题栏右边**画成一个按钮，**按下去跑那条命令**（按钮上写的是命令的标题，一处说清）。

### 4.4 安装与清单

从文件夹安装（拷贝到用户扩展目录）、启用/停用、卸载；`third_party` 与许可证清单照旧。

**装 zip 包（DF-1008）**：发布出来的扩展是一个 zip 包，所以「安装扩展…」的框**也认包的路径**——是文件夹就照旧装文件夹，是文件就当包解。包有两种形状：**清单在根**，或者**清单在一个文件夹里**（发布者最常见的打包方式）。

包是**外面来的、不可信的输入**，所以有两条闸：

- **包里的路径不许跑到扩展目录外面去**（zip slip）：条目名带 `..` 或是绝对路径 → **整个包拒掉**，明说是哪个条目；
- **id 必须是安全的文件夹名**：id 会被拼进路径，而 id 里的 `publisher` **清单没有查过**（`name` 查了）——带斜杠、带冒号、或是 Windows 留给自己用的名字（`CON`、`NUL` 那些）→ **拒**。**装文件夹那条老路也走同一道闸**。

还有一条是「不留残骸」：**解到一半坏掉 → 刚解出来的文件夹删掉**，扩展目录里不留半个扩展。包**不**解压到系统临时目录——仓库里的二进制是低完整性的，**写不了**那个目录，所以直接解进扩展目录，解坏了删掉重来。

## 5. 边界（这份设计不承诺的）

- **不做扩展市场**：没有下载、没有评分、没有签名；
- **不做进程内沙箱**：宿主进程的隔离是运行时的 OS 边界那件事（V1.0.0 的 P0-017 系列），不在扩展这一层另造一套；
- **不兼容 VS Code 的扩展**（JS API 面太大）：清单形状对齐 VS Code，是为了让人**看得懂**，不是为了直接装 VS Code 的扩展。
