# CodeWeaver 项目进度与开发计划 V0.10.0

文档号：`V0.10.0`  
产品版本：`0.10.0`  
状态：进行中（DF-1001 已实现；窗口级验收待跑）  
更新日期：2026-12-01

---

## 1. 本期结论

V0.9.0 把**工作区**这一层补齐了：一个 `.code-workspace` 文件可以点名好几个文件夹，编辑器把它们收在一个工程里（DF-0901），搜索、符号索引、会话恢复、根的增删都跟着多根走。

**但扩展还只是「一张清单」。** 侧边栏的「扩展」分区能列出装了哪些扩展、能把某一个关掉（DF-0920）——**扩展的程序从来没有被启动过**。清单里的 `main` 是死的，`activationEvents` 是死的，`contributes.commands` 是死的：**一条扩展的命令都不在命令面板里，按 `Ctrl+Shift+P` 也找不到它**。

这不是「少接一根线」，是**扩展生态最外面那一层没长出来**。这一期做 **DF-1001 扩展宿主接到编辑器上**：

1. **扩展的程序真的被启动**：装在 `%APPDATA%\CodeWeaver\extensions` 或 `<工程根>\.codeweaver\extensions` 里、带 `main` 的扩展，编辑器起一个**宿主进程**（Node），把扩展的清单交过去。
2. **扩展的命令出现在命令面板里**：`contributes.commands` 里的每一条命令都进命令表（`Ctrl+Shift+P` 能搜到、选中就跑）。命令的分组是**扩展的名字**——不是「编辑」，是「Rust Tools」。
3. **跑一条扩展的命令 = 宿主真的执行它**：编辑器发 `executeCommand`，宿主把扩展的程序叫起来，扩展跑完把结果说回来。
4. **扩展的话进状态栏**：宿主发来的 `showMessage` 与 `log`，一个进状态栏，一个进开发者面板的日志。
5. **宿主起不来、扩展跑不起来、命令没人接，都要明说**：不静默。

本期**不做**的（结转在 §7）：扩展 API 的完整面（文件读写、编辑器访问、侧边栏视图、菜单）、扩展的安装与卸载、扩展市场的任何事情。

**这一期的形状跟前面几轮一样**：**纯计算放新组件，窗口只做接线**。

- **清单与发现**已经在 `crates/extensions`（DF-0920 落的）：`extension.json` 的读与校验、文件夹的发现、启停的记忆。这一层一个字没动。
- **协议**已经在 `crates/extension-host`（JSON-RPC 2.0，一行一条；`initialize` / `executeCommand` / `shutdown` / `log` / `showMessage`）。这一层**加了一个方法**（`activate`，见下），别的没动。
- **新增组件 `crates/platform/src/extension_host.rs`**：**宿主会话**（起进程、握手、发命令、收通知）与**命令的归属**（哪条命令属于哪个扩展）——**不认识窗口**，可以被单元测试钉住。
- **窗口**（`crates/platform/src/lib.rs`）只做三件事：把扩展的命令**注册进命令表**、把「跑了某条扩展命令」变成「发给宿主」、把宿主的话**放进状态栏**。

**这一版动了一件以前没做过的事**：编辑器第一次**自己起一个 Node 进程**。这带来一条硬约束，写在这里——**仓库里的二进制是低完整性的，起不了中等完整性的 `node.exe`**（os error 5）。因此这一期的验收**分成两份，不互相替代**：

- **Mock 契约**（`cargo test` 能跑）：对着仓库里的**假宿主**（`crates/extension-host/src/bin/fake_extension_host.rs`）——它是 Rust 写的，低完整性起得来。钉住的是**编辑器这一侧的协议与接线**。
- **真运行时**（要复制到工作区之外跑）：对着**真 Node 宿主**（`codeweaver-hermes-lab` 里那个 `extension-host.mjs`）——钉住的是**真扩展真跑起来**。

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
| 外壳与命令 | 命令注册表、命令面板、活动栏与侧边栏分区、行号槽、底部状态栏、键位可改、开发模式、Codicons（DF-0909）、扩展视图（DF-0920） | 窗口级验收 | 可用 |
| 编辑体验 | 缩略图滑块、面包屑、文件图标、缩放、分屏视图、多光标补齐 | 窗口级验收 | 可用 |
| **扩展生态（本期）** | 清单与发现（DF-0920）、**宿主接到窗口上（DF-1001）** | 扩展 API 的完整面、安装与卸载、扩展视图的过滤 | 进行中 |

## 3. V0.10.0 开发项

### DF-1001 扩展宿主接到编辑器上（已实现，窗口级验收待跑）

扩展现在是一张清单：装在哪儿、叫什么、哪个开着，都读得出来；**它的程序从来没有被启动过**。清单里的 `main` 是死的，`contributes.commands` 是死的——**一条扩展的命令都不在命令面板里**。

这一期让扩展**真的跑起来**：编辑器起宿主进程、握上手、扩展把命令交上来、命令进命令面板、按下去扩展真的执行。

验收标准：

