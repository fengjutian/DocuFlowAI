# VS Code 源码借鉴与迁移清单

原样搬运进度：完整的 VS Code snippet 解析器、直接依赖和许可证已收入 [`editor/vendor/vscode-snippet/`](../editor/vendor/vscode-snippet/)。补全入口通过 Node 执行由原版 TypeScript 严格编译生成的 `snippetParser.cjs`（ES2022、CommonJS）。目前支持展开及首个占位符选中，连续 Tab 导航待完成。

这份清单记录全部候选模块及原始建议优先级。目前已迁移 snippet 扫描器，补全接入、占位符导航与 LSP 能力声明待完成。其余条目均为迁移候选。表中的 CodeWeaver 路径用于定位已有实现，迁移进度以 [V0.12.0 验收记录](PROJECT_PROGRESS_V0.12.0.md) 为准。

可以借鉴，但对 CodeWeaver 这种 Rust + wgpu/winit 原生编辑器来说，VS Code 最有价值的不是 UI 实现代码，而是：

1. 状态模型和服务边界
2. 功能行为定义
3. 边界条件与测试用例
4. 扩展协议设计

TypeScript/DOM 渲染层不适合直接移植。

## 最值得借鉴的源码

| 优先级 | VS Code 模块 | 可借鉴内容 | CodeWeaver 对应位置 |
|---|---|---|---|
| P0 | Working Copy / Text File | dirty、保存冲突、自动保存、外部修改、关闭保护 | `platform/session.rs`、`workspace/watch.rs` |
| P0 | Bulk Edit / Undo Redo | 跨文件编辑、单事务撤销、失败回滚 | `platform/rename.rs`、`platform/code_action.rs`、`editor-core` |
| P0 | Context Key / Keybinding | 命令启用条件、焦点隔离、快捷键冲突解析 | `platform/commands.rs`、`keybindings.rs` |
| P0 | Extension Host Protocol | 主进程与扩展进程隔离、RPC 生命周期 | `extension-host`、`platform/extension_host.rs` |
| P1 | Search Model | 搜索结果树、增量刷新、替换预览与逐项确认 | `workspace/search.rs`、`platform/search.rs` |
| P1 | Layout / Views | Sidebar、Panel、Editor Group 的状态与恢复 | `platform/layout.rs`、`panes.rs`、`bottom_panel.rs` |
| P1 | Snippet / Suggest | 占位符状态机、补全 resolve、提交字符 | `platform/completion.rs` |
| P1 | Markers / Problems | 诊断聚合、排序、资源分组、增量更新 | `platform/lsp.rs`、底部 Problems 面板 |
| P2 | Chat Editing | AI 改动会话、预览、接受/拒绝、冲突处理 | `agent-ui`、`platform/diff_review.rs` |
| P2 | Terminal / Tasks | 实例生命周期、焦点、任务与终端共存 | `platform/task.rs`、`bottom_panel.rs` |

### 1. 文件生命周期：当前最该深入研究

入口：

- [textFileEditorModel.ts](../editor/vscode-main/src/vs/workbench/services/textfile/common/textFileEditorModel.ts)
- [textFileEditorModelManager.ts](../editor/vscode-main/src/vs/workbench/services/textfile/common/textFileEditorModelManager.ts)
- [workingCopyService.ts](../editor/vscode-main/src/vs/workbench/services/workingCopy/common/workingCopyService.ts)
- [filesConfigurationService.ts](../editor/vscode-main/src/vs/workbench/services/filesConfiguration/common/filesConfigurationService.ts)

重点学习其状态机：

```text
磁盘内容 → 已解析模型 → dirty → saving → saved
                         ↘ conflict / orphan / error
```

这对 V0.12 的自动保存、失焦保存、外部修改保护、批量关闭特别有用。建议把 VS Code 的测试场景翻译成 Rust 测试，而不是照搬实现。

### 2. 跨文件编辑和事务

入口：

- [undoRedoService.ts](../editor/vscode-main/src/vs/platform/undoRedo/common/undoRedoService.ts)
- [bulkEditService.ts](../editor/vscode-main/src/vs/workbench/contrib/bulkEdit/browser/bulkEditService.ts)
- [undoRedoService.test.ts](../editor/vscode-main/src/vs/platform/undoRedo/test/common/undoRedoService.test.ts)

CodeWeaver 已经强调“一次语义变更 = 一次事务”，这里非常匹配。值得引入的概念有：

- 每项编辑带资源版本
- 应用前统一验证
- 文本、文件创建、删除、重命名归入同一工作区事务
- 部分失败不留下半完成状态
- 多资源撤销栈通过同一 operation ID 关联

这会让 LSP Rename、Code Action、Agent 批量修改共用一条可靠管道。

### 3. Context Key 与命令系统

入口：

