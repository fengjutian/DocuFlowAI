# CodeWeaver V0.11.0 产品化进度

## 1. 本期目标

V0.10.0 已有 ACP Agent、搜索、Git、调试与扩展的底层接线，但窗口里的产品形态仍然不可发现：Agent 只能靠快捷键把整个缓冲区当提示词发送，侧栏多数时候只有状态文字，整体视觉密度也没有形成统一规范。

V0.11.0 先做产品化收口，不继续横向增加协议能力。本期第一项是 **DF-1101 可发现的 AI 对话面板**。

## 2. DF-1101 可发现的 AI 对话面板（已实现，见 §4）

目标：用户不需要知道隐藏快捷键，也能看见 AI、输入问题并发送；发送的问题与附带的代码上下文是两件不同的东西。

验收标准：

- Agent 面板有明确的“AI 助手”标题、对话内容区和底部输入框。
- 活动栏有独立 AI 图标；点击直接打开右侧对话并聚焦输入框，面板打开时图标有选中标记。
- `Ctrl+Shift+M` 打开面板后，键盘焦点进入输入框；`Esc` 把焦点还给编辑器但不关闭对话。
- 用户在输入框写问题，`Enter` 发送；空问题不发送并明确提示。
- 发送的是输入框里的问题，不再把当前文件全文冒充问题。
- 当前文件或选区仍通过 ACP context resource 单独附带，不与问题文本拼成一段。
- 发送后清空输入框；Agent 流式输出、工具调用、审批、Diff 和取消沿用现有通道。
- 命令面板里能搜到“聚焦 AI 对话输入框”；原 `Ctrl+M` 改为聚焦输入框，不再立即发送整个文件。
- 面板关闭或焦点不在输入框时，输入不会落进 AI 输入框。
- 单元测试覆盖：打开/聚焦、输入、退格、发送、空输入拒绝、Esc 归还焦点、发送后清空。

## 3. 后续开发项

- **DF-1102 工作台视觉规范（进行中）**：第一轮已把正文默认值从 16px/22px 收紧到 14px/20px、窗口内容空带从 16px 收紧到 4px、状态栏从 24px 收紧到 22px。后续继续统一字体、间距、分隔线、悬停与选中颜色；以信息密度和层级为目标，不逐像素复制 VS Code。
- **DF-1103 搜索侧栏产品化**：常驻搜索输入、结果分组、匹配摘要、刷新与清空。
- **DF-1104 源代码管理侧栏产品化**：变更分组、提交输入、暂存/取消暂存/放弃入口。
- **DF-1105 调试侧栏产品化**：配置选择、变量、监视、调用栈、断点分组与控制条。
- **DF-1106 扩展侧栏产品化**：已安装、启用状态、安装/卸载/重载入口与空状态引导。

### DF-1107 请求级幂等键（运行时）

问题：现在两次 `POST /api/v1/tasks/{taskId}/executions` 就是两次执行。客户端重试一次没收到答案的请求，模型就跑了两遍；同一个键在这里没有意义，因为根本没有键。

目标：同一个请求意图只产生一次执行。

验收标准：

- `POST /api/v1/tasks/{taskId}/executions` 接受 `Idempotency-Key` 请求头（也接受请求体里的 `idempotencyKey`）。
- 同一个 (taskId, key) 的第二次请求**不新建执行**：返回第一次那一次执行（200，响应里带 `idempotentReplay: true`）。
- 同一个 key 但请求内容不同 → 409 `idempotency_key_conflict`，说清是哪个 key、冲突在哪。
- 并发的两个同 key 请求 → 只产生一次执行，第二个等第一个的结果，而不是各跑一遍。
- 索引落盘（`<dataDir>/idempotency.json`）：服务重启后同一个 key 仍然是同一次执行。
- 不带 key 的请求行为不变（每次都新建执行）。
- 服务端没接幂等服务时，带 key 的请求明确报 501，不静默忽略这个头。
- 单元测试覆盖：重复 key 复用同一次执行、内容不同冲突、并发只跑一次、重启后仍然复用、不带 key 不受影响。

### DF-1110 CI 发布门禁与依赖登记（父仓库）

问题：仓库现在**一次自动验证都没有**——远端是 `github.com/fengjutian/DocuFlowAI`，但没有 `.github/`，每次推送都要靠人记得跑一遍命令。另外 `third_party/manifest.toml` 里只有编辑器（已独立成 WorkEdit 仓库）的 Rust crate，**这个仓库自己的 Node 依赖一个都没登记**：AGENTS.md 要求「引入依赖要固定版本并更新 `third_party/manifest.toml` 与许可证清单」，这条规矩现在没有落地的地方。

