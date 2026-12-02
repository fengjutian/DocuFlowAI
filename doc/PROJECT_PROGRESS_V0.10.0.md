# CodeWeaver 项目进度与开发计划 V0.10.0

文档号：`V0.10.0`  
产品版本：`0.10.0`  
状态：进行中（DF-1001 至 DF-1008 已实现并有可追溯证据；窗口级验收待跑）  
更新日期：2026-12-02

---

## 1. 本期结论

V0.9.0 把**工作区**这一层补齐了：一个 `.code-workspace` 文件可以点名好几个文件夹，编辑器把它们收在一个工程里（DF-0901），搜索、符号索引、会话恢复、根的增删都跟着多根走。

**但扩展还只是「一张清单」。** 侧边栏的「扩展」分区能列出装了哪些扩展、能把某一个关掉（DF-0920）——**扩展的程序从来没有被启动过**。清单里的 `main` 是死的，`activationEvents` 是死的，`contributes.commands` 是死的：**一条扩展的命令都不在命令面板里，按 `Ctrl+Shift+P` 也找不到它**。

这不是「少接一根线」，是**扩展生态最外面那一层没长出来**。这一期做 **DF-1001 扩展宿主接到编辑器上**：

1. **扩展的程序真的被启动**：装在 `%APPDATA%\CodeWeaver\extensions` 或 `<工程根>\.codeweaver\extensions` 里、开着且有 `main` 的扩展，编辑器起一个**宿主进程**（Node），把扩展的清单交过去。
2. **扩展的命令出现在命令面板里**：`contributes.commands` 里的每一条命令都进命令表（`Ctrl+Shift+P` 能搜到、选中就跑）。命令的分组是**扩展的名字**——不是「编辑」，是「Rust Tools」。
3. **跑一条扩展的命令 = 宿主真的执行它**：编辑器先请宿主**加载**那个扩展（`activate`），再发 `executeCommand`；扩展跑完把结果说回来。
4. **扩展的话进状态栏**：宿主发来的 `showMessage` 进状态栏，`log` 进开发者面板的日志。
5. **宿主起不来、扩展跑不起来、命令没人接，都要明说**：不静默。

本期**不做**的（结转在 §7）：扩展市场的任何事情（装远端、市场的任何事情都没有），以及 `activationEvents` 的完整语义与只换一个扩展的热重载。

这一期还有第二件：**DF-1002 扩展 API 第一版**——扩展能用的东西只有「执行一条命令」与「说两句话」，这一版让它**能碰到编辑器**：**宿主能反过来问编辑器**（工作区有几个根、读一个文件、编辑器里开着的是哪个文件），扩展拿到的答案就是真的。**对话的方向要翻过来**，这是这一版最容易做错的地方（顺序地等答案会死锁）。

这一期还有第三件：**DF-1003 扩展能改编辑器**（替换选区、移动光标、写一个没开着的文件），以及**第四件 DF-1004 扩展的安装、卸载与重载**——到这一期为止，扩展仍然是**要人自己把文件夹拷进去**的：装不上、卸不掉，编辑器也**分不清**哪些是它装的、哪些是工程里的源码。DF-1004 补上这一段：**装**（写一个文件夹的路径，它被复制到扩展目录，命令立刻进面板）、**卸**（挑一个扩展，**再说一遍要删的是哪个文件夹**，回车才删）、**重载**（重扫 + **宿主重启**，新装的扩展宿主才知道）。

这一期还有第五件：**DF-1005 扩展能改别的文件里的文本**——DF-1003 改的是**当前打开的文件**（改的是编辑器手里的东西），改**别的文件**是另一回事：那个文件可能开着（改它的缓冲区），也可能没开（改磁盘）。**这两种改法不能混**，混了屏幕上和磁盘上就是两份文字。这一版把两条路都分了：**开着就改那个标签的缓冲区**（一次事务、可撤销、标脏、告诉那个文件的语言服务器），**没开着就写磁盘**（走工作区自己的写路，不覆盖别人改过的文件，**而且撤销不回来——状态栏要说清**）。

这一期还有第六件：**DF-1006 扩展能有自己的侧边栏视图**——扩展的命令进了命令面板（DF-1001），但**扩展没有自己的地方**：它想在侧边栏里摆自己的东西，只能等编辑器哪天加一个分区。这一版让扩展**自己声明一个视图**（清单里的 `contributes.views`），**活动栏上就多一个图标**，点它侧边栏就切过去，**扩展把行推进来**（`context.setViewItems`），行就画在那里，**点一行跑它带的命令**。

这一期还有第七件：**DF-1007 扩展能往视图的标题栏放按钮**——视图有了标题和行，**却没有按钮**：扩展想让人做点什么（刷新、打开网页），只能把命令塞进命令面板，跟这个视图没关系。这一版让扩展在清单里**贡献一个菜单项**（`contributes.menus`），它的视图的**标题栏右边就多一个按钮**，**按下去跑那条命令**。

这一期还有第八件：**DF-1008 扩展能装 zip 包**——扩展装得上（DF-1004），但装的单位是**一个文件夹**：发布出来的扩展是一个 `my-tool.zip`，编辑器现在装不了。这一版让「安装扩展…」的框**也认 zip 包**：写包的路径，回车，编辑器把包解开、验清单、装上，**命令立刻进面板**。**包里的路径不许跑出去**（zip slip），**id 必须是安全的文件夹名**——zip 是外面来的东西。

**这一版的形状跟前面几轮一样**：**纯计算放组件，窗口只做接线**。

- **清单与发现**已经在 `crates/extensions`（DF-0920 落的）：`extension.json` 的读与校验、文件夹的发现、启停的记忆。这一层一个字没动。
- **协议与会话**在 `crates/extension-host`：JSON-RPC 2.0（一行一条；`initialize` / `activate` / `executeCommand` / `shutdown` / `log` / `showMessage`）。这一期**加了 `activate` 这个方法**，`initialize` 多了 `activationEvents`；别的没动。
- **命令的归属**放新组件 `crates/platform/src/extension_host.rs`：**哪条命令属于哪个扩展、它有没有程序可跑、宿主是谁**——**不认识窗口**，可以被单元测试钉住。
- **窗口**（`crates/platform/src/lib.rs`）只做三件事：把扩展的命令**注册进命令表**、把「跑了某条扩展命令」变成「发给宿主」、把宿主的话**放进状态栏**。

**这一版动了一件以前没做过的事**：编辑器第一次**自己起一个 Node 进程**。这带来一条硬约束，写在这里——**仓库里的二进制是低完整性的，起不了中等完整性的 `node.exe`**（os error 5）。因此这一期的验收**分成两份，不互相替代**：

- **Mock 契约**（`cargo test` 能跑）：对着仓库里的**假宿主**（`crates/extension-host/src/fake.rs` + `fake-extension-host`）——它是 Rust 写的，低完整性起得来。钉住的是**编辑器这一侧的协议与接线**。
- **真运行时**（要复制到工作区之外跑）：对着**真 Node 宿主**（`codeweaver-hermes-lab` 里的扩展宿主）——钉住的是**真扩展真跑起来**。

两份证据分开记（见 §6）。

## 2. 模块状态

| 模块 | 已完成 | 仍缺失 | 判断 |
|---|---|---|---|
| 文本内核 | Rope/Anchor/事务、撤销重做、多选、多光标、查找替换、括号匹配（DF-0914）、折叠（DF-0915） | 折叠的命令（全部折起/打开） | 可用 |
| 视图与输入 | 布局、命中测试、拖拽选区、滚动、可见区定位、IME、分屏视图、多光标、分屏的树（DF-0916） | 拖动分隔线改大小、把标签拖到别的栏 | 可用 |
| 工作区 | 文件读写、指纹、外部变更检测、文件树、全局搜索与替换、符号索引（DF-0908） | 索引跟着文件变 | 可用 |
| 工程模型 | 单根工程、工作区文件与多根（DF-0901）、全局搜索覆盖所有根（DF-0902）、工作区设置生效（DF-0905）、会话恢复（DF-0906）、根可以增删（DF-0907）、符号索引（DF-0908） | 索引跟着文件变、C/C++ 的符号 | 进行中 |
| 标签与会话 | 标签模型、多标签、脏状态、关闭确认、会话恢复含光标与滚动 | 最近项目、撤销历史 | 可用 |
| 语言能力 | 语法高亮（后台）、LSP 补全与诊断、格式化、重命名、代码操作、打完就格式化（DF-0917）、重命名预备（DF-0918） | 打完就格式化要服务器自己声明触发字符 | 可用 |
| 调试 | DAP 客户端、断点、单步、变量、条件断点、表达式求值、调用栈、跳源码、真适配器 debugpy 已验（DF-0903）、调试控制台（DF-0911）、launch.json（DF-0912）、配置点选列表（DF-0913）、命中次数（DF-0919）、控制台补全（DF-0921） | 多线程、可点对象与展开、别的真适配器 | 可用 |
| Agent | ACP 客户端、面板、审批、流式输出、上下文选择、Diff 按块批准、轨迹 | 语义冲突判断 | 可用 |
| 开发工具 | 任务运行器、交互式终端、Git 面板、全局搜索与替换、分支与远端（DF-0904） | 真伪终端（PTY）、终端多标签、图形化的冲突解决 | 基础可用 |
| 外壳与命令 | 命令注册表、命令面板、活动栏与侧边栏分区、行号槽、底部状态栏、键位可改、开发模式、Codicons（DF-0909）、扩展视图（DF-0920）、**扩展的命令进命令表（DF-1001）** | 窗口级验收 | 可用 |
| 编辑体验 | 缩略图滑块、面包屑、文件图标、缩放、分屏视图、多光标补齐 | 窗口级验收 | 可用 |
| **扩展生态（本期）** | 清单与发现（DF-0920）、**宿主接到窗口上（DF-1001）**、**扩展能反问编辑器：读工作区的根、读文件、看当前打开的文件（DF-1002）**、**扩展能让编辑器做事：替换选区、移动光标、写文件（DF-1003）**、**扩展装得上、卸得掉、读得回来（DF-1004）**、**扩展能改别的文件里的文本（DF-1005）**、**扩展能有自己的侧边栏视图（DF-1006）**、**扩展能往视图的标题栏放按钮（DF-1007）**、**扩展能装 zip 包（DF-1008）** | 装远端、扩展视图的过滤 | 进行中 |

