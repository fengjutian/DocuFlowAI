# AGENTS.md

CodeWeaver：一个自研原生编辑器（Rust + wgpu/winit）、一个 Agent 运行时（Node/TypeScript，ACP 端点）与一个 Tauri 控制台。本文件是所有 agent 在本仓库工作时的约定。

## 仓库结构

- `editor/` — 自研原生编辑器，Rust workspace（16 个 crate，产品版本 `0.10.0`）。**它现在是一个独立的 git 仓库**（远端 `https://github.com/fengjutian/WorkEdit.git`）：**编辑器的代码提交到那儿**，本仓库不再跟踪它（`.gitignore` 里有 `/editor/`）。本仓库留下的是**文档与外壳**。
- `codeweaver-hermes-lab/` — Agent 运行时、ACP 端点与扩展宿主（TypeScript/Node，`0.10.0`）
- `codeweaver-workspace/` — 控制台前端 + Tauri 外壳（React/Vite/Tauri，`0.10.0`）
- `client/` — 上游研究基线（Zed，只读，不提交）
- `doc/` — 版本文档与设计文档（进度文档、ADR、方案）
- `scripts/` — 本地开发栈（`dev.py`、`check-runtime.py`）
- `editor/tools/` — 窗口级验收脚本（PowerShell，在 WorkEdit 仓库里）

**代码与文档分家了**：改编辑器的代码 → 在 `editor/` 里提交并推到 WorkEdit；改进度文档、设计文档、`third_party` 清单 → 在**本仓库**提交。**写版本文档仍然先写**（`doc/PROJECT_PROGRESS_V0.X.0.md`），只是它住在父仓库、代码住在 WorkEdit。

## 常用命令

所有 cargo 命令都从仓库根执行，必须带 `--manifest-path`：

```powershell
# 编辑器
cargo build --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml -p codeweaver-editor
cargo test  --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace
cargo clippy --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --all-targets

# 运行时（ACP 端点）
cd codeweaver-hermes-lab; npm test

# 控制台
cd codeweaver-workspace; npm run build

# 本地全栈（后端 + 控制台）
python scripts/dev.py --runtime pi

# 编辑器（开发模式：日志进 .dev-logs\editor.log，Ctrl+Shift+D 开开发者面板）
D:\github\DocuFlowAI\editor\target\debug\codeweaver-editor.exe <文件> --dev
```

窗口级验收脚本（`editor/tools/*.ps1`）**必须串行跑**：每个脚本开头都会 `Stop-Process -Name codeweaver-editor`，并行会互相杀掉对方的窗口。