目标：推送即验证；交付物里的每个依赖都登记在案。

验收标准：

- `.github/workflows/ci.yml` 在 push 与 PR 上跑四个门禁：**运行时**（`typecheck` + `npm test`）、**控制台**（`tsc --noEmit` + `vite build`）、**本地开发栈**（Python 语法 + `dev.py --help`）、**第三方依赖登记**（下面那条）。
- 门禁跑在 **Node 22**（README 声明的最低版本）与 **windows-latest**（本产品的主平台）上。
- `scripts/check-third-party.py`：两个 Node 项目的**运行时依赖**（不含 devDependencies——构建工具不进交付物）必须在 `third_party/manifest.toml` 里有条目，且**版本与 lock 文件解析出的版本一致**、来源是 npm registry；清单里多余的 npm 条目也要报出来（陈旧条目）。
- 脚本把「该登记但没登记」的依赖一次列全，而不是报一个走一个。
- `--write` 可以把缺失条目按 node_modules 里的许可证补进清单（补完仍要用 `--check` 验一遍）。
- 清单与 `third_party/LICENSES.md` 补齐这 19 个依赖的许可证。
- **不把需要真实运行时的证据混进 CI**：要模型 key、要活的 Hermes 的那些 `validate:*` 仍然是人工门禁——按仓库规矩，Mock 契约通过与真实运行时通过分开记录，CI 不替代后者。

### DF-1109 全局审批中心（运行时与控制台）

问题：待审批的权限请求只能在**某一个执行详情页**里看到并处理。一个审批请求在用户看着别的页面时提出来，界面上没有任何地方能看见它——总览的「待审批」数还是客户端从事件流里自己数出来的，与服务端真正的待办未必一致。

目标：待审批的请求有一个**总入口**，而且计数只有一个来源。

验收标准：

- 运行时：`GET /api/v1/approvals` 列出**所有活跃执行**的待审批请求，每条带上所属执行与等待答复的运行时。
- 某个适配器读自己的待办失败时，**不当成没有**：接口返回 `warnings` 说明是哪个执行读失败，不静默丢掉——被丢掉的请求意味着 agent 一直等在那里而没人知道。
- 控制台新增「审批」页：列出待审批请求（执行、运行时、工具、请求内容），可直接**允许 / 拒绝**，拒绝可写原因；空状态说明当前没有待办。
- 总览的「待审批」计数改用服务端这一个来源，不再由客户端从事件流重建；点击计数跳到审批页。
- 审批页在服务重启后显示为空的待办并说明原因（没有活的会话可以批准），不假装还能批。
- 单元测试覆盖：跨执行列出待办、适配器读失败变成 warning 而不是丢弃。

### DF-1108 控制台按「提交意图」带幂等键

问题：控制台点「启动执行」之后如果超时，用户会再点一次。没有幂等键，这就是两次执行。

目标：同一次提交意图的重试，是同一次执行。

验收标准：

- 控制台在一次提交意图内生成一个幂等键；请求内容变了就换新键（同键不同内容会被服务端判为冲突）。
- 请求失败（网络错误、超时）后重试，沿用同一个键。
- 请求成功后这次意图就结束；下一次提交是新意图、新键——用户可以合法地把同一个提示词跑两遍。
- 服务端返回 `idempotentReplay: true` 时，界面明说「这一次执行之前已经启动过，没有新建」，而不是假装刚启动。

## 4. 验收记录

开发阶段证据（不影响桌面）：

- `cargo test --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml -p codeweaver-platform --lib`：837 项全部通过，0 失败。
- DF-1101 新增 4 项窗口状态单测：打开即聚焦；输入、退格与 Esc；空问题拒绝；提交后清空且端点失败明说。
- 第二轮新增 AI 活动栏图标与点击接线；搜索、源代码管理、调试、扩展的空状态改为可点击的真实命令，不再是死文字。
- `codeweaver-platform` 当前为 839 项全部通过，0 失败。
- DF-1102 同步更新默认字号、行高、工作区像素字号换算与布局规格测试。

DF-1107 / DF-1108（运行时与控制台）：