## 3. V0.10.0 开发项

### DF-1001 扩展宿主接到编辑器上（已实现，见 §6）

扩展现在是一张清单：装在哪儿、叫什么、哪个开着，都读得出来；**它的程序从来没有被启动过**。清单里的 `main` 是死的，`contributes.commands` 是死的——**一条扩展的命令都不在命令面板里**。

这一期让扩展**真的跑起来**：编辑器起宿主进程、握上手、扩展把命令交上来、命令进命令面板、按下去扩展真的执行。

验收标准：

- **扩展的命令进命令面板**：`contributes.commands` 里的每一条命令都出现在 `Ctrl+Shift+P` 里，**分组是扩展的名字**（不是「编辑」），而且**面板上写着这个分组**（扩展的命令前面就是扩展的名字）——写扩展的名字也能把它的命令筛出来。
- **扩展没有 `main` 的命令也在**：清单里声明了命令但没有 `main` 的扩展，命令照样列出来；按下去时**明说**「这个扩展没有程序，命令跑不了」——不给一个按了没反应的命令。
- **宿主真的被启动**：编辑器起一个宿主进程（`--extension-host <program>` 或 `CODEWEAVER_EXTENSION_HOST` 环境变量指的那个程序），握手用 `initialize`，把**开着且有 `main`** 的扩展交过去（id、文件夹、`main`、`activationEvents`）。
- **跑一条命令 = 宿主真的执行它**：编辑器发 `activate`（加载那个扩展）与 `executeCommand`（命令 id + 参数），宿主答。结果与错误都回编辑器；**出错要说出是什么错**。
- **扩展的话看得见**：宿主发来的 `showMessage` 进状态栏，`log` 进开发者面板的日志。
- **宿主起不来要明说**：宿主程序不存在、起不来、握手就死——状态栏说出是**哪一种**，不静默。
- **关掉的扩展不启动**：被关掉的扩展不交给宿主，它的命令也不在命令面板里（关掉就关干净）。
- **组件拆分**：命令的归属在 `crates/platform/src/extension_host.rs`（**不认识窗口**）；协议与会话在 `crates/extension-host`；清单在 `crates/extensions`；窗口只做接线。
- **单元测试覆盖**：扩展的命令进命令表、命令的分组是扩展名、没有 `main` 的命令按下去明说、关掉的扩展不进命令表、宿主起不来明说、宿主的话进状态栏。

实现落点：

- **`crates/extension-host/src/protocol.rs`**：
  - **加一个方法 `activate`**：宿主在握手之后**自己去加载每个扩展的程序**，编辑器不替它做——扩展的加载是宿主的事（它才知道该 `require` 哪个文件）。参数是扩展的 id、文件夹与 `main`。
  - `initialize_params` 多带一个 `activationEvents`（扩展说它什么时候该醒），并且收的是 `ExtensionSpec` 而不是三个字符串。
- **`crates/extension-host/src/session.rs`（新）**：**会话**——起宿主、握手、发命令、收通知、**扩展没加载起来时把排队的命令一起说清楚**。它只说「宿主说了什么」，不知道窗口长什么样。
- **`crates/extension-host/src/fake.rs`（新）**：假宿主从「一个 binary」变成「一个库 + 一个薄 binary」——编辑器那边的检查要能在**别的 crate** 里把它当程序起起来。它学会了 `activate`，也会说 `showMessage`；三个开关 `--die` / `--bad-line` / `--fail-activate` 让「宿主不老实」的三种情形都能被看见。
- **`crates/platform/src/extension_host.rs`（新组件，不认识窗口）**：
  - `ExtensionCommand`：**一条扩展的命令**（id、给人看的名字、分组=扩展名、属于哪个扩展、有没有程序）。
  - `commands_of(extensions)`：**从装了的扩展里算出命令表**——**关掉的扩展不算**、**没有 `main` 的扩展算但标出来**。
  - `specs_of(extensions)`：**交给宿主的扩展清单**——关掉的、没有程序的都不交。
  - `loaded_of(extensions, id)`：**一条命令属于哪个扩展**（含它的文件夹与程序）。
  - `HostProgram`：宿主程序从命令行或环境来。
- **`crates/platform/src/commands.rs`**：`CommandRegistry` 加了 `unregister`——**扩展被关掉时要把它的命令从命令表里拿掉**，命令表是面板读的那一张。
- **`crates/platform/src/command_palette.rs`**：面板**把分组画出来**（命令前面写着它属于哪一组，扩展的命令前面就是扩展的名字），**筛的时候也看分组**（写扩展的名字能筛出它的命令）。分组原来只是排序用的字段，画不出来——那样「分组是扩展名」这件事**用户看不见**。
- **`crates/platform/src/lib.rs`**：
  - `extensions: Vec<extensions::Installed>` 旁边多一个 `extension_host: Option<HostSession>`、`extension_commands: Vec<ExtensionCommand>`、`extension_host_program`、`extension_host_problem`。
  - 读扩展之后：**把扩展的命令注册进命令表**（`commands.register`）——命令面板读的就是这张表，所以命令自动就在面板里了。id 撞了**明说**并拒掉那一条。
  - `run_named_command`：**命令 id 属于某个扩展时**，走扩展的路（发 `executeCommand`），不是「命令 X 还不知道怎么跑」。
  - 每帧 `pump_extension_host()`：把宿主发来的 `showMessage` 放进状态栏、`log` 放进开发者面板。
- **命令行**：`--extension-host <program>` / `--extension-host-arg <arg>`（跟 `--dap` 一个路子），环境变量 `CODEWEAVER_EXTENSION_HOST` / `CODEWEAVER_EXTENSION_HOST_ARGS` 也认。
- **真 Node 宿主**：`codeweaver-hermes-lab/src/extension-host/`——`host.ts` 是会话（能被单测钉住），`extension-host.ts` 是程序（读标准输入、写标准输出）。构建后是 `dist/extension-host/extension-host.js`。**它是本仓库里第一个「编辑器起 Node」的证据**。

扩展 API 的第一版（**最小的一份**，DF-1002 在它之上再扩展）：

```js
export function activate(context) {
  context.registerCommand("one.go", async () => {
    context.log("a line of log");            // → 开发者面板的日志
    context.showInformationMessage("跑完了");  // → 状态栏
    return "done";                            // → executeCommand 的结果
  });
}
```

`context` 上有五样东西：扩展的 id、扩展的文件夹、`registerCommand`、`log`、`showInformationMessage`。

已知边界（本版本内不做，写在 §7 结转里）：扩展 API 的完整面（**菜单**；文件读写、编辑器访问、侧边栏视图已在 DF-1002/1003/1006 补上）、扩展的安装与卸载（DF-1004 已补上）、`activationEvents` 的完整语义（这一版**只在命令被按下时**才加载扩展；`onLanguage`、`onView` 等没有实现）、扩展的调试与热重载。

### DF-1002 扩展 API 第一版（已实现，见 §6）

扩展能用的东西只有「执行一条命令」与「说两句话」（DF-1001 给的）。这一版给它**能碰到编辑器的那一部分**，而且只有这一部分：**扩展能问编辑器要东西**。

这一版要动的是**对话的方向**。DF-1001 是编辑器问宿主（`initialize` / `activate` / `executeCommand`），宿主只能答；现在**宿主要能反过来问编辑器**——扩展要读工程里的文件、要自己在哪个工程里，宿主就得替它去问。

- **协议**：宿主发来的**请求**（带 id 的 method）现在要能被读出来（第一版只接通知）；编辑器要能**回答**（`result` 或 `error`）。新方法三个：
  - `workspace/workspaceFolders` —— 工作区有几个根；
  - `workspace/readFile` —— 读一个文件的内容；
  - `editor/activeFile` —— 编辑器里现在开着的是哪个文件。
- **扩展 API**：`context` 上多三个方法（都是 async，因为要等编辑器答）：
  ```js
  const folders = await context.workspaceFolders();  // string[]
  const file = await context.readFile("C:/proj/a.txt"); // { path, text }
  const open = await context.activeFile();              // { path, text } | null
  ```
- **异步通道**：扩展在自己的命令里 `await` 编辑器的答案，宿主**不能卡住**——它把问题写给编辑器，继续读下一行，答案到了再把那个 `await` 唤醒。**这一条是这一版最容易做错的地方**：顺序地 `await handle(...)` 会死锁（宿主在等编辑器，编辑器在等宿主读它的答案）。

验收标准：