- **扩展的命令进命令面板**：`contributes.commands` 里的每一条命令都出现在 `Ctrl+Shift+P` 里，**分组是扩展的名字**（不是「编辑」）。
- **扩展没有 `main` 的命令也在**：清单里声明了命令但没有 `main` 的扩展，命令照样列出来；按下去时**明说**「这个扩展没有程序，命令跑不了」——不给一个按了没反应的命令。
- **宿主真的被启动**：编辑器起一个宿主进程（`--extension-host <program>` 或 `CODEWEAVER_EXTENSION_HOST` 环境变量指的那个程序），握手用 `initialize`，把**开着且有 `main`** 的扩展交过去（id、文件夹、`main`）。
- **跑一条命令 = 宿主真的执行它**：编辑器发 `executeCommand`（命令 id + 参数），宿主答。结果与错误都回编辑器；**出错要说出是什么错**。
- **扩展的话看得见**：宿主发来的 `showMessage` 进状态栏，`log` 进开发者面板的日志。
- **宿主起不来要明说**：宿主程序不存在、起不来、握手就死——状态栏说出是**哪一种**，不静默。
- **关掉的扩展不启动**：被关掉的扩展不交给宿主，它的命令也不在命令面板里（关掉就关干净）。
- **组件拆分**：宿主会话与命令归属在 `crates/platform/src/extension_host.rs`（**不认识窗口**）；协议在 `crates/extension-host`；清单在 `crates/extensions`；窗口只做接线。
- **单元测试覆盖**：扩展的命令进命令表、命令的分组是扩展名、没有 `main` 的命令按下去明说、关掉的扩展不进命令表、宿主起不来明说、宿主的话进状态栏。

实现落点：

- **`crates/extension-host/src/protocol.rs`**：
  - **加一个方法 `activate`**：宿主在握手之后**自己去加载每个扩展的程序**，编辑器不替它做——扩展的加载是宿主的事（它才知道该 `require` 哪个文件）。参数是扩展的 id、文件夹与 `main`。
  - `initialize_params` 多带一个 `activationEvents`（扩展说它什么时候该醒）。
- **`crates/extension-host/src/bin/fake_extension_host.rs`**：假宿主**学会 `activate`**（回答「醒了」并把它加载的命令报上来），这样编辑器这一侧的接线能对着它验。
- **`crates/platform/src/extension_host.rs`（新组件，22 个单测，不认识窗口）**：
  - `HostSession`：起宿主、握手、唤醒扩展、发命令、收通知。**它是纯会话**：它知道 JSON-RPC 的话怎么说，不知道窗口长什么样。
  - `ExtensionCommand`：**一条扩展的命令**（id、给人看的名字、分组=扩展名、属于哪个扩展、有没有程序）。这是「命令表里那一条」的形状。
  - `commands_of(extensions)`：**从装了的扩展里算出命令表**——**关掉的扩展不算**、**没有 `main` 的扩展算但标出来**。
  - `route(command_id)`：**一条命令归谁**。
- **`crates/platform/src/lib.rs`**：
  - `extensions: Vec<extensions::Installed>` 旁边多一个 `extension_host: Option<extension_host::HostSession>` 与 `extension_commands: Vec<extension_host::ExtensionCommand>`。
  - 启动时读扩展之后：**把扩展的命令注册进命令表**（`commands.register`）——命令面板读的就是这张表，所以命令自动就在面板里了。
  - `run_named_command`：**命令 id 属于某个扩展时**，走扩展的路（发 `executeCommand`），不是「命令 X 还不知道怎么跑」。
  - 每帧 `pump_extension_host()`：把宿主发来的 `showMessage` 放进状态栏、`log` 放进开发者面板。
- **`crates/platform/src/commands.rs`**：`Command::new` 之后的命令需要一个**分组**——扩展命令的分组是扩展的名字。
- **命令行**：`--extension-host <program>` / `--extension-host-arg <arg>`（跟 `--dap` 一个路子），环境变量 `CODEWEAVER_EXTENSION_HOST` / `CODEWEAVER_EXTENSION_HOST_ARGS` 也认。
- **真 Node 宿主**：`codeweaver-hermes-lab/src/extension-host/extension-host.mjs`——一个 Node 程序，读 JSON-RPC、加载扩展、把扩展注册的命令执行掉。**它是本仓库里第一个「编辑器起 Node」的证据**。

已知边界（本版本内不做，写在 §7 结转里）：扩展 API 的完整面（文件读写、编辑器访问、侧边栏视图、菜单）、扩展的安装与卸载、`activationEvents` 的完整语义（这一版只认 `onCommand:` 与 `*`）、扩展的调试与热重载。

### DF-1002 扩展 API 第一版（计划）

扩展能用的东西只有「执行一条命令」。这一版给的是**最小的一份**：`codeweaver.window.showInformationMessage`（扩展给人看一句话）与 `codeweaver.workspace.workspaceFolders`（扩展知道自己在哪个工程里）。先让**一个真实的扩展能做一件小事**，再扩展面。

## 4. 未开发功能拆分

### 仍留在 V0.10.0 后面的

- 扩展 API 的完整面：文件读写、编辑器访问（读文本、设选区、插入文本）、侧边栏视图、菜单贡献。
- 扩展的安装与卸载（现在只有「读现有的文件夹」）。
- 扩展视图的过滤与搜索。
- `activationEvents` 的完整语义：这一版只认 `onCommand:<id>` 与 `*`；`onLanguage`、`onView` 等没有。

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
```

### 6.2 结果

（待回填）

## 7. 本期结转

（待回填）