- `codeweaver-hermes-lab`：`npm run typecheck` 0 错误；`npm test` 723 项，722 通过、0 失败、1 项跳过（跳过项是仓库原有的）。
- 新增 `src/tests/unit/idempotency.test.ts` 13 项：同键两次只跑一次并答回同一次执行；同键不同请求 409 冲突；不带键每次都新建；键放在请求体里同样有效；空键 400；服务端没接幂等服务时 501 而非忽略；并发同键只产生一次执行；重启后同一个键仍是同一次执行；同一个键在另一个任务上是另一次请求；索引读不出来是错误而不是空索引；指纹与键序无关；过期记录会被清掉；冲突报成冲突而不是 500。
- 新增 `src/persistence/idempotency-store.ts`（落盘索引 `<dataDir>/idempotency.json`，原子写、严格读、24 小时 TTL）与 `src/tasks/idempotency.ts`（起一次还是重放一次的决定在这里，不在 HTTP 层）。
- `src/api/app.ts`：`POST /api/v1/tasks/{taskId}/executions` 支持 `Idempotency-Key` 头（也接受请求体 `idempotencyKey`）；CORS 允许头加上 `Idempotency-Key`。
- `codeweaver-workspace`：`npx tsc --noEmit` 0 错误；`npx vite build` 成功。新建执行对话框按「提交意图」发键：内容变则换键、失败重试沿用旧键、成功即结束这次意图；服务端答 `idempotentReplay` 时界面明说「之前已经启动过，没有新建」。
- 顺手修了两处文档漂移：控制台 README 说「`POST /api/v1/runtimes/{id}/disable` 服务端尚未实现」——服务端早就实现了（`src/api/app.ts`），README 与「执行列表来自事件流」的旧说法一并更正。

DF-1109（全局审批中心）：

- `codeweaver-hermes-lab`：`npm run typecheck` 0 错误；`npm test` 725 项，724 通过、0 失败、1 项跳过（仓库原有的）。新增 2 项 API 测试：跨两个活跃执行列出待办并带上等待答复的运行时；运行时读不到自己的待办时返回 `warnings` 而不是空清单。
- 运行时：`ExecutionCoordinator.pendingApprovals()` 汇总所有活跃执行的待审批；`GET /api/v1/approvals` 是收件箱。适配器读待办失败会变成 warning，不静默丢弃——被丢掉的请求意味着 agent 一直等在那里而没人知道。
- `codeweaver-workspace`：`npx tsc --noEmit` 0 错误；`npx vite build` 成功。新增「审批中心」页（允许/拒绝、请求内容、所属执行与运行时、读不到待办时的 warning），总览的「待审批」数改用服务端这一个来源并在有待办时给出入口。
- 删掉了 `usePendingPermissionCount`（客户端从事件流重建的计数），避免与真正的待办不一致。

DF-1110（CI 发布门禁与依赖登记）：

- 新增 `.github/workflows/ci.yml`：四个门禁——运行时（`npm run typecheck` + `npm test`）、控制台（`npx tsc --noEmit` + `npx vite build`）、本地开发栈（`py_compile` + 两个脚本的 `--help`）、第三方依赖登记。跑在 Node 22 与 windows-latest 上，push 与 PR 都触发。
- 新增 `scripts/check-third-party.py`：两个 Node 项目的**直接运行时依赖**必须在 `third_party/manifest.toml` 里有条目，版本与 lock 文件解析出的版本一致、来源是 npm registry；清单里多余的 npm 条目也报出来（陈旧条目）。一次列全所有问题，`--write` 能按 `node_modules` 里的许可证补条目，补完重新读清单再验一遍。
- `third_party/manifest.toml` 补齐 19 个 npm 依赖（pi-agent-core 1.5.0、pi-ai 1.5.0、jsonc-parser 3.3.1、以及控制台的 16 个），并加了一段头注释说明 Rust crate 那组是编辑器留下的记录。`third_party/LICENSES.md` 补齐同样的 19 条许可证。
- 本机验证：`python scripts/check-third-party.py` → `ok: 19 runtime dependencies are declared with their resolved versions`；`npm ci --dry-run` 两个子项目都退出 0（lock 与 package.json 一致）；两个 Python 脚本的 `--help` 与 `py_compile` 都退出 0；`ci.yml` 用 YAML 解析器读过，四个 job 都在。
- **CI 里刻意没有**需要真实运行时的证据（模型 key、活的 Hermes、WSL2 边界）：按仓库规矩，Mock 契约通过与真实运行时通过分开记录，CI 不替代后者。编辑器也不在这个 CI 里——它住在 WorkEdit，窗口级脚本会抢桌面。

尚未运行窗口级脚本；按仓库约定留到统一回归。