- **扩展能知道工作区的根**：`context.workspaceFolders()` 给出根的路径列表（工作区开着就是工作区的那些根，没有工作区就是当前文件所属的那个根）。
- **扩展能读一个文件**：`context.readFile(path)` 给出文件的内容；**文件读不到时要明说**（宿主收到的是拒绝，不是空字符串）。
- **扩展能看见编辑器里打开的文件**：`context.activeFile()` 给出当前文件的路径与文本；**没有打开文件时是 `null`**，不是空字符串。
- **反问不死锁**：扩展在命令里等编辑器的答案，编辑器答了它才继续；编辑器的答案**要能对上那个问题**（按 id 配对，不靠先后顺序）。
- **编辑器不认识的请求要拒**：方法不认识 → 回答「没有这个方法」，不是不回（不回就是让扩展永远等着）。
- **编辑器读不到文件要拒**：路径读不了 → 回答读不到，**不假装是空文件**。
- **分层**：协议与会话在 `crates/extension-host`；编辑器的回答在 `crates/platform`（窗口只做接线）；扩展 API 在 `codeweaver-hermes-lab` 的宿主里。
- **单元测试覆盖**：宿主发来的请求能被读出来、会话把请求交给窗口、窗口答得出三个问题、答不出的被拒、答案按 id 配对、宿主反问时不死锁。

实现落点：

- **`crates/extension-host/src/protocol.rs`**：
  - `parse_line` 现在**收宿主发来的请求**（带 id 的 method），并把它读成 `Message::Request`。
  - **枚举的顺序改了**：消息是不带标记读的（`#[serde(untagged)]`），**第一个配得上的变体赢**。`Request` 必须排在 `Response` 前面——**回答（`id` + `result`）也配得上 `Request`**（`result` 是可选的），排错了**问题会整个丢掉**。这是这一版最容易埋的雷。
  - 加了 `response(id, result)` 与 `refusal(id, code, message)`：编辑器回答宿主的两句话。
  - 加了三个方法的常量：`workspace/workspaceFolders`、`workspace/readFile`、`editor/activeFile`。
- **`crates/extension-host/src/client.rs`**：加 `answer(id, result)` 与 `refuse(id, code, message)`——**答案带着问题的编号回去**，所以宿主知道答的是哪一问。
- **`crates/extension-host/src/session.rs`**：`pump` 遇到宿主发来的请求时，给出 `HostEvent::Asked { id, method, params }`（**不再当成「破话」丢掉**）；会话多两个出口 `answer` / `refuse`。
- **`crates/extension-host/src/fake.rs`**：假宿主多了一个 `--ask-editor`——它会**先问编辑器**要工作区的根，**等答案到了才回答那条命令**。没有这个开关，编辑器这一侧的反向通道就没有进程级的对手。
- **`crates/platform/src/extension_host.rs`**：加 `Answers` 与 `answer_of(answers, method, params)`——**「编辑器能答什么」是纯计算**：根、文件的内容、当前打开的文件；答不了的**带理由拒掉**（**读不到的文件不是空文件**）。
- **`crates/platform/src/lib.rs`**：`pump_extension_host` 遇到 `Asked` 就调 `answer_the_host`：把窗口的状态（根、工作区、当前标签）摆成 `Answers`，算出答案，再写回宿主。
- **`codeweaver-hermes-lab/src/extension-host/host.ts`**：`context` 上多三个方法（`workspaceFolders()` / `readFile(path)` / `activeFile()`），底下是 `ask()`——**问题先放一边**，程序把它写给编辑器；答案按编号**唤醒那个 `await`**。
- **`codeweaver-hermes-lab/src/extension-host/extension-host.ts`**：**主循环不再 `await handle(...)`**——扩展跑着的时候可能在等编辑器，而编辑器在等宿主把问题读走，两个都等就死锁。所以：编辑器的问题**排队按顺序答**，宿主的反问**随时写出去**，答案到了再唤醒那个 `await`。

已知边界（本版本内不做，写在 §7 结转里）：扩展 API 的完整面（**菜单贡献已在 DF-1007 补上**；写文件、编辑器访问、侧边栏视图已在 DF-1003/1005/1006 补上）、扩展的安装与卸载（DF-1004 已补上）、`activationEvents` 的完整语义（这一版**只在命令被按下时**才加载扩展）、扩展的调试与热重载。

### DF-1003 扩展能改编辑器（写的那一面）（已实现，见 §6）

DF-1002 让扩展**能问**编辑器；这一版让它**能改**。改的是编辑器自己的东西——当前打开的文件里的文本、光标的位置、工程里的文件。

**这一版最要紧的一条是「一次语义变更 = 一次事务」**：扩展改了文本，**用户按一次 `Ctrl+Z` 就整体回退**，不是一段一段地退。所以扩展的改动走的是编辑器自己的那套事务（`replace_ranges`），不是绕过它去改 buffer。

协议（宿主问，编辑器做）三个方法：

- `editor/replaceSelection` —— 把当前打开的文件里的选区换成给定的文本（**没有选区就插在光标处**）；
- `editor/setSelection` —— 把光标放到某处（**行与列，1 起算**）；
- `workspace/writeFile` —— 把一个文件写到磁盘上。

扩展 API：

```js
await context.replaceSelection("新的文本");
await context.setSelection(3, 5);          // 第 3 行第 5 列
await context.writeFile("C:/proj/a.txt", "内容");
```

验收标准：

- **替换选区是一次事务**：扩展改完文本，**一次撤销就整体回退**（不是一段一段地退）。
- **改的是当前打开的文件**：改完标签是**脏的**（还没存盘），语言服务器也知道文本变了。
- **没有打开文件时明说**：没有文件开着时替换选区 → **拒**（说「没有打开的文件」），不是静默什么都不发生。
- **列按字符算**：一行中文里「第 3 列」是**第三个字**，不是第三个字节。
- **行列越界要拒**：行号超出文件的行数 → **拒**并说清楚是第几行、文件有几行。
- **写文件只写没有打开着的**：**打开着的文件被拒**（否则磁盘上的与窗口里的会不一致），说清楚该用哪一个；没打开的写得成。
- **写盘走编辑器自己的写路**：文件在磁盘上被别人改过就**拒写**，不覆盖别人的改动。
- **分层**：纯计算（行列↔偏移、哪些方法是「做」、改选区与设光标）在 `crates/platform/src/extension_host.rs`（**它认 `Editor`，不认识窗口**）；窗口只做接线与写盘。

实现落点：

- **`crates/extension-host/src/protocol.rs`**：加三个方法的常量。
- **`crates/platform/src/extension_host.rs`**：
  - `offset_of(buffer, line, column)`——**行列 → 偏移**，列按字符算；越界带理由。
  - `replace_selection(editor, text)` / `set_selection(editor, line, column)`——对 `Editor` 的改动，**一次事务**。
  - `is_a_change(method)`——哪些方法是「让编辑器做事」，哪些是「问编辑器」。
- **`crates/platform/src/lib.rs`**：`answer_the_host` 分两路——问的走 `answer_of`（读的那一面），做的走新的 `apply_the_change`（碰编辑器与工作区）；改完文本要**标脏**并**告诉语言服务器**（跟格式化走同一条路）。
- **`crates/platform/src/lib.rs` 的 `write_a_file_for_the_host`**：**开着**的文件**拒写**（屏幕上的与磁盘上的会不是同一份文字）；没开着的**走工作区自己的写路**（`workspace.open` + `workspace.save`），所以**别人在磁盘上改过的文件不会被覆盖**。
- **`codeweaver-hermes-lab/src/extension-host/host.ts`**：`context` 上多三个方法。

已知边界（本版本内不做，写在 §7 结转里）：扩展改**别的**文件里的文本（这一版只改当前打开的文件，DF-1005 已补上）、侧边栏视图（DF-1006 已补上）、菜单贡献（DF-1007 已补上）、扩展的安装与卸载（DF-1004 已补上）、热重载。

### DF-1004 扩展的安装、卸载与重载（已实现，见 §6）

扩展现在能读、能跑、能改，但**装不上，也卸不掉**。

要装一个扩展，人得自己去 `%APPDATA%\CodeWeaver\extensions` 里拷一个文件夹；要卸，得自己去删。编辑器**分不清**哪些扩展是自己装的、哪些是工程里的（`.codeweaver/extensions` 里那些是人的源码，删了会动了工程）。这一期补上这一段：

1. **装**：一条命令，写一个文件夹的路径 → 那个文件夹被复制到扩展目录 → 它的命令**立刻**进命令面板。
2. **卸**：一条命令，挑一个扩展 → **再说一遍要删的是哪个文件夹** → 回车才删 → 它的命令**立刻**从命令面板里消失。
3. **重载**：一条命令 → 扩展目录重扫 → 命令表更新 → **宿主重启**（宿主是握手时才知道有哪些扩展的，不重启它就不知道新装的这一份）。

这一期**不做**的（结转在 §7）：装 zip、装远端（**没有市场、没有网络**）、覆盖已装的扩展、扩展的调试。

验收标准：

- **装得上**：命令 `extension.install` 打开盒子问路径，回车之后扩展出现在侧边栏、它的命令出现在命令面板、状态栏说清装到哪儿了。
- **装的不是扩展要说**：那个文件夹里没有 `extension.json` → **明说**「这个文件夹里没有 extension.json」，不装。
- **清单读不出来要说**：清单里的错**原样带出来**（哪个字段不对），不装。
- **已经装过的不覆盖**：同一个 id 已经装了一份 → **明说**「已经装过了」，**不动**已经装的那一份——覆盖是破坏性的，要覆盖得由人自己去删。
- **卸得掉**：命令 `extension.uninstall` 挑一个扩展 → 先**再说一遍要删的是哪个文件夹** → 再回车才删 → 它的命令**从命令面板里消失**。
- **工程里的扩展不卸**：`.codeweaver/extensions` 里的扩展 → **拒**，并说清为什么（在工程里，删了会动了人的源码；**关掉它**就行）。
- **重载要重启宿主**：命令 `extension.reload` → 扩展目录被重扫 → 命令表跟着变 → **宿主被重启**（新装的扩展宿主才知道）。宿主起不来 → **明说**是起不来还是握手就死。
- **判重比真实身份**：装的时候判「已经装过」、卸的时候判「是不是用户目录里的」，都用**文件系统给的真实身份**（`canonicalize`），不用字符串比路径——同一个文件夹换一种写法（`./x` 与全路径）不能装出第二份。
- **分层**：文件系统的活儿（复制、删除）在 `crates/extensions`；「谁能被卸」「装到哪儿」这些判断在 `crates/platform/src/extension_host.rs`（**不认识窗口**）；窗口只做接线与盒子。
- **单元测试覆盖**：装得上、装的不是扩展要说、清单的错带出来、已经装过不覆盖、卸得掉、卸工程里的要拒、判重用的是真实身份、重载会重启宿主。