**开发过程中不要跑窗口级脚本**。它们会杀掉编辑器进程、抢走键盘焦点、往系统里注入按键，会打断人正在做的事。只在统一回归的那一轮跑它们；开发阶段只跑 `cargo test` 与 `npm test` 这类不影响桌面的检查。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\format-check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\rename-check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\task-check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\command-check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\terminal-check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\git-check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\git-unit-check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\debug-check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\search-check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\settings-check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\agent-check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\workbench-check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\window-check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\acp-contract-check.ps1
```

## 开发流程

1. **先写版本文档再实现**：新版本先建 `doc/PROJECT_PROGRESS_V0.X.0.md`（写清本期做什么、每项的验收标准），再动代码。
2. **产品版本必须与主进度文档号一致**：`0.9.0` ↔ `V0.9.0`。改动版本时 `editor/Cargo.toml`、`editor/Cargo.lock`、两个 Node 子项目、`src-tauri/tauri.conf.json`、ACP 握手版本要一起改。**ACP 的协议版本（`PROTOCOL_VERSION` / `ACP_PROTOCOL_VERSION`，现在是 1）是协议版本，不是产品版本**——它跟着协议走，不跟着版本号走。
3. **「完成」= 实现 + 自动化测试 + 可追溯验收结果**。三项缺一不可。
4. **Mock 契约通过与真实运行时通过分开记录**，不互相替代。
5. **未完成项只能标「计划 / 进行中 / 阻塞」**，界面占位不算完成。
6. **开发优先，测试收口**：实现过程中不要每步都跑全量回归；把回归集中到一轮里跑完，验收数字回填进版本文档 §6。开发阶段只跑不影响桌面的检查（`cargo test`、`npm test`），窗口级脚本留到统一回归那一轮。

## CI 与依赖登记（父仓库）

- `.github/workflows/ci.yml` 是这个仓库的门禁，推送与 PR 都跑四个 job：**运行时**（`npm run typecheck` + `npm test`）、**控制台**（`npx tsc --noEmit` + `npx vite build`）、**本地开发栈**（Python 语法 + `--help`）、**第三方依赖登记**（`scripts/check-third-party.py`）。跑在 **Node 22**（README 声明的最低版本）与 **windows-latest** 上。
- **CI 里没有、也不该有**需要真实运行时的证据（要模型 key、要活的 Hermes、要 WSL2 边界）。那些仍然是人工门禁；Mock 契约通过**不能**当成真实运行时通过。
- **编辑器不在这个仓库的 CI 里**：它住在 WorkEdit，窗口级脚本会抢桌面，统一回归那一轮再跑。
- **新加依赖要登记**：直接运行时依赖必须在 `third_party/manifest.toml`（解析后的固定版本 + 许可证 + 来源）与 `third_party/LICENSES.md` 里有条目；`python scripts/check-third-party.py` 会核对，CI 也跑它。补条目用 `--write`（许可证从 `node_modules` 里读），补完再 `--check` 验一遍。**开发依赖（devDependencies）不登记**——它们不进交付物。

## 代码风格

- Rust edition 2024；注释与文档注释一律英文，UI 文案用中文。
- **不要跑 `cargo fmt`**：仓库当前未按 rustfmt 格式化（`--all --check` 有 47 处差异），格式化会淹没 diff。手工保持缩进。
- 分层单向依赖：`app`（组合）→ `platform`（窗口/输入/IME）→ `render`（GPU），`ui`/`text`/`editor-core` 只通过稳定接口用下层能力；业务状态不进渲染层。
- 一次语义变更 = **一次事务**（如格式化、Agent 批量改动），保证撤销一次整体回退。
- 失败要**明说原因**：没有语言服务器、服务器断开、状态冲突等，都要在状态栏给出原因，不静默什么都不发生。
- **键盘焦点只有一个**：终端开着时键盘在终端上（`terminal_has_focus`），别的地方要键（面板、输入框、快捷键）先把焦点要回去；模态面板用 `a_modal_is_open()` 挡住同时开两个。终端与构建任务共用下方面板，互斥时状态栏**明说**原因。
- **窗口分三轮画**：窗口的矩形 → 窗口的字 → 浮层。浮在内容上的东西（菜单、补全列表、悬浮提示、代码操作、标签页与资源管理器右键菜单、快速打开、符号面板）必须用 `push_overlay_quad` / `push_overlay_text` 画进浮层；画进前两轮会被底下的字**透出来**（面板不透明也挡不住——字是后画的）。面板型窗口（设置、命令面板、搜索、Git、开发者面板）整窗覆盖并提前 `return scene`，不受这条影响。

## 环境约束（Windows / PowerShell 5.1）

- 仓库目录带 **Low 完整性标签** → 在仓库里构建出的二进制以低完整性运行，**起不了 Medium 完整性的 `node.exe`（os error 5）**。验收脚本因此把编辑器复制到 `%LOCALAPPDATA%\CodeWeaver\check` 再运行。
- 同一条约束管着 **`git.exe`**（`D:\Program Files\Git\cmd`，Medium 完整性）：仓库里的二进制（含 `cargo test` 的测试二进制）起不了它。因此凡是要真跑 `git` 的单元检查，都得把测试二进制复制到 `%LOCALAPPDATA%` 之外再跑（见 `editor/tools/git-unit-check.ps1`）；`cargo test` 里那组检查会整组跳过并打印 `BLOCKED:`——**跳过不算通过**。
- 同一条约束还管着**系统临时目录**：`%TEMP%` 是 Medium 完整性，**低完整性的测试二进制写不进去**（`create_dir_all` 报「拒绝访问。 (os error 5)」）。单元测试要落文件就写进 **crate 自己的 `target/`** 里：`crates/platform/src/testing.rs` 的 `scratch()` / `scratch_dir()` / `scratch_project()` 就是干这个的（`CARGO_MANIFEST_DIR/target/test-scratch`）。别用 `std::env::temp_dir()`。跑全量 `cargo test --workspace` 时若只有 `tempfile::tempdir()` 那两条红（`codeweaver-extensions` 的 `downloads_and_installs_a_zip`、`zed-path` 的 `test_canonicalize_restores_on_disk_spelling`），把 `TEMP`/`TMP` 指到工作区内的可写目录即可，那是环境限制不是代码缺陷。
- 测试**别写用户真实的设置文件**：应用层的测试要把 `zoom_path`（字号设置）等指向 scratch 目录，别让测试去动 `%APPDATA%\CodeWeaver\` 里的真东西。
- 本机 `rust-analyzer` 是 rustup 代理且组件未装在默认工具链，代理报「Unknown binary」；可用二进制在 `%USERPROFILE%\.rustup\toolchains\1.98.1-x86_64-pc-windows-msvc\bin\rust-analyzer.exe`，用编辑器的 `--lsp <program>` 点名它。
- 验收用的工程必须自带空 `[workspace]` 表，并放在工作区之外，否则 `cargo locate-project` 会报「believes it's in a workspace when it's not」。
- **窗口级脚本里数颜色：屏幕上的像素就是主题里的十六进制，方块和文字一样。** 渲染器把**色块**颜色转成线性值再写进 sRGB 表面，硬件写出来时变回主题里的那个十六进制；**文字**走 glyphon，它自己转同一条 sRGB 曲线。于是两边是同一个颜色空间、同一套换算，数颜色只有一种办法：常数直接写成字节 `@(r, g, b)`（就是主题里那个槽位的十六进制），后面注明是哪个槽位。**以前不是这样**：色块的颜色被当线性值用、又被表面转了一次，文字那一遍没过，所以方块要用 `To-Pixel`、文字要用 `To-Bytes`，拿错办法数出来永远是 0；六个脚本（`command`/`git`/`search`/`terminal`/`task`/`debug`）踩过"用文字的办法数方块"这一脚，2026-12-02 渲染管线改掉之后 `To-Pixel` 这个换算已不再成立（见 `editor/docs/adr/0009-syntax-highlighting.md` §9）。
- **窗口级脚本的颜色断言跟着主题走**：断言里的颜色 = 主题里对应槽位的值（`crates/platform/src/themes/codeweaver-dark.json` 的键，槽位名在 `crates/platform/src/theme.rs` 的 `Window` 结构里）。每个脚本把自己的 `%APPDATA%` 指向自己的一份并写 `{"workbench.colorTheme": "CodeWeaver Dark"}`，所以断言的是**代码里那套不透明的主题**，跟编辑器默认长什么样无关（默认是 VS Code 的 `Dark 2026`，它有几个槽位带 alpha，断言那些要算混合，脆）。
- PowerShell 5.1：不支持 `&&` / `||`，不要用 `/dev/null`、heredoc、`sed -i`；写文件用 `[System.IO.File]::WriteAllText($p, $s, [Text.UTF8Encoding]::new($false))` 防 BOM，临时 `.ps1` 含中文必须存成 UTF-8 **BOM**（否则按 GBK 解析）。

## Git

- 默认分支 `main`。**不要 `git add` / `git commit` / `git stash`** —— 本仓库有并发自动提交机制，工作区脏是正常的。
- 自动提交会**在回合中途**发生：刚写完的新文件可能已经被提交掉，`git status` 里它显示成「已修改」甚至干脆不出现。**`git status` 不是「这一轮改了什么」的清单**——要确认文件内容，用 Read/Grep 直接看盘上的文件，别拿 diff 当唯一依据。

## 安全

- 密钥不落仓库、不进命令行：模型 key 从 Hermes profile 的 `.env` 读取。
- 第三方代码与许可证：`client/` 下只做研究，不复制实现文本；引入依赖要固定版本并更新 `third_party/manifest.toml` 与许可证清单。
- 危险操作要能被审批拦住：涉及删除、推送、发布的动作走策略门，指名审批到具体命令。