- [keybindingResolver.ts](../editor/vscode-main/src/vs/platform/keybinding/common/keybindingResolver.ts)
- [contextkeys.ts](../editor/vscode-main/src/vs/workbench/common/contextkeys.ts)
- [keybindingResolver.test.ts](../editor/vscode-main/src/vs/platform/keybinding/test/common/keybindingResolver.test.ts)

这是 VS Code 最值得复刻的架构之一。例如：

```text
terminalFocus && !modalOpen
editorTextFocus && editorHasSelection
agentPanelVisible && agentCanCancel
```

命令、快捷键、菜单显隐共享同一套条件表达式，可以逐步替代目前散落的 `if terminal_has_focus`、`a_modal_is_open()` 等判断，减少焦点类 bug。

### 4. 扩展宿主协议

入口：

- [extHost.protocol.ts](../editor/vscode-main/src/vs/workbench/api/common/extHost.protocol.ts)
- `vscode-main/src/vs/workbench/api/browser/mainThread*.ts`
- `vscode-main/src/vs/workbench/api/common/extHost*.ts`

重点借鉴：

- Main Thread 与 Extension Host API 成对出现
- 句柄 ID 管理远程对象
- 注册返回 disposable
- 宿主崩溃后资源统一失效
- 激活、超时、取消和错误均通过协议表达
- API 与内部实现隔离

CodeWeaver 已有 `extension-host` crate，适合借这个模型补齐生命周期，而不是追求 VS Code API 的完整兼容。

### 5. Snippet、补全和编辑体验

入口：

- [snippetParser.ts](../editor/vscode-main/src/vs/editor/contrib/snippet/browser/snippetParser.ts)
- [suggestModel.ts](../editor/vscode-main/src/vs/editor/contrib/suggest/browser/suggestModel.ts)
- `vscode-main/src/vs/editor/contrib/snippet/test`
- `vscode-main/src/vs/editor/contrib/suggest/test`

V0.12 正计划补齐 snippet/占位符跳转/resolve。可以直接借鉴其行为规则：

- `${1:name}`、`${2}`、`$0` 的遍历顺序
- 同编号占位符联动编辑
- 多光标 snippet session
- 输入越界后退出 snippet
- completion resolve 延迟加载
- commit character 与 Enter/Tab 的优先级

这里测试用例比生产实现更有价值。

### 6. 搜索与替换

入口：

- [searchModel.ts](../editor/vscode-main/src/vs/workbench/contrib/search/browser/searchTreeModel/searchModel.ts)
- [searchModel.test.ts](../editor/vscode-main/src/vs/workbench/contrib/search/test/browser/searchModel.test.ts)

建议参考它的“结果模型”，不要参考 DOM 树渲染：

```text
SearchResult
└── FolderMatch
    └── FileMatch
        └── Match
```

这样可以自然支持折叠、增量结果、上下项导航、替换预览、逐项确认以及文件变化后的失效处理。

### 7. AI 编辑闭环

入口：

- [chatEditingService.ts](../editor/vscode-main/src/vs/workbench/contrib/chat/common/editing/chatEditingService.ts)
- [chatEditingServiceImpl.ts](../editor/vscode-main/src/vs/workbench/contrib/chat/browser/chatEditing/chatEditingServiceImpl.ts)
- `vscode-main/src/vs/workbench/contrib/inlineChat/test/browser`

适合对照 CodeWeaver 已有的 Agent 改动预览，重点观察：

- 编辑会话与普通聊天分离
- 文件快照和请求之间的关联
- streaming edit 的临时状态
- keep/reject 的粒度
- 用户继续编辑后的冲突
- 会话取消后的清理

不过不建议照搬 VS Code 的 Agent/Chat 抽象：CodeWeaver 已经有 ACP、策略快照、审计和隔离 worktree，这部分自身架构更强。

## 不建议优先借鉴

- `src/vs/base/browser` 的 DOM 控件：与 wgpu 原生渲染不匹配。
- Monaco 的完整文本模型：CodeWeaver 已经有 Rust 文本核心和 `sum_tree`，重写收益低。
- Electron 进程模型：可以学职责分层，不要复制具体 IPC 和窗口实现。
- 全量 VS Code Extension API：成本巨大，应先做能力白名单。
- VS Code Chat UI：可以借状态机与测试，不应让其产品形态反向限制 ACP 设计。

## 建议的借鉴顺序

近期最合理的是：

1. Text File / Working Copy 状态机
2. Context Key 与快捷键解析
3. Bulk Edit + Workspace Undo
4. Snippet/Suggest 测试矩阵
5. Extension Host 生命周期
6. Search 和 Layout 的结果/状态模型
7. Chat Editing 的冲突场景

另外，`vscode-main` 使用 MIT 许可证，允许修改和再发布，但如果直接复制实质性源码，需要保留版权及许可证声明；仓库内已有 [LICENSE.txt](../editor/vscode-main/LICENSE.txt)。对当前项目而言，最稳妥的方式仍然是“借设计、移植测试场景、用 Rust 重新实现”。