实现落点：

- **`crates/extensions/src/install.rs`（新）**：
  - `install(source, folder, known)`——**装**：读源文件夹里的清单（读不出来就把错带出来）、**判重**（同一个 id 装过了就说，连它**在哪儿**一起说）、把文件夹**递归复制**到扩展目录（目录名用扩展的 id）。
  - `uninstall(installed, user_folder)`——**卸**：先判这个扩展**是不是在用户的扩展目录里**（不是就拒），再把文件夹删掉。
  - `is_in(folder, parent)`——**判真实身份**：`canonicalize` 之后比，字符串比会漏。**文件夹不在了就说不在**（它是「 nowhere」，不是「在哪儿」）。
- **`crates/platform/src/extension_host.rs`**：`install_into`、`remove_from`、`removable_of`——把「装到哪儿」「谁能被卸」写成**纯计算**：装进用户的扩展目录；工程里的不卸，列表里**标出来**。
- **`crates/platform/src/extension_box.rs`（新）**：装的那个盒子（问路径，用 `RenameBox` 就够）与卸的那个列表（像 `RootBox` 那样挑一个，**再要一次回车**才删）。
- **`crates/platform/src/lib.rs`**：三条命令（`extension.install` / `extension.uninstall` / `extension.reload`）；装完/卸完/重载完都**重扫并重挂命令**；重载**重启宿主**（关掉现在的会话，另起一个）。
- **假宿主多说一句**：`crates/extension-host/src/fake.rs` 的握手回答里**带上它被告知的扩展清单**——没有这一句，「宿主被重启了、而且知道新装的扩展」这件事**验不了**。

### DF-1005 扩展能改别的文件里的文本（已实现，见 §6）

DF-1003 让扩展能改**当前打开的文件**；这一版让它能改**别的文件**。

差的那一点看着小，其实是一件别的事：**改当前文件是改编辑器手里的东西**（缓冲区、光标、撤销栈），而**改别的文件是改磁盘上的东西**——那个文件可能开着（改它的缓冲区），也可能没开（改磁盘）。这两种改法不能混：混了就会把屏幕上的文字和磁盘上的文字写成两份。

这一版的规则：

1. **文件开着**（在**任何一个**标签里，不必是当前那个）→ 改动进**那个标签的缓冲区**：**一次事务**（一次 `Ctrl+Z` 整体回退）、那个标签变脏、**那个文件**的语言服务器被告知新文本。
2. **文件没开着** → 改动写进**磁盘**，走**工作区自己的写路**——**别人在磁盘上改过的文件不会被覆盖**。
3. **没开着的文件的改动撤销不回来**（跟 LSP 给关着的文件改名是同一个取舍），而且**状态栏要说清**。
4. **行列从 1 起算、列按字符算**——跟编辑器自己的口径一样（跟 DF-1003 定的口径一样），一个扩展看到的行号与用户看到的行号是同一套。**起点与终点都是「位置」**：第 N 列是**第 N 个字之前**的那个位置（跟状态栏上光标的列是一个口径），**两个位置之间的字被换掉**——要换掉五个字，终点写第 6 列。
5. **越界要拒**（行超出文件的行数、列超出那一行的字数），并说清是第几行、文件有几行。

扩展 API：

```js
await context.editFile("C:/work/a.txt", [
  { startLine: 1, startColumn: 1, endLine: 1, endColumn: 6, text: "新的" }
]);
```

协议（宿主问，编辑器做）：新方法 `workspace/editFile`，参数是 `{ "path": "...", "edits": [ { "startLine": 1, "startColumn": 1, "endLine": 1, "endColumn": 5, "text": "..." } ] }`。

验收标准：

- **改开着别的文件**：那个文件的文本真的变了、那个标签**变脏**、**一次撤销整体回退**（不是一段一段地退）。
- **改没开着的文件**：磁盘上的文件真的变了。
- **没开着的撤销不回来，而且说清**：状态栏说「撤销不回来」。
- **行列越界要拒**：行超出文件的行数 → **拒**并说清是第几行、文件有几行；列超出那一行的字数 → **拒**并说清那行有几个字。
- **读不到的文件要拒**：路径读不了 → **拒**，不假装是空文件。
- **列按字符算**：一行中文里「第 3 列」是**第三个字**。
- **行列从 1 起算**：第 0 行 → **拒**。
- **一处改动是一次事务，多处改动也是一次事务**：一次调用里的多处改动要么都成、要么都不成。
- **分层**：协议在 `crates/extension-host`；「行列 ↔ 偏移」的换算与「参数怎么读」在 `crates/platform/src/extension_host.rs`（**不认识窗口**）；窗口只做接线与写盘。
- **单元测试覆盖**：参数读得对、行列↔偏移（1 起算、列按字符）、越界带理由、开着别的文件改的是那个缓冲区、没开着的写进磁盘、一次事务。

实现落点：

- **`crates/extension-host/src/protocol.rs`**：加方法常量 `workspace/editFile`。
- **`crates/platform/src/extension_host.rs`**：
  - `TextEdit`——**一处改动**（起点行、起点列、终点行、终点列、新的文字）。
  - `edits_from(params)`——**把参数读成改动**：参数不是改动 → **拒**，并说清缺了什么。
  - `edits_of(buffer, edits)`——**行列 → 偏移**：行列**从 1 起算**、列**按字符算**，越界**带理由**（跟 `offset_of` 一个口径）。
  - `is_a_change` 加 `workspace/editFile`——它是「让编辑器做事」，不是「问编辑器」。
- **`crates/platform/src/lib.rs`**：
  - `apply_the_change` 加 `workspace/editFile` 一路 → `edit_a_file_for_the_host`。
  - `edit_a_file_for_the_host`——**开着就改那个标签的缓冲区**（一次事务、标脏、告诉那个文件的语言服务器），**没开着就写盘**（走工作区自己的写路）。
- **`codeweaver-hermes-lab/src/extension-host/host.ts`**：`context` 上多 `editFile(path, edits)`。

已知边界（本版本内不做，写在 §7 结转里）：改**没开着的**文件的改动**撤销不回来**、扩展改文件时的**权限与审批**（现在没有这一层）、扩展**读别的文件的结构**（现在是整个文本）、侧边栏视图（DF-1006 已补上）、菜单贡献（DF-1007 已补上）。

### DF-1006 扩展能有自己的侧边栏视图（已实现，见 §6）

DF-1001 让扩展的**命令**进了命令面板；这一版让扩展能占一块**自己的地方**——侧边栏里一个**它自己的视图**，里面是**它自己给的行**。

清单的形状**对齐 VS Code**（`contributes.views` 是一张「容器 → 视图」的表），但**规则是编辑器自己的**：

```json
"contributes": {
  "views": {
    "sidebar": [
      { "id": "my-ext.panel", "name": "我的面板" }
    ]
  }
}
```

这一版的规则：

1. **容器只认 `"sidebar"`**：CodeWeaver 的侧边栏就这一个容器。**容器名不认识 → 清单错**，逐条说清（跟别的清单错一样）。
2. **视图要有 `id` 与 `name`**；**同一个 id 写了两遍 → 清单错**。
3. **视图 = 活动栏上的一个图标**（在内置的五个之后），侧边栏的标题是视图的 `name`。
4. **关掉的扩展没有视图**；**没有 `main` 的扩展也没有视图**——没有程序就推不了内容，点了永远是空的，**要明说**，不是一个空图标。
5. **两个扩展贡献同一个视图 id → 先来的赢**，后来的**被拒并明说**（谁占了、是谁的）。
6. **点那个图标 → 侧边栏切过去，并且请宿主加载那个扩展**（扩展不加载就没有内容可推）。
7. **扩展自己把行推进来**：

   ```js
   await context.setViewItems("my-ext.panel", [
     { title: "第一条", detail: "说明", command: "my-ext.doIt" }
   ]);
   ```

   协议方法 `view/setItems`，参数 `{ "view": "...", "items": [ { "title": "...", "detail": "...", "command": "..." } ] }`。
8. **整份替换**：一次 `setViewItems` 是这个视图的**全部**内容，不是追加。
9. **视图 id 不认识 → 拒并明说**（扩展不能往不存在的视图里放东西）；**行没有 `title` → 拒并明说**（第几行）。
10. **点一行 → 跑那一行的 `command`**；**没有 `command` 的行点了要明说**（不是按了没反应）。
11. **空视图要说清**：侧边栏写「这个视图还没有内容」，并说清是哪个扩展的。

验收标准：

- **活动栏上多一个图标**：装了带视图的扩展，活动栏上真的有它的图标，标题是视图的名字。
- **点它真的有内容**：点图标 → 侧边栏切过去 → **请宿主加载那个扩展** → 扩展推来的行**真的画出来**（标题与说明都在）。
- **点一行真的跑命令**：那一行的 `command` 被执行了。
- **视图 id 不认识要拒**：扩展拿到的是理由，不是「成功」。
- **行没有 title 要拒**：说清是第几行。
- **关掉的扩展没有视图**；**没有 `main` 的扩展没有视图，而且明说**。
- **两个扩展抢同一个视图 id**：先来的赢，后来的**被拒并明说**。
- **清单的错带出来**：容器名不认识、视图 id 写了两遍 → **清单错**，明说。
- **空视图说清**。
- **分层**：协议在 `crates/extension-host`；清单在 `crates/extensions`；「视图与行的读法」与「活动栏怎么摆」在 `crates/platform` 的组件里（**不认识窗口**）；窗口只做接线、存内容与画行。
- **单元测试覆盖**：清单（对与错）、纯计算、活动栏（图标、命中、键盘）、窗口（图标出现、点它加载扩展、行画出来、点行跑命令）、运行时（`setViewItems` 发的是 `view/setItems`）。

实现落点：

- **`crates/extensions/src/manifest.rs`**：`ViewContribution`（id 与 name）、`Manifest.views`、清单的读与错。
- **`crates/extension-host/src/protocol.rs`**：方法常量 `view/setItems`。
- **`crates/platform/src/extension_host.rs`**：
  - `ExtensionView`——**一个视图**（id、名字、属于哪个扩展）。
  - `views_of(extensions)`——**哪些扩展贡献了视图**：关掉的与没有 `main` 的不给，**抢同一个 id 的先来的赢**，后来的**被拒并明说**。
  - `view_items_from(params)`——**把参数读成行**：不是行就**拒**，并说清缺了什么。
  - `is_a_change` 加 `view/setItems`——它是「让编辑器做事」。
- **`crates/platform/src/activity_bar.rs`**：`Section`——**侧边栏的那一块**（内置的分区，或扩展加的视图）；活动栏按「内置的 + 扩展的」摆；命中与键盘都按这个列表走。
- **`crates/platform/src/lib.rs`**：接线——扩展的视图进活动栏、侧边栏画出那些行、点视图请宿主加载扩展、点行跑命令、`view/setItems` 落到存内容的地方。
- **`codeweaver-hermes-lab/src/extension-host/host.ts`**：`context` 上多 `setViewItems(view, items)`。

已知边界（本版本内不做，写在 §7 结转里）：视图的**内容不是扩展自己画的**（是编辑器画的行，扩展不能画图、不能定样式）、**视图不能刷新自己**（没有 `refresh` 这个 API）、**一个扩展不能往别的扩展的视图里放东西**（视图 id 判重，但没做「谁 owns 谁」的检查）、**菜单贡献（DF-1007 已补上）**。

### DF-1007 扩展能往视图的标题栏放按钮（本期实现，见 §6）

DF-1006 让扩展有了一块自己的地方（侧边栏里的一个视图），但那块地方**只有标题和行，没有按钮**——扩展想让人做点什么（刷新、打开网页、装依赖），只能把命令塞进命令面板，那跟这个视图没关系。

这一版让扩展能**往视图的标题栏放按钮**。清单的形状**对齐 VS Code**（`contributes.menus` 是一张「菜单 → 条目」的表）：

```json
"contributes": {
  "menus": {
    "view/title": [
      { "command": "my-ext.refresh", "when": "view == my-ext.panel" }
    ]
  }
}
```

这一版的规则：

1. **菜单只认 `"view/title"`**：CodeWeaver 现在只有这一个菜单（视图的标题栏）。**菜单名不认识 → 清单错**，明说。
2. **条目要有 `command`**（跑哪条命令）与 **`when`**（挂在哪个视图上）。**没有 `when` → 清单错**——「菜单项得说清是哪个视图的」，挂在哪儿说不清的条目不该被采用。
3. **`when` 只看得懂 `view == <视图 id>`** 这一种；**看不懂的条件 → 清单错**，把原话抄出来（VS Code 的条件语言很大，CodeWeaver 这一版只认一种，别装懂）。
4. **按钮上的字是命令的标题**（清单里 `contributes.commands` 写的那句）——**一处说清，扩展不用写两遍**。
5. **命令不是这个扩展贡献的 → 拒并明说**；**视图不是这个扩展贡献的 → 拒并明说**。扩展不能往别人家的视图上挂按钮。
6. **关掉的扩展没有按钮**。
7. **点按钮 → 跑那条命令**（走命令表，扩展的命令由宿主跑，跟命令面板里跑是同一条路）。
8. **按钮从右往左排**（跟 VS Code 一个感觉）；**放不下的按钮不放**（侧边栏就那么宽——**一个挤不下的按钮要么不画、要么画一半**，两个都不行）。
9. **按钮是文字，不是图标**：CodeWeaver 的图标是一套写死的字形，**扩展不能带自己的图标**，所以按钮上写命令的标题。

验收标准：

- **视图的标题栏上真的有按钮**：装了带菜单贡献的扩展，它的视图的标题栏**右边有按钮**，按钮上写的是命令的标题。
- **点按钮真的跑那条命令**。
- **不是这个扩展的命令 → 拒并明说**；**不是这个扩展的视图 → 拒并明说**。
- **关掉的扩展没有按钮**。
- **清单的错带出来**：菜单名不认识、条目没有 command、**没有 when**、**when 看不懂** → **清单错**，明说（看不懂的条件要把原话抄出来）。
- **按钮放不下就不放**：侧边栏窄的时候，多出来的按钮**不画**，**不画一半**。
- **分层**：清单在 `crates/extensions`；「哪些按钮归谁」的判断在 `crates/platform/src/extension_host.rs`（**不认识窗口**）；**按钮怎么摆、怎么画、怎么点中**在 `crates/platform/src/sidebar.rs`（**不认识窗口**）；窗口只做接线。
- **单元测试覆盖**：清单（对与错）、纯计算、侧边栏（摆在哪、画在哪、点得中）、窗口（按钮出现在标题栏、点它跑命令）。

实现落点：

- **`crates/extensions/src/manifest.rs`**：`MenuContribution`（命令与视图）、`Manifest.menus`、清单的读与错。
- **`crates/platform/src/extension_host.rs`**：
  - `MenuButton`——**一个按钮**（属于哪个视图、上面写什么、按下去跑哪条命令、属于哪个扩展）。
  - `menu_buttons_of(extensions)`——**哪些按钮归谁**：关掉的扩展没有按钮，**命令与视图不是自己的都拒并明说**。
- **`crates/platform/src/sidebar.rs`**：
  - `TitleButton`——**标题栏上的一个按钮**（字、命令、画在哪）。
  - `title_buttons(panel, buttons, measurer)`——**按钮从右往左摆**，**放不下的不放**。
  - `draw` 把按钮画在标题栏的右边。
- **`crates/platform/src/lib.rs`**：接线——当前视图的按钮进标题栏、点按钮跑命令、扩展的按钮清单跟着扩展的启停与重载一起更新。

**这一版不用改协议，也不用改运行时**：按钮跑的是**已经有的命令**，那条路 DF-1001 就通了。

已知边界（本版本内不做，写在 §7 结转里）：**只有视图的标题栏**能放按钮（标签条、命令面板、底部面板都还没有菜单）、**条件只认 `view == <id>` 一种**、**按钮是文字不是图标**、**按钮不能自己禁用自己**（没有 `enabled` 这个说法）、**没有右键菜单**（编辑器里一个右键菜单都没有，菜单贡献也就无从谈起）。

### DF-1008 扩展能装 zip 包（本期实现，见 §6）

DF-1004 让扩展**装得上**了，但装的单位是**一个文件夹**：要装一个扩展，得先把发布出来的包解开，再把那个文件夹的路径抄进编辑器的框里。**别人给你一个 `my-tool.zip`，编辑器现在装不了**——框里写它的路径，它会说「不是一个文件夹」。

这一版让「安装扩展…」的框**也认 zip 包**：写一个 zip 的路径，回车，编辑器把包解开、验清单、装上，**命令立刻进命令面板**。

包的形状认两种：

1. **根目录直接有 `extension.json`**；
2. **根目录下有个文件夹，那个文件夹里有 `extension.json`**（发布者最常见的打包方式；那个文件夹之外的东西不装）。

这一版的规则：

1. **清单先读再写**：清单读不出来（哪个字段不对）→ **不装**，明说（跟装文件夹一样）。
2. **id 是身份**：同一个 id 已经装过 → **不装**，说它在哪儿。
3. **id 得是个安全的文件夹名**：id 会被拼进路径，而 **zip 是外面来的、不可信的输入**——id 里有 `/`、`\`、`..`、盘符、冒号或 Windows 的保留名（`CON`、`NUL` 那些）→ **拒**，明说。**装文件夹那条老路也走同一道闸**（老路没有这一步，是个洞）。
4. **包里的路径不许跑出去**：zip 的条目名里带 `..` 或是绝对路径 → **整个包拒掉**，明说是哪个条目。这就是 **zip slip**：包想往扩展目录外面写文件。
5. **解到一半坏掉 → 不留半个扩展**：刚解出来的文件夹删掉，扩展目录里不留残骸。
6. **包不是 zip（读不出来）→ 不装**，明说。
7. **包里没有扩展（没有 `extension.json`）→ 不装**，明说。
8. **装好就进命令面板**：跟装文件夹一样，命令立刻能搜到、能跑，视图也立刻出现。

验收标准：

- **zip 里的扩展真的装上了**：命令立刻出现在命令面板里，扩展的视图也出现。
- **包里的文件都在**：程序（`main.js`）跟清单一起装上。
- **两种形状都认**：根目录有清单的、根目录下只有一个文件夹的。
- **不是 zip 的文件 → 不装**，明说。
- **包里没有扩展 → 不装**，明说。
- **清单坏的 → 不装**，明说哪个字段不对。
- **已经装过 → 不装**，明说在哪。
- **id 不安全 → 拒**，明说。
- **包里有 `../` 的条目 → 整个包拒掉**，明说哪个条目；**扩展目录里不留东西**。
- **解到一半坏掉 → 扩展目录里不留半个扩展**。
- **分层**：包、清单、路径的安全闸都在 `crates/extensions`（**不认识窗口**）；窗口只做接线。
- **单元测试覆盖**：两种形状、坏包、不是 zip、没有清单、清单坏、重复安装、id 不安全、路径跑出去、解到一半失败。

实现落点：

- **`crates/extensions/src/package.rs`**（新）：读 zip、找清单、解包、路径的安全闸。
- **`crates/extensions/src/install.rs`**：抽出共用的闸（**id 是安全的文件夹名**、**没装过**），装文件夹那条老路也走同一道闸。
- **`crates/platform/src/extension_host.rs`**：`install_into` 分流——**是文件夹就照旧装文件夹，是文件就当包解**。
- **`crates/platform/src/lib.rs`**：接线——框里写 zip 的路径；装好后命令进面板。

**这一版不用改协议，也不用改运行时**：zip 是编辑器自己解的，扩展宿主那边一点没变。

已知边界（本版本内不做，写在 §7 结转里）：**不装远端**（没有网络）、**没有扩展市场**、**只认 zip**（别的压缩格式不认）、**zip 里的符号链接不认**、**装包不做版本升级**（同一个 id 只能装一次，要换先卸）、**包不解压到临时目录**（直接解进扩展目录，解坏了删掉重来——低完整性的二进制写不了系统临时目录）。

## 4. 未开发功能拆分

### 仍留在 V0.10.0 后面的

- 扩展 API 的完整面：**已完成**（DF-1002/1003/1005 读与改编辑器，DF-1006 自己的侧边栏视图，DF-1007 视图标题栏的按钮）。**还差的是别的**：装远端、扩展视图的过滤、`activationEvents` 的完整语义、只换一个扩展的热重载。
- ~~扩展的安装与卸载~~ —— **已补上（DF-1004）**：装（写一个文件夹的路径，它被复制到扩展目录）、卸（挑一个扩展，**再说一遍要删哪个文件夹**，回车才删）、重载（重扫 + 宿主重启）。
- 扩展视图的过滤与搜索。
- `activationEvents` 的完整语义：这一版只在命令被按下时加载扩展；`onLanguage`、`onView` 等没有。
- 扩展的调试与**只换一个扩展**的热重载：现在有「重新加载扩展」，但它是**全部重启**——改了扩展的代码要重启整个宿主。
- 装远端与**扩展市场**：这一版只装本地的文件夹与 zip 包，没有网络。

### V1.0.0：可发布版本

- 安装、升级、回滚、崩溃报告与数据迁移。
- SBOM、许可证清单、签名和发布通道。
- Agent 运行时 OS 级隔离及最小网络放行。
- 性能、故障恢复和安全验收全部进入 CI 发布门禁。

## 5. 开发规则

1. 每个版本先更新对应版本文档，再实现文档内编号任务。
2. 产品版本必须与主进度文档号相同；跨子项目不得出现不同产品版本。
3. “完成”必须同时具备实现、自动化测试和可追溯验收结果。
4. Mock 契约通过与真实运行时通过分别记录，不互相替代。
5. 未完成项只能标记为计划、进行中或阻塞，不以界面占位视为完成。
6. **开发优先，测试收口**：实现过程中不跑全量回归，也不跑窗口级脚本（它们会抢焦点、打断人）；回归集中到一轮里跑完，验收数字回填进 §6.2。

以上规则的完整版（含常用命令、代码风格、Windows 环境约束与 Git 约定）见仓库根的 [AGENTS.md](../AGENTS.md)。

## 6. V0.10.0 验收命令与结果

### 6.1 命令

```powershell
# 编辑器
cargo build --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml -p codeweaver-editor
cargo test  --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace
cargo clippy --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --all-targets

# 运行时（ACP 端点 + 真 Node 扩展宿主）
cd codeweaver-hermes-lab; npm test

# 真 Node 宿主（要在工作区之外跑，见 §6.2）
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\extension-host-check.ps1
```

### 6.2 结果

**Mock 契约（假宿主，`cargo test`）——通过**

| 检查 | 在哪 | 结果 |
|---|---|---|
| 协议：`initialize` 带 `activationEvents`、`activate` 的参数、坏行、坏 JSON、**宿主发来的请求被读成问题而不是丢掉**、**回答不会被读成问题**、编辑器答得出与拒得掉 | `crates/extension-host/src/protocol.rs`（14 个单测） | 通过 |
| 协议（进程级）：握手、`activate`、`executeCommand`、未知方法、宿主日志、死掉的宿主、不是消息的行 | `crates/extension-host/tests/client.rs`（7 个） | 通过 |
| 会话（进程级，对着假宿主）：握手答了、**命令先加载扩展再执行**、已加载的扩展不再加载、`showMessage` 与 `log` 分流、宿主说胡话、**扩展加载不起来时排队的命令一起说清楚**、宿主死了、**宿主反问编辑器：问题交出来、答案按编号回去、命令等到了答案才完**、**宿主说出它被告知了哪些扩展** | `crates/extension-host/tests/session.rs`（10 个） | 通过 |
| 命令的归属：命令进命令表、**分组是扩展名**、没有 `main` 的命令标出来、关掉的扩展没有命令、给宿主的清单只有关着且有程序的 | `crates/platform/src/extension_host.rs`（11 个单测） | 通过 |
| 编辑器能答什么：根被说出来、文件被读出来、**读不到的文件被拒（不是空文件）**、当前打开的文件被说出来、**没有打开文件是 null**、不认识的方法被拒 | `crates/platform/src/extension_host.rs`（同上的 6 个） | 通过 |
| **编辑器能被改**：哪些方法是「做」、**行列↔偏移（列按字符算）**、行越界带理由、列越界带理由、**替换选区是一次事务（一次撤销整体回退）**、没有选区就插在光标处、**光标移到指定行列**、地方不在就不动 | `crates/platform/src/extension_host.rs`（再 11 个） | 通过 |
| **窗口里的写**：**开着的文件不写**（说清楚该用哪个）、没开着的**写得成**、**不存在的文件不写**、**改完文本是脏的**、**没有打开文件时明说**、**光标真的移了** | `crates/platform/src/lib.rs`（再 6 个） | 通过 |
| 窗口的接线：命令在命令面板里、关掉扩展命令就没了、没有 `main` 的命令按下去明说、没有宿主时明说、宿主起不来明说 | `crates/platform/src/lib.rs`（8 个） | 通过 |
| 面板：分组**画在命令前面**、**按分组筛**（写扩展的名字能筛出它的命令） | `crates/platform/src/command_palette.rs`（2 个） | 通过 |
| **装得上**：扩展被复制到扩展目录、**它的命令进命令表**、装好了说在哪儿 | `crates/platform/src/lib.rs`（`an_extension_is_installed_and_its_command_comes_with_it`） | 通过 |
| **装的不是扩展要说**：没有 `extension.json` → **明说**，盒子不关 | `crates/platform/src/lib.rs`（`a_folder_that_is_not_an_extension_is_not_installed_and_the_reason_is_said`） | 通过 |
| **清单的错带出来**：读不出来的清单 → 错是清单自己的错 | `crates/extensions/src/install.rs`（`a_manifest_that_cannot_be_read_says_which_field_is_wrong`） | 通过 |
| **已经装过的不覆盖**：同一个 id → **明说**，并且**说它在哪** | `crates/extensions/src/install.rs`（`an_extension_that_is_already_there_is_not_installed_again`、`an_extension_with_the_id_of_one_that_is_installed_is_not_installed_again`） | 通过 |
| **卸得掉**：命令进面板、命令出面板、文件夹没了 | `crates/platform/src/lib.rs`（`an_extension_is_taken_away_and_its_command_goes_with_it`） | 通过 |
| **卸之前要说一遍**：第一次回车只说要删哪个文件夹，**第二次才删** | `crates/platform/src/lib.rs`（同上）与 `crates/platform/src/extension_box.rs`（`what_was_said_is_remembered_until_another_one_is_picked`） | 通过 |
| **工程里的扩展不卸**：**拒**，并说该「关掉它」 | `crates/platform/src/lib.rs`（`the_extension_of_the_project_is_not_taken_away`）与 `crates/extensions/src/install.rs`（`an_extension_of_the_project_is_not_taken_away`） | 通过 |
| **判重比真实身份**：同一个文件夹换一种写法还是同一个 | `crates/extensions/src/install.rs`（`a_folder_written_in_another_way_is_the_same_folder`、`a_folder_is_in_its_parent_when_the_file_system_says_so`） | 通过 |
| **重载会重启宿主**：宿主起不来 → 重载后**再说一遍**起不来 | `crates/platform/src/lib.rs`（`the_host_is_started_again_when_the_extensions_are_reloaded`） | 通过 |
| **重载后的宿主知道新装的扩展**：假宿主在握手回答里**说出它被告知的扩展** | `crates/extension-host/tests/session.rs`（`the_host_says_which_extensions_it_was_told_about`）与 `crates/platform/src/lib.rs`（`the_host_that_is_running_knows_about_the_extension_that_was_just_installed`） | 通过 |
| **改别的文件：参数读得对**：缺什么说什么（「第 N 处改动没有 startColumn」）、**不是改动就拒** | `crates/platform/src/extension_host.rs`（`the_changes_are_read_out_of_what_the_host_asked`、`something_that_is_not_a_change_is_refused_with_the_reason`） | 通过 |
| **行列 ↔ 偏移**：行列**从 1 起算**、列**按字符算**、**终点是排他的**、**越界带理由**、**终点早于起点也拒** | `crates/platform/src/extension_host.rs`（`a_place_is_turned_into_a_range_of_the_text`、`the_column_of_a_place_counts_characters_and_not_bytes`、`a_place_that_is_outside_the_file_is_named`、`a_place_of_zero_is_refused`、`a_change_that_ends_before_it_starts_is_refused`） | 通过 |
| **改开着别的文件**：改的是**那个标签的缓冲区**、那个标签**变脏** | `crates/platform/src/lib.rs`（`the_text_of_another_file_that_is_open_is_changed_in_that_tab`） | 通过 |
| **一次撤销整体回退**：一次调用里的多处改动是**一次事务** | `crates/platform/src/lib.rs`（`the_change_of_another_file_is_one_undo`） | 通过 |
| **改没开着的文件**：磁盘上的文件真的变了、**而且说清「撤销不回来」** | `crates/platform/src/lib.rs`（`a_file_that_is_not_open_is_changed_on_the_disk`） | 通过 |
| **行列越界要拒并说清**：行超出、列超出、**行号从 1 起算（第 0 行拒）**、**列按字符算（一行中文里「第 3 列」是第三个字）** | `crates/platform/src/lib.rs`（`a_change_that_is_outside_the_file_is_refused_and_the_reason_is_said`、`a_line_starts_at_one`、`the_column_of_a_change_counts_characters`） | 通过 |
| **读不到的文件要拒**：路径读不了 → **拒**，不假装是空文件 | `crates/platform/src/lib.rs`（`a_file_that_cannot_be_read_is_not_changed`） | 通过 |
| **运行时那侧**：扩展能调 `context.editFile`，发的是 `workspace/editFile`，**参数形状对**；**编辑器拒了的时候扩展拿到的是理由** | `codeweaver-hermes-lab/src/tests/unit/extension-host.test.ts`（`an extension can make the editor change the text of another file`、`a change of another file that the editor refuses says why`） | 通过 |
| **清单读得对**：视图有 **id 与 name**，容器只有 **`sidebar`** 认识 | `crates/extensions/src/manifest.rs`（`a_view_is_read_out_of_the_manifest`） | 通过 |
| **清单的错带出来**：**容器名不认识**、**视图没有 id/name**、**视图 id 写了两遍** → **清单错**，明说 | `crates/extensions/src/manifest.rs`（`a_view_in_a_container_that_is_not_there_is_named`、`a_view_without_a_name_is_named`、`the_same_view_twice_is_named`） | 通过 |
| **视图是谁的**：**关掉的扩展没有视图**、**没有 `main` 的扩展没有视图而且明说**、**两个扩展抢同一个 id 先来的赢、后来的被拒并明说** | `crates/platform/src/extension_host.rs`（`the_view_of_an_extension_is_a_section_of_the_side_bar`、`an_extension_that_is_switched_off_has_no_view`、`an_extension_without_a_program_has_no_view_and_says_so`、`the_first_view_with_an_id_wins_and_the_other_one_is_told`） | 通过 |
| **行怎么读**：读得对（标题、说明、命令）、**行没有 title 拒**、**视图没有 id 拒**、**items 不是列表拒** | `crates/platform/src/extension_host.rs`（`the_rows_of_a_view_are_read_out_of_what_the_host_asked`、`a_row_without_a_title_is_refused_with_the_reason`、`a_view_without_an_id_is_refused_with_the_reason`、`rows_that_are_not_rows_are_refused_with_the_reason`） | 通过 |
| **活动栏**：**扩展的视图在活动栏上**（在内置五个之后）、**能被点到**、**两个 id 一样是一个分区**、**键盘能走进它**、**走了的视图退回第一个** | `crates/platform/src/activity_bar.rs`（`the_view_of_an_extension_is_on_the_bar_after_the_own_ones`、`the_view_of_an_extension_can_be_clicked`、`two_views_with_one_id_are_one_section`、`the_keyboard_walks_into_the_view_of_an_extension`、`a_section_that_is_gone_falls_back_to_the_first_one`） | 通过 |
| **窗口**：**视图进了活动栏**、**行真的画在侧边栏里**、**整份替换不是追加**、**不认识的视图 id 拒**、**空视图说清（并说是谁的视图）**、**没有命令的行按了说清**、**有命令的行真的跑那条命令**、**没有的命令说清**、**宿主重启后旧的行扔掉**、**扩展分区里说得有几个视图** | `crates/platform/src/lib.rs`（DF-1006 的 11 个） | 通过 |
| **点视图真的会去装那个扩展**：点了 → **请宿主加载那个扩展**（对着假宿主） | `crates/platform/src/lib.rs`（`clicking_the_view_of_an_extension_asks_the_host_to_load_it`） | 通过 |
| **运行时那侧**：扩展能调 `context.setViewItems`，发的是 **`view/setItems`**，**视图与行都对**；**编辑器拒了的时候扩展拿到的是理由** | `codeweaver-hermes-lab/src/tests/unit/extension-host.test.ts`（`an extension can put rows into a view of the side bar`、`a view the editor refuses says why`） | 通过 |
| **清单读得对**：菜单项有 **command** 与 **when**（`view == <视图 id>`） | `crates/extensions/src/manifest.rs`（`a_menu_entry_is_read_out_of_the_manifest`） | 通过 |
| **清单的错带出来**：**菜单名不认识**、**条目没有 command**、**没有 when**、**when 看不懂（把原话抄出来）** → **清单错**，明说 | `crates/extensions/src/manifest.rs`（`a_menu_that_is_not_there_is_named`、`a_menu_entry_without_a_command_is_named`、`a_menu_entry_without_a_condition_is_named`、`a_condition_that_is_not_understood_is_quoted_back`） | 通过 |
| **按钮归谁**：**按钮上写的是命令的标题**、**关掉的扩展没有按钮**、**命令不是自己的拒并明说**、**视图不是自己的拒并明说** | `crates/platform/src/extension_host.rs`（`the_button_of_a_menu_entry_runs_the_command_and_says_its_title`、`an_extension_that_is_switched_off_has_no_button`、`a_menu_entry_that_runs_a_command_of_another_one_is_refused`、`a_menu_entry_on_the_view_of_another_one_is_refused`） | 通过 |
| **按钮摆在哪**：**从右往左**、**放不下的不放（不画一半）**、**点得中** | `crates/platform/src/sidebar.rs`（`the_buttons_of_the_title_bar_come_from_the_right`、`a_button_that_does_not_fit_is_left_out`、`the_button_under_the_point_is_the_one_that_was_pressed`） | 通过 |
| **窗口**：**按钮出现在视图的标题栏**、**编辑器的分区没有按钮**、**按按钮真的跑那条命令**、**不是自己的命令被拒并明说**、**扩展关掉按钮跟着走** | `crates/platform/src/lib.rs`（DF-1007 的 5 个） | 通过 |
| **包里的扩展装得上**：zip 包（清单在根）装上了、**包里的文件都在**（程序跟清单一起） | `crates/extensions/src/package.rs`（`a_package_with_the_manifest_at_its_root_is_installed`） | 通过 |
| **两种形状都认**：清单在根目录的、**清单在一个文件夹里的**（文件夹那一层不装进去，文件夹里面的子目录照装） | `crates/extensions/src/package.rs`（`a_package_with_the_manifest_in_a_folder_is_installed`） | 通过 |
| **不是 zip 的文件 → 不装**，明说 | `crates/extensions/src/package.rs`（`a_file_that_is_not_a_package_is_not_installed`） | 通过 |
| **包里没有扩展 → 不装**，明说 | `crates/extensions/src/package.rs`（`a_package_without_a_manifest_is_not_installed`） | 通过 |
| **清单坏的 → 不装**，明说哪个字段不对 | `crates/extensions/src/package.rs`（`a_package_with_a_broken_manifest_says_which_field_is_wrong`） | 通过 |
| **包里有两个清单 → 不装**（说不清该装哪一个） | `crates/extensions/src/package.rs`（`a_package_with_two_manifests_is_not_installed`） | 通过 |
| **清单藏得太深 → 不装**，明说它藏在哪儿（清单要在包的根，或者根下的一个文件夹里） | `crates/extensions/src/package.rs`（`a_package_whose_manifest_is_too_deep_says_where_it_is`） | 通过 |
| **已经装过 → 不装**，明说 | `crates/extensions/src/package.rs`（`an_extension_that_is_already_installed_is_not_installed_again`） | 通过 |
| **包不许写到外面去（zip slip）**：条目名带 `..` → **整个包拒掉**，明说是哪个条目，**扩展目录里不留东西** | `crates/extensions/src/package.rs`（`a_package_whose_entries_run_outside_is_refused`） | 通过 |
| **id 得是安全的文件夹名**：带斜杠 → 拒；**Windows 留给自己用的名字**（`CON`、`NUL` 那些）→ 拒。**装文件夹那条老路也走这道闸**（清单的 `name` 是查过的，**`publisher` 没查过**——那才是洞） | `crates/extensions/src/package.rs`（`an_id_that_is_not_a_folder_name_is_refused`）与 `crates/extensions/src/install.rs`（`an_extension_whose_id_is_not_a_folder_name_is_not_installed`、`an_extension_with_a_name_of_windows_is_not_installed`） | 通过 |
| **解到一半坏掉 → 不留半个扩展** | `crates/extensions/src/package.rs`（`a_package_that_breaks_half_way_leaves_no_half_extension`） | 通过 |
| **窗口**：**zip 里的扩展装上了**、**命令进命令表**、**程序跟清单一起装上**、说清是从哪个包装的 | `crates/platform/src/lib.rs`（`an_extension_in_a_package_is_installed_and_its_command_comes_with_it`） | 通过 |

`cargo test --workspace`：**1332 个测试全部通过，0 失败**（`codeweaver-platform` 833 个 lib + 6 个进程级检查 = 839、`codeweaver-extension-host` 32 个、`codeweaver-extensions` 54 个，其余各 crate 见下）。**注意**：`codeweaver-platform` 的那两个进程级检查（真调试适配器、真扩展宿主）在没有环境变量时**自己跳过**（缺 Node 或缺适配器就**大声 BLOCKED**，不是静默通过）——**真运行时的证据在下面「真运行时」那一段**，不靠这一行。
`cargo clippy --workspace --all-targets`：退出码 0；只剩 3 条既有告警（`status_line`、`folding::is_empty/len`、`layout::of`），**没有一条是本期代码的**。

**真运行时（真 Node 宿主 + 真扩展）——通过**

`editor/tools/extension-host-check.ps1`（2026-12-01 跑过；**DF-1008 之后又跑了一次：2026-12-02，通过**——DF-1008 动的是**编辑器装扩展的那条路**，协议与运行时没变，但那条路是对着真 Node 宿主走的，所以又跑了一遍）：

- 运行时先构建（`npm run build`），宿主是 `codeweaver-hermes-lab/dist/extension-host/extension-host.js`；
- 测试二进制复制到 `%LOCALAPPDATA%\CodeWeaver\check` 再跑（**仓库里的二进制是低完整性的，起不了中等完整性的 `node.exe`**）；
- 检查的内容：**编辑器这一侧的会话**对着**真 Node 宿主**，宿主**真的加载了一个真的扩展**（一个 `main.mjs`），**真的执行了它的命令**，扩展说的话（`log` 与 `showMessage`）**真的回到编辑器**；
- **而且是对着 DF-1002 的反向通道**：扩展的命令**先问编辑器**要工作区的根、**再问编辑器**要一个文件的文本，编辑器（这里由检查扮演）**按编号回答**，扩展拿到的答案**就是它要的**（结果里有 `C:/work` 与 `the notes of the check`）。**跨进程也不死锁**——这是这一版最要紧的一条；
- 结果：`a_real_host_loads_a_real_extension_and_runs_its_command ... ok` 与 `an_installed_extension_is_really_loaded_and_its_command_really_runs ... ok`（2 passed, 0 failed）；报告在 `editor/.dev-logs/extension-host-check.json`，日志在 `editor/.dev-logs/extension-host-check.log`。
- **第二个检查是 DF-1004 的**：它走的是**编辑器装扩展的那条路**——把文件夹**复制**到扩展目录、**读清单**、把装好的扩展交给宿主——然后真 Node 宿主**真的加载了它、真的跑了它的命令**（结果里有 `EXT-RESULT`）。装出来的那一份是**真能跑的**，不是只有清单好看。
- **这一版（DF-1005）的证据也在这个脚本里**：真扩展调 `context.editFile(...)`，检查脚本（扮演编辑器）**被问到的是另一个文件**，**行列与新文字都对得上**（`startLine 1 / startColumn 1 / endLine 1 / endColumn 6 / text "EXT-EDITED"`）——**协议这一侧的真实现与编辑器这一侧对得上**，不是自己跟自己对。
- **DF-1006 的证据也在这个脚本里**：真扩展调 `context.setViewItems("one.panel", [...])`，检查脚本**被问到的是那个视图**，**行也对得上**（`title "EXT-ROW"`、`detail "EXT-DETAIL"`）——**真扩展真的能往视图里放东西**，不是只有 mock 会。
- 这个脚本**不碰桌面**：不起窗口、不抢焦点、不动指针，所以本地就能跑。

**运行时（ACP 端点 + 扩展宿主，`npm test`）——通过**

`codeweaver-hermes-lab`：710 个测试，709 通过，0 失败，1 跳过（跳过的是 `Hermes HTTP API creates a run and returns an identifier`，需要 Hermes 运行时，与本期无关）。其中扩展宿主的 21 个单测在 `src/tests/unit/extension-host.test.ts`：握手、加载扩展、命令真跑、扩展说的话回得来、没人接的命令说清楚、加载不了说清楚、没有 `activate` 说清楚、命令失败说清楚、方法不存在说清楚、**扩展问编辑器要根（答案按编号回去）**、**扩展问编辑器要文件的内容**、**编辑器拒了的时候扩展拿到的是理由**、**没有打开文件时是 null**、**扩展让编辑器替换选区**、**扩展让编辑器移动光标**、**扩展让编辑器写文件**、**编辑器拒掉的改动理由回到扩展**、**扩展让编辑器改另一个文件里的文本（DF-1005）**、**改另一个文件被拒时理由回到扩展（DF-1005）**、**扩展往视图里放行（DF-1006）**、**视图被拒时理由回到扩展（DF-1006）**。

**没有跑的（不算通过）**

- **窗口级验收一次都没跑**：命令面板里看得见扩展的命令、分组是扩展名、按下去扩展真跑、**装上去的扩展在面板里看得见**、**活动栏上看得见扩展的视图、点它侧边栏里真的有行**、**视图的标题栏上看得见扩展的按钮**——这些要开窗口，而窗口级脚本会抢焦点、动指针。本期只写了真宿主的**非窗口**证据（§6.2 的真运行时那一段）。窗口级的脚本还没写，要写的话是 `editor/tools/extension-host-window-check.ps1`（走 `Ctrl+Shift+P` 搜扩展的命令、选中、看状态栏；`Ctrl+Alt+E` 装、`Ctrl+Alt+X` 卸、`Ctrl+Alt+R` 重载；**点活动栏上扩展的图标，看侧边栏里有没有那几行；看视图的标题栏上有没有那个按钮**），**留到统一回归那一轮**。
- 本期**没有**做：扩展视图的过滤、**只换一个扩展**的热重载、装远端、`activationEvents` 的完整语义。

## 7. 本期结转

1. **扩展 API 的完整面**（DF-1002/1003/1005/1006/1007 之后）：现在扩展能**读**（工作区的根、一个文件的内容、编辑器里打开的文件）、能**改**（替换当前文件的选区、移动光标、写一个没开着的文件、**改别的文件里的文本**——开着就改那个标签的缓冲区、没开着就写盘）、能**执行一条命令**、能**说两句话**、能**占一块自己的地方**（侧边栏里一个自己的视图）、能**在自己的视图的标题栏放按钮**。**API 这一面算是齐了**；还差的是别的：装远端、`activationEvents` 的完整语义、只换一个扩展的热重载。
2. ~~**扩展的安装与卸载**~~ —— **已补上（DF-1004）**：装（写路径 → 复制到扩展目录 → 命令进面板）、卸（挑一个 → **再说一遍要删哪个** → 回车才删 → 命令出面板）、重载（重扫 + 宿主重启）。**装 zip 也补上了（DF-1008）**：写 zip 包的路径 → 解包 → 验清单 → 装上（**包不许写到扩展目录外面去**，**id 必须是安全的文件夹名**）。**还差**：装远端与扩展市场、覆盖已装的扩展、扩展的依赖与版本冲突。
3. **`activationEvents` 的完整语义**：这一版只在命令被按下时加载扩展；`onLanguage`、`onView`、`onStartup` 等没有。事件会传给宿主，但编辑器不据此加载。
4. **扩展的热重载与调试**：现在有「重新加载扩展」，但它是**全部重启**（宿主被关掉另起一个）；**只换一个扩展**的重载没有，扩展的调试也没有。
5. **窗口级验收**：扩展命令在面板里的样子、按下去之后的反馈、**装上去的扩展在面板里看得见**，都还没有窗口级的证据。
6. **宿主的重启与看护**：宿主自己退了，现在只是状态栏说一句；没有「再起一个」。
7. **扩展改文件这一层还差三件（DF-1005 的边界）**：**权限与审批**（扩展让编辑器改文件，现在没有这一层——**改当前文件与改别的文件都一样直接改**）；**改没开着的文件的改动撤销不回来**（跟 LSP 给关着的文件改名是同一个取舍，状态栏会明说，但**没有撤销的入口**）；**扩展读别的文件时读到的是整个文本**（不是结构、不是一段范围）。
8. **视图这一层还差四件（DF-1006 的边界）**：**视图的内容是编辑器画的行**，扩展**不能画图、不能定样式**；**视图不能刷新自己**（没有 `refresh` 这个 API，扩展只能整份替换）；**视图不能放在别的容器里**（只有 `sidebar` 一个容器）；**扩展不能往别人的视图里放东西**（视图 id 判重，但没做「谁 owns 谁」的检查）。
9. **菜单这一层还差五件（DF-1007 的边界）**：**只有视图的标题栏**能放按钮（**标签条、命令面板、底部面板都还没有菜单**）；**条件只认 `view == <id>` 一种**（VS Code 的条件语言大得多）；**按钮是文字不是图标**（扩展不能带自己的图标）；**按钮不能自己禁用自己**（没有 `enabled` 这个说法）；**编辑器里一个右键菜单都没有**——菜单贡献也就无从谈起。
