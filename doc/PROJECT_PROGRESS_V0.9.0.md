# CodeWeaver 项目进度与开发计划 V0.9.0

文档号：`V0.9.0`  
产品版本：`0.9.0`  
状态：进行中（DF-0901/0902/0903/0904/0905/0906/0907/0908 已实现，窗口级验收待跑）  
更新日期：2026-11-27

---

## 1. 本期结论

V0.8.0 把编辑器的**编辑体验**补齐了：缩略图滑块、面包屑、文件图标、缩放、分屏视图、多光标补齐（细节见 [V0.8.0 §6.2](./PROJECT_PROGRESS_V0.8.0.md)）。自动化测试 747 项全绿，clippy 0 告警。

**但编辑器还只认「一个文件夹」**。VS Code 与 Zed 的工程有两层：**文件夹**（folder）与**工作区**（workspace）。一个 `.code-workspace` 文件可以点名**好几个文件夹**，编辑器把它们一起收在一个工程里；文件树里每个根占一行，文件在各自的根下面；打开别的文件夹时，切换的是整个工程。

现在编辑器只认一个根：文件树跟着打开的文件走（`show_tree_of`），工程根就是那个文件的上一级目录。**多根工程做不了**——这不是「少一个按钮」，是工程模型少了一层。

本期做 **DF-0901 工作区文件**：

1. **工作区文件是 JSON**，跟 VS Code 一个形状：

   ```json
   {
     "folders": [
       { "path": "../editor" },
       { "path": "../console", "name": "控制台" }
     ],
     "settings": { "editor.fontSize": 16 }
   }
   ```

   `folders` 数组每项一个 `path`（可带 `name`），`settings` 是对象。**相对路径按工作区文件自己所在的目录解析**，绝对路径照旧。

2. **打开工作区**：在文件树里点一个 `.code-workspace` 文件，或者启动时把它当参数传进来，它就**开成工作区**，不是当文本文件打开。命令 `workspace.save` 把当前的根写回工作区文件。

3. **文件树变成多根**：打开工作区后，每个根文件夹**占一行**，可展开可收起，文件在各自的根下面；**只有一根时也占一行**（工作区就是工作区）。**没有工作区文件的老样子不变**：一个文件夹的工程还是把内容直接铺开，不多出一行。

4. **工作区名看得见**：侧边栏标题变成工作区的名字，状态栏右边写着「· 工作区 X」，状态栏的消息说明确说「工作区 X 打开了 N 个文件夹」。

5. **读不出来要明说**：文件不在、JSON 坏了、`folders` 不是数组、某个文件夹在磁盘上没了——**哪一种都要说清楚是哪一种**，不静默什么都不发生。

6. **组件拆分**：工作区文件的读写放在新组件 `crates/platform/src/workspace_file.rs`（不认识 `NativeApplication`）；多根的树放在 `crates/workspace/src/tree.rs` 的 `FileForest`（不认识窗口）。窗口只负责把「点了哪个文件」变成「打开哪个工作区」。

本期**不做**的（写在这里时还是结转，**如今都已经做掉了**）：工作区里的 `settings` 真正生效（DF-0905）、会话恢复（DF-0906）、把文件夹加进已经打开的工作区（DF-0907）。剩下的边界在 §7 结转里。

本期还做 **DF-0902 全局搜索覆盖工作区的所有根**：工作区能点名好几个文件夹，搜索却只搜一个根——那是不成的。现在**工作区开着时，搜索搜的是它点名的每一个文件夹**，地方按文件路径排在一起，**地方的说法是相对它自己那个根**（`src/main.rs:12`）；**同一个地方只算一处**（两个根套在一起时）；**最多的处数是整次搜索的上限**。没有工作区时老样子不变：搜当前文件所在工程。

本期还做 **DF-0903 真调试适配器 debugpy**：调试功能**从 V0.6.0 起就只对着仓库里的假适配器验过**——每一版文档都记着这一句。假适配器是**跟客户端同一只手写的**，它只会跟客户端一致，证明不了编辑器对**真适配器**说的话是对的。本轮拿 **debugpy**（Python 的真适配器）把整条链跑通：**握手 → 断点 → 停住 → 栈帧 → 变量 → 继续 → 退出**。跑通之前有两个真问题，**都是假适配器永远暴露不出来的**：

1. **握手的顺序反了**。协议文档写的是「适配器说它准备好了 → 送断点 → configurationDone → launch」。**debugpy 不是这样**：它**要知道了程序怎么起，才肯说它准备好了**（要先看 launch 的参数，才知道这个会话是什么形状）。仓库的客户端是「等 `initialized` 事件才发 launch」——对着 debugpy **死锁**：等一个永远不会来的事件。真正的顺序是 **VS Code 的那个**：`initialize` → `launch` → （`initialized`）→ `setBreakpoints` → `configurationDone`（VS Code 的 `debugSession.ts` 就是这么发的）。
2. **`source.path` 给错了**。仓库把断点文件写成**编辑器的地址**（`file:///C:/…`），而适配器是**从磁盘上读程序的文件**的——那个地址对它没有意义，断点会放不下或者放错地方。给它的必须是**磁盘上的路径**。

本轮把**握手的顺序抽成一个新组件**（`crates/dap/src/handshake.rs`），顺序的规则在那里，**不认识的窗口**；调试会话的驱动也从 `platform/src/lib.rs` **搬进了 `platform/src/debug.rs`**（lib.rs 少了 175 行）。真适配器的验收是**一个真的测试**（`crates/platform/tests/real_adapter.rs`）加一个**在工作区之外跑**的脚本（`tools/dap-real-check.ps1`）：它**不碰桌面**（不起窗口、不抢焦点、不动指针），所以本地就能跑。

**第一轮做完的是 DF-0901 工作区文件**：编辑器原来只认**一个**文件夹（文件树跟着打开的文件走），现在多了一层**工作区**。一个 `.code-workspace` 文件（JSON，`folders` 数组每项一个 `path`、可以带 `name`，外加一个 `settings` 对象）点名好几个文件夹，编辑器把它们收在一个工程里；**相对路径按工作区文件自己所在的目录解析**，所以整个文件夹搬走了那个文件还是同一个意思。**点文件树里的 `.code-workspace` 文件就开成工作区**（不是当文本文件打开），命令行传进来也一样。**文件树里每个根占一行**，可展开可收起，文件在各自的根下面；**没有工作区文件的老样子不变**（一个文件夹的工程还是把内容直接铺开）。**工作区名看得见**（侧边栏标题与状态栏右边）。**读不出来要明说**：文件不在、JSON 坏了、`folders` 不是数组、第几项没有 `path`、某个文件夹在磁盘上没了——**分别说清楚是哪一种**。新组件 `crates/platform/src/workspace_file.rs`（16 个单测）不认识 `NativeApplication`：这个文件的读写、路径的解析、名字的来路，都是**纯计算**；多根的树是 `crates/workspace/src/tree.rs` 里新的 `FileForest`（7 个单测），**原来那棵树一个字没动**，多根是加在上面的一层。命令 `workspace.save`（`Ctrl+Shift+S`）把根写回已经打开的工作区文件；没有工作区就在根的旁边写一个 `<文件夹名>.code-workspace`。`.code-workspace` 在文件树里有**自己的记号**（青色框里一条竖线，像一个分屏的窗口）。本轮把**产品版本从 `0.8.0` 抬到了 `0.9.0`**（ACP 的协议版本仍是 1）。

**第三轮做完的是 DF-0903 真调试适配器 debugpy**：调试**第一次对着真适配器跑通了**。用的适配器是 **debugpy 1.8.22**（装在 `%LOCALAPPDATA%\CodeWeaver\check\debugpy-venv` 这个**仓库之外**的虚拟环境里，**不污染用户自己的 Python**），走的是 `python -m debugpy.adapter` 的 **stdio 通道**（DAP 的传输层一个字没改）。跑通的完整一轮是：**握手 → 断点 → 停住 → 栈帧 → 变量（`total = 42`）→ 继续 → 程序跑完退出（退出码 0）**，用时 **2.23 秒**。过程中改掉的两个真问题：**握手的顺序**（从「等 `initialized` 才发 launch」改成 VS Code 的 `initialize → launch → initialized → setBreakpoints → configurationDone`）与 **`source.path` 给的形态**（从编辑器的地址 `file:///…` 改成**磁盘上的路径**）。另外把**适配器关于自己的话**（debugpy 的 telemetry）从面板里滤掉了——那是说给机器听的，不是说给人听的。新组件 `crates/dap/src/handshake.rs`（11 个单测）管**顺序的规则**，`platform/src/debug.rs` 管**会话的驱动**（从 `platform/src/lib.rs` 搬过来，lib.rs 少了 175 行）。真适配器的验收是**一个真的测试**加一个**在工作区之外跑**的脚本 `tools/dap-real-check.ps1`——**不碰桌面**，所以本地就能跑。
**第四轮做完的是 DF-0904 Git 分支与远端**：Git 面板从「改过的文件」与「最近的提交」两块，变成**三块**——第三块是**分支与远端**。**当前在哪个分支标出来**（绿色的 `●`），**远端的名字与地址都看得见**（名字是橙的，地址是蓝的），**切得过去**（`Enter`）、**建得出来**（`N` 问名字，回车就建好并切过去）、**取回/更新/推送**各有各的键（`F` / `U` / `P`）。**推送不能按一下就没了**：它先要确认（说清推到哪个远端的哪个分支），回车才算。**状态栏左边常驻写着现在在哪个分支**。这一轮的四个命令也进了命令表：`git.showBranches` / `git.fetch` / `git.pull` / `git.push`，键位与面板里那四个字母一一对应（`Ctrl+Alt+B/F/U/P`）。

这一轮的设计有一条是刻意的：**「读 git 说的话」是纯计算**（`parse_branches` / `parse_remotes`），**单测不需要 git**——仓库里跑得起来，不必把测试二进制搬出工作区；真 git 的检查才需要搬。另外两条是这一轮踩出来的，写在这里：**`git branch -a` 要看全 refname**（用 `%(refname:short)` 的话，远端的 `refs/remotes/origin/HEAD` 会缩成 `origin`，看着像本地分支）；**`git pull` 得说清是哪个远端的哪个分支**（分支没跟着远端时，光一个 `git pull` 只会说「不知道该合并哪个」）。


**第五轮做完的是 DF-0905 工作区里的设置生效**：工作区文件里的 `settings` 段**从 DF-0901 起就解析出来了，却一直没有用**——字号还是只从 `%APPDATA%\CodeWeaver\settings.json` 读。现在**工作区的设置盖用户的设置**（VS Code 的口径：写在工作区文件里的设置是**给这一个工程**写的）。工作区用 **VS Code 的名字与单位**（`editor.fontSize`，**像素**），用户文件用**编辑器自己的**（`fontSize`，**百分比**），两者说的是同一件事——**16 像素就是平常大小（100%）**，换算在**一个地方**做（新组件 `crates/platform/src/workspace_settings.rs`）。工作区把字号定住时，**用户的设置文件一个字都不动**，而且**改不了的时候要明说**（「工作区把字号定成 125% 了，你的 110% 这里用不上」），状态栏右边也写着「（工作区定的）」——**一个改不动的东西不能让人以为改了就生效**。

这一轮定下来的那一条口径是文档里早就写着「下一步要定」的那条：**谁盖谁**。答案是 VS Code 的那个：**工作区盖用户**。理由也简单：用户设置文件是**给所有人、所有工程**的，工作区文件是**给这一个工程**的——后写的那个更具体，就该它说了算。

**第七轮做完的是 DF-0907 工作区的根可以增删**：工作区文件里的 `folders` 段**从 DF-0901 起就只能整体打开**——能打开一个工作区，却**不能把文件夹加进去、也不能拿掉一个**。工程模型少这一层，**一个工作区就成了一次性的**。现在两条命令补上了：`workspace.addFolder`（`Ctrl+Shift+A`）问路径、回车就加进去；`workspace.removeFolder`（`Ctrl+Shift+R`）**把工作区的根列出来让人挑**（一个工作区不止一个文件夹时说「拿掉哪个」是没法回答的）、回车就拿掉。**路径怎么给**：相对工作区文件自己所在的目录（和读工作区文件时一样），或者绝对路径。**文件夹不在磁盘上 → 明说，不加进去**；**已经在工作区里的文件夹不加第二遍**；**没有工作区开着 → 明说「还没有工作区，先打开一个工作区文件」，不开盒子**。**写回文件失败要明说但不拦人**（「加进来了，但工作区文件写不进去：…」）——树已经是新的了。

这一轮的组件拆分是照着前几轮的路子：**根的增删是纯计算**（在 `crates/platform/src/workspace_file.rs` 里，`add_root` / `remove_root`），**挑哪个根的盒子是纯状态**（新组件 `crates/platform/src/workspace_box.rs`，不认识窗口），**画那只盒子的函数留在 `lib.rs`**（与 `push_rename_box` 同处）。

这一轮踩到的一个坑，写在这里是为了下一个人别再踩：**同一个文件夹可以有好几种写法**（`editor` / `./editor` / 全路径），照字符串比会把**同一个文件夹当成两个**加进去。判据是 `canonicalize()`——**比的是真实文件夹**，不是写法。

**第八轮做完的是 DF-0908 工作区里的符号（全局符号搜索）**：工作区能搜**文字**（DF-0902），却搜不了**符号**——「这个函数在哪定义的」「这个类型叫什么」只能一个文件夹一个文件夹地翻。工程模型的这一层少了它，「工程」就只是一堆**文件**，不是一堆**东西**。现在 `Ctrl+Shift+O`（命令 `workspace.gotoSymbol`）弹出一个**符号面板**：写几个字，列表里只剩名字像它的那些，**回车跳到定义的那一行**。

**列的是定义，不是调用**：同一个名字被调用一百次，列表里只有一处——**那一处是它被定义的地方**。抽符号用的是 **tree-sitter**（编辑器本来就在用它做高亮），每种语言一份**标签查询**（`queries/*_tags.scm`），只写定义不写调用。

这一轮的设计是**三层纯计算 + 一层窗口**：**抽符号**是新组件 `crates/syntax/src/symbols.rs`（`SymbolKind` / `Symbol` / `SymbolScanner`，不认识窗口也不认识路径）；**建索引**是新组件 `crates/workspace/src/index.rs`（`SymbolEntry` / `SymbolIndex` / `index_in`，走文件夹、跳过二进制与大文件、**同一个文件只算一次**）；**面板**是新组件 `crates/platform/src/symbol_panel.rs`（输入框 + 列表 + 后台扫描 + 过滤）；**窗口只负责把「挑了哪个符号」变成「打开哪个文件的哪一行」**。

**扫描跑在后台线程上**：项目里的文件多，走一遍要时间，窗口不能冻住。**过滤是在内存里做的**：索引已经建好了，写一个字不用把项目重扫一遍。**大工程有上限**：文件太多时只扫一部分，并且**明说**（「太多了，只看前面这些」）。

这一轮定下来的**语言范围**：**Rust、Python、JavaScript/TypeScript、Go**；**C/C++ 与 JSON 这一轮不抽**——C 的函数定义套了好几层声明符，抽错了比不抽更坏。**变量只有顶层的进索引**（函数里面的局部变量会把列表淹掉）。这两条都写在 §7 结转里。

| 模块 | 已完成 | 仍缺失 | 判断 |
|---|---|---|---|
| 文本内核 | Rope/Anchor/事务、撤销重做、多选、多光标、查找替换 | 结构化编辑（折叠/括号匹配） | 可用 |
| 视图与输入 | 布局、命中测试、拖拽选区、滚动、可见区定位、IME、分屏视图、多光标 | 横向分屏、三栏以上 | 可用 |
| 工作区 | 文件读写、指纹、外部变更检测、文件树、全局搜索与替换、搜索规则、**符号索引（DF-0908）** | 索引跟着文件变 | 可用 |
| **工程模型**（本期） | 单根工程、**工作区文件与多根（DF-0901）**、**全局搜索覆盖所有根（DF-0902）**、**工作区设置生效（DF-0905）**、**会话恢复（DF-0906）**、**根可以增删（DF-0907）**、**符号索引与全局符号搜索（DF-0908）** | 索引跟着文件变、C/C++ 的符号 | 进行中 |
| 标签与会话 | 标签模型、多标签、脏状态、关闭确认、**会话恢复（DF-0906）** | 最近项目 | 可用 |
| 语言能力 | 语法高亮（后台）、LSP 补全与诊断、格式化、重命名、代码操作 | onType 格式化、重命名预备 | 可用 |
| 调试 | DAP 客户端、断点、单步、变量、条件断点、表达式求值、调用栈、跳源码、**真适配器 debugpy 已验（DF-0903）** | 命中次数、多线程、调试控制台 | 可用 |
| Agent | ACP 客户端、面板、审批、流式输出、上下文选择、Diff 按块批准、轨迹 | 语义冲突判断 | 可用 |
| 开发工具 | 任务运行器、交互式终端、Git 面板、全局搜索与替换、**分支与远端（DF-0904）** | 真伪终端（PTY）、终端多标签、图形化的冲突解决 | 基础可用 |
| 外壳与命令（V0.7.0） | 命令注册表、命令面板、活动栏与侧边栏分区、行号槽、底部状态栏、键位可改、开发模式 | 窗口级验收（统一回归那轮） | 可用 |
| 编辑体验（V0.8.0） | 缩略图滑块、面包屑、文件图标、缩放、分屏视图、多光标补齐 | 窗口级验收 | 可用 |

## 3. V0.9.0 开发项

### DF-0901 工作区文件（多根工作区）（进行中）

编辑器现在只认一个文件夹。本期让它认**工作区**：一个 `.code-workspace` 文件点名好几个文件夹，编辑器把它们收在一个工程里。

验收标准：

- **工作区文件是 JSON**：`folders` 是数组，每项至少有 `path`，可以带 `name`；`settings` 是对象（本期只解析，不生效）。**相对路径按工作区文件所在目录解析**，绝对路径照旧。
- **文件夹的名字**：文件里写了 `name` 就用那个；没写就用文件夹自己的名字；文件夹在磁盘上不在了就用文件里写的那串路径，并**明说这个文件夹没了**。
- **打开工作区有两条路**：在文件树里点一个 `.code-workspace` 文件；启动时把它当参数传进来。两条路都是**开成工作区**，不是当文本文件打开。
- **文件树变成多根**：打开工作区后**每个根占一行**（可以展开收起），文件在各自的根下面；**只有一根时也占一行**。**没有工作区文件的老样子不变**：一个文件夹的工程还是把内容直接铺开。
- **工作区名看得见**：侧边栏标题变成工作区名，状态栏明说工作区打开了几个文件夹。
- **读不出来要明说**：文件不在、JSON 坏了、`folders` 不是数组、文件夹没了——**分别说清楚**，不静默什么都不发生。
- **组件拆分**：工作区文件的读写在 `crates/platform/src/workspace_file.rs`，多根的树在 `crates/workspace/src/tree.rs` 的 `FileForest`；两者都不认识 `NativeApplication`。
- **保存工作区**：命令 `workspace.save` 把当前的根写回已经打开的工作区文件；没有打开工作区时，把当前文件夹写成 `<文件夹名>.code-workspace` 放在根的旁边，并明说写到了哪儿。
- 单元测试覆盖：工作区文件读对了、相对路径解析对了、`folders` 坏了要报错、多根树的行对不对、收起的根不再显示它的文件、单根时不额外多一行。

实现落点：

- **新组件 `crates/platform/src/workspace_file.rs`（16 个单测）**，不认识 `NativeApplication`：
  - `Folder{path, name}`——文件里写的那一串路径与它给的名字；`Contents{folders, settings}`——文件里的内容；`Root{name, path, there}`——解出来的文件夹（`there` 说它还在不在）；`Workspace{path, name, roots, settings}`——**打开着的**工作区。
  - `read(path)` / `write(path, &Contents)`：读与写这个文件；`parse(text)` 把 JSON 变成内容，**坏了要说出是哪儿坏了**（不是合法的 JSON / `folders` 不是数组 / 第几项没有 `path`）。
  - `roots(base)`：把 `folders` 里的路径解成磁盘上的路径——**相对路径按工作区文件自己所在的目录解**，绝对路径照旧；名字用文件给的 `name`，没给就用文件夹自己的名字。
  - `is_workspace_file(path)`：按后缀认（大小写不算）；`name_of(path)`：工作区的名字是文件去掉后缀。
  - `Workspace::contents()`：写回去的时候，路径写成**相对于文件自己的目录**的样子，能读回来还是同一个意思。
- **`crates/workspace/src/tree.rs` 新增 `FileForest`（7 个单测）**：几个文件夹就是几棵树。
  - `FileForest::single(root)`：一个文件夹，**它的内容直接铺开**（没有工作区文件时的老样子）。
  - `FileForest::many(folders)`：每个文件夹**占一行**（`name` + 路径），行可以收起；收起的文件夹不显示它的文件。
  - `toggle(path)`：点的是文件夹就收起或展开它，点的是里面的目录就交给那一棵树；`contains`、`roots`、`refresh` 跟单棵树一个路子。
  - 窗口里那棵树（`FileTree`）**一个字没动**，多根是**加在上面的一层**。
- **`crates/platform/src/lib.rs`**：
  - `tree: Option<FileForest>` 取代 `Option<FileTree>`；新增 `open_workspace: Option<workspace_file::Workspace>`（**名字跟那个「文件服务」的 `workspace` 字段分开**，两个是不同东西）。
  - `open_file(path)`：**先看是不是工作区文件**，是就开工作区，不是文本文件。
  - `open_the_workspace(path)`：读文件 → 建多根的树 → 状态栏说「工作区 X 打开了 N 个文件夹」，**少了的文件夹当场说出来**；读不出来就说读不出来的原因。
  - `show_tree_of(path)`：**有工作区时树不跟着文件走**——工作区点名的文件夹不因为打开了别的文件就变。
  - `go_to_the_place_of_the_path()`：点面包屑里的文件夹 → 树换成那个文件夹（`single`），**工作区让位**（`open_workspace = None`）。
  - `sidebar_title()`：侧边栏标题在有工作区时是**工作区的名字**，没有时还是「资源管理器」。
  - `save_the_workspace()`：写回已经打开的工作区文件；没有工作区就在根的旁边写一个 `<文件夹名>.code-workspace`（`folders` 是 `[{"path": "."}]`）。
- **`crates/platform/src/commands.rs`**：新命令 `workspace.save`（「保存工作区」，`Ctrl+Shift+S`）。
- **`crates/platform/src/file_icons.rs`**：`.code-workspace` 有**自己的记号**（青色框里一条竖线，像一个分屏的窗口），跟别的记号都不像。
- 单测：`workspace_file.rs` 16 条（文件读对了、相对路径、绝对路径、名字、缺文件夹、读写往返、`folders` 坏了要报错）、`tree.rs` 7 条（单根不额外多一行、多根每个一行、收起的根不显示文件、单根的文件夹不能收起、里面的目录能开能关、refresh）、应用层 10 条（点开工作区文件 → 两个根各占一行、不是文本文件、侧边栏标题、状态栏、读不出来要说、缺文件夹要说、树不跟着文件走、写回自己的文件、没有工作区就自己建一个、命令行传进来也算）。

已知边界（本版本内不做，写在 §7 结转里）：工作区里的 `settings` **只解析不生效**（→ DF-0905 已做）；全局搜索仍然只搜一个根（→ DF-0902 已做）；工作区的根不能增删（→ DF-0907 已做）。

### DF-0902 全局搜索覆盖工作区的所有根（已实现，窗口级验收待跑）

工作区能点名好几个文件夹，但搜索还是只搜**一个**根（当前文件所在工程的那个）。一个工作区搜不到自己另一个根里的东西，这是不成的。

验收标准：

- **工作区开着时，搜索搜的是工作区点名的所有文件夹**，不是当前文件所在工程的一个根。
- **没有工作区时老样子不变**：搜的是当前文件所在工程（往上找到带清单的那一层）。
- **几个根里的地方放在一起排**，按文件路径排；地方的说法是**相对于它自己那个根**（`src/main.rs:12`，不是 `D:\…\src\main.rs:12`）。
- **同一个地方只算一处**：两个根套在一起（一个根在另一个根里面）时，那个文件里的那一行只出现一次。
- **最多的处数是整次搜索的上限**，不是每个根各算一份。
- **状态栏明说在几个文件夹里找**：「在 2 个文件夹里找：写要找的文字，回车开始找」。
- **组件拆分**：搜哪几个根是**纯计算**，放在 `codeweaver_workspace::search::search_in`；面板只负责说「往哪找」。
- 单元测试覆盖：两个根都搜到、套着的根只算一次、上限是整次的、地方相对自己那个根、没有工作区时搜整个工程。

实现落点：

- **`crates/workspace/src/search.rs`**：新增 `search_in(roots: &[PathBuf], needle, options)`——**一个根一个根地搜，把地方放在一起**：
  - **上限是整次的**：前面的根已经找到多少，后面的根就只能再找多少（`walk` 收到的 `max_hits` 是剩下的那一份）。
  - **同一个地方只算一次**：按「文件 + 行」记（**不是只按文件**——同一个文件里好几行都有那个词，每一行都是一处地方）。
  - `search(root, …)` 现在是 `search_in(&[root], …)`，**一个根的用法一个字没变**。
- **`crates/platform/src/search.rs`**：`SearchPanel` 的 `root: PathBuf` 变成 `roots: Vec<PathBuf>`。
  - `new(roots, needle)` / `with_replace(roots, needle)`：**构造面板就带上一组根**（原来只带一个）。
  - `root_of(path)`：**这个地方在哪个根里**——套着的根算**最里面那个**（`C:\a` 与 `C:\a\b` 都在时，文件在 `C:\a\b` 里就按 `C:\a\b` 说）。
  - `place_of(hit)`：地方**相对它自己那个根**说。
  - `start_search()`：搜的是**全部的根**（`search_in`）。
- **`crates/platform/src/lib.rs`**：
  - `the_roots_to_search()`：**工作区开着就用工作区的根**，否则用当前文件所在工程的根；一个都没有就说「没有打开的文件，不知道在哪儿找」。
  - `open_search_panel()`：把那一组根交给面板；**根多于一个时**状态栏说「在 N 个文件夹里找」。
  - `open_search_hit(hit, root)`：根变成**可选的**——那个地方不在任何根里时就说完整的路径。
- 单测：`workspace` crate 4 条（两个根都搜到、套着的根只算一次、上限是整次的、有一个根不在时跳过它照样搜）、`platform/src/search.rs` 3 条（面板搜遍所有根、根是哪一个、地方相对自己那个根）、应用层 2 条（工作区里两个根都搜到、没有工作区时搜的是整个工程）。

已知边界：搜索**还是按文件夹一个个走**（没有索引，大工程里慢）；`路径包含` 那个过滤是**相对每个根**的路径说的；替换（`Ctrl+Shift+H`）跟着搜索走，因此也会改到**所有根**里的文件。

### DF-0903 真调试适配器 debugpy（已实现）

调试功能从 V0.6.0 起就只对着仓库里的假适配器验过。假适配器 `crates/dap/src/bin/fake-dap-adapter.rs` 是**跟客户端同一只手写的**：它按客户端以为的协议回答，所以它证明不了编辑器对**真适配器**说的话是对的。本期拿 **debugpy**（Python 的真适配器）把整条链跑通。

验收标准：

- **对着真适配器跑通一整轮**：握手 → 断点 → 程序**停在断点上** → 栈帧说得清是哪个文件的哪一行 → **变量读得到**（`total = 42`）→ 继续 → 程序跑完，退出码 0。
- **握手的顺序按 VS Code 的来**：`initialize` → `launch` → （适配器说它准备好了）→ `setBreakpoints` → `configurationDone`。**不是**协议文档上那个顺序——debugpy 要先知道程序怎么起，才肯说它准备好了。
- **给适配器的是磁盘上的路径**，不是编辑器的地址（`file:///…`）：适配器是从磁盘上读程序的文件的那个。
- **适配器关于自己的话不进面板**（debugpy 的 telemetry）：面板是给人看的。
- **launch 说清楚在哪儿起**：程序在**它自己所在的文件夹**里起，`cwd` 一并说给适配器。
- **组件拆分**：顺序的规则放在 `crates/dap/src/handshake.rs`（**不认识窗口，也不认识 `NativeApplication`**）；会话的驱动放在 `crates/platform/src/debug.rs`；`platform/src/lib.rs` 只负责把「编辑器现在有哪些断点」递过去。
- **真适配器的验收要能追溯**：一个真的测试（`crates/platform/tests/real_adapter.rs`）加一个在工作区之外跑的脚本（`tools/dap-real-check.ps1`），**跑一次留下一份日志与报告**。

实现落点：

- **新组件 `crates/dap/src/handshake.rs`（11 个单测）**：握手的顺序是一个小状态机，只说「现在该送哪个请求」。
  - `Handshake::first()` → `Initialize`；`after_the_hello(launch, breakpoints)` → `Launch`；`when_it_is_ready(breakpoints)` → 每个文件一个 `SetBreakpoints`，最后一个 `ConfigurationDone`。
  - **顺序是有讲究的**：程序**先**起，断点**后**送。适配器要知道了程序怎么起，才知道该在哪儿放断点。
  - **「准备好了」早到也不慌**：适配器要是先说准备好了、还没回答 hello，断点会在 launch 之后**立刻**送出去（不是丢掉）。
  - 每一步**只送一次**：hello 不会问两遍，断点不会因为「准备好了」说两遍而送两遍。
- **`crates/dap/src/protocol.rs`**：新增 `LaunchRequest`（`program` / `args` / `cwd` / `extra`——`extra` 是**适配器自己的字段**，编辑器不懂就照传）与 `BreakpointRequest`（断点的行与条件）。`LaunchRequest::to_arguments()` 把它们写成请求。
- **`crates/dap/src/lib.rs`**：
  - `initialize` 的回答**有自己的通道**（`drain_hello()`）：程序要在适配器**回答** hello 之后才起，驱动得知道这件事什么时候发生了。
  - `launch(&LaunchRequest)`：带 `cwd` 与适配器自己的字段。
  - `set_breakpoints_with_conditions(path, …)`：**给的是路径**，参数名也跟着改（原来叫 `uri`）。
  - `send_step(&Step)`：把一步握手变成一个请求——「这一步在电线上是什么」的知识留在协议这一层。
  - **telemetry 的输出不进面板**（`category == "telemetry"` 的输出事件直接丢掉）。
- **`crates/platform/src/debug.rs`**：**会话的驱动从 `platform/src/lib.rs` 搬过来了**（lib.rs 少了 175 行）。
  - `Debugger::start(config, program)`：程序是**磁盘上的路径**，`cwd` 是它自己所在的文件夹。
  - `Debugger::pump(breakpoints)`：收适配器的话、按握手的顺序送该送的东西、问栈帧与变量。**这一段原来在 lib.rs 里**（一百多行的 match 堆在那儿）。
  - `Debugger::tell_about_the_breakpoints(uri, …)`：**把编辑器的地址换成路径**再给适配器；换不出来就说出来。
  - `path_for_the_adapter(path)`：路径写成**这个系统写的样子**（Windows 上是 `\`），适配器与编辑器说的才是同一个文件。
- **`crates/platform/src/lib.rs`**：`mod debug;` 变成 `pub mod debug;`（真适配器的验收要能用它）；`pump_debug()` 变成一行（把断点递给会话）；`tell_the_adapter_about_the_breakpoints()` 变成一行（交给会话去换路径）。
- **`crates/dap/src/bin/fake-dap-adapter.rs`**：假适配器改成**配置做完程序才起**（`launched` 与 `configured` 都到了才起），跟真适配器一个样子——不然新顺序下它会在断点送过去之前就报「停住了」，栈帧里的行数就是错的。
- 单测：`handshake.rs` 11 条（顺序、先到后到的两种情形、每一步只送一次、空断点、条件跟着走）、`protocol.rs` 3 条（launch 说什么、cwd、适配器自己的字段）、`dap/tests/client.rs` 2 条（**按握手的顺序**对着假适配器跑一轮，断点与栈帧都对）、`platform/tests/real_adapter.rs` 1 条（**对着真 debugpy** 跑一整轮）。

已知边界（本版本内不做，写在 §7 结转里）：调试**只对着一个适配器验过**（debugpy）；**别的语言的真适配器没验**；调试控制台没有（适配器的话只是列在面板里）；命中次数、多线程没有。

### DF-0904 Git 分支与远端（已实现，窗口级验收待跑）

Git 面板现在只有「改过的文件」与「最近的提交」两块。VS Code 的源代码管理视图还有两块：**分支**（当前在哪个分支、有哪些分支、可以切过去）与**远端**（有哪些远端、可以取回/更新/推送）。没有这两块，分支只能靠命令行切，远程只能靠命令行推。

验收标准：

- **分支看得见**：本地分支与远端分支都在列表里，**当前的分支标出来**，远端分支带远端的名字（`origin/main`）。
- **切得过去**：`Enter` 切到挑中的分支；切不动时**明说为什么**（有未提交的改动、那个分支不存在、有冲突）。
- **能建分支**：`N` 问名字，回车建出来并切过去；名字空着不行。
- **远端看得见**：远端的名字与它的地址（fetch 与 push 不一样时两个都写）。
- **取回/更新/推送**：三个动作各自是命令，也各有键；**推送要指名审批**——按推送键先要确认（说清推到哪个远端的哪个分支），回车才算。
- **当前分支看得见**：状态栏写着现在在哪个分支。
- **组件拆分**：**解析 git 说的话是纯计算**（`parse_branches` / `parse_remotes`），单测**不需要 git**——仓库里跑得起来；面板只负责「挑哪一个」。
- **不联网也能验**：真 git 的检查用**一个本地路径当远端**（`git remote add origin <文件夹>`），推与拉都在本机里跑，不碰网络。

实现落点：

- **`crates/platform/src/git.rs`**：
  - `Branch{name, current, remote, upstream}`、`Remote{name, fetch_url, push_url}`、`BranchItem{Branch, Remote}`——**面板上看到的一行**要么是一个分支，要么是一个远端。
  - `parse_branches(output)` / `parse_remotes(output)`：**纯计算**，git 说的话变成分支与远端。**单测不需要 git**，仓库里跑得起来。
    - 分支用 `git branch -a --format=%(HEAD)|%(refname)|%(upstream:short)` 读：**要看全 refname**——`refs/heads/` 是本地、`refs/remotes/` 是远端；`refs/remotes/*/HEAD` 是远端的指针，**跳过**（它不是一个分支）。用 `%(refname:short)` 的话，`refs/remotes/origin/HEAD` 会缩成 `origin`，**看着像本地分支**。
    - 远端用 `git remote -v` 读：**fetch 与 push 两行合成一个远端**，两个地址不一样时两个都留着。
  - `branches` / `remotes` / `current_branch`：问 git 要那三样东西。
  - `switch_to` / `create_branch`：`git switch`（旧版 git 退回 `git checkout`）。
  - **`switch_to_a_remote`**：**远端上的分支不是「切过去」就行的**——`git switch origin/main` 会说「那是个远端的分支」，而 `git checkout origin/main` 更糟：它把仓库丢进 **detached HEAD**（程序在一个谁也不是的地方）。这里的做法是 VS Code 的那个：**建一个跟着它的本地分支**（`origin/main` → 本地的 `main`），再切到那个本地分支；本地已经有了就只是切过去。
  - `fetch` / `pull` / `push`：`run()` 把 **stdin 接成 null**——远端要密码时不会把编辑器挂死，git 会自己说「问不出来」。
  - **`pull(root, remote, branch)`**：**把远端与分支说清楚**。分支还没跟着远端时，光一个 `git pull` 只会说「不知道该合并哪个」；说清楚之后快进就快进、快进不了就**明说**（`--ff-only`：合并会弹自己的窗口，编辑器没有那个窗口）。
  - `GitView`（文件 / 提交 / 分支三个视图）**取代** `showing_commits: bool`。
  - `GitPanel`：`load_branches()`（分支在前、远端在后）、`selected_branch()` / `selected_remote()`、`view()` / `hint()`。面板画分支与远端：**当前分支是绿的（带 `●`）**，**远端分支是灰的**，**远端的名字是橙的、地址是蓝的**，挑中的那一行背后有**一块自己的颜色**。
  - `GitBox` / `GitAsking`：**问 git 什么的那只盒子**（新分支的名字、推送的确认）。
- **`crates/platform/src/lib.rs`**：窗口接线（`B` 进分支视图、`Enter` 切分支、`N` 新建、`F` 取回、`U` 更新、`P` 推送 + 确认框）。
  - **面板的按键改成 `'keys:` 标签块**：没用的键**跳出块**而不是跳函数——面板**永远放得回去**（顺手修掉了「按了没用的键面板整个被丢掉」的老问题）。
  - `current_branch`：状态栏**左边常驻**写着「分支 X · 」；**编辑器启动时就读一次**（不是等面板打开才知道）。
  - `the_remote_of(panel)`：当前分支跟着哪个远端就用哪个；没跟就用第一个远端。
  - `ask_to_push` / `push_the_branch`：**推送先问**（`GitBox::confirm_push` 说清推到哪个远端的哪个分支），回车才真推。
- **`crates/platform/src/commands.rs`**：新命令 `git.showBranches` / `git.fetch` / `git.pull` / `git.push`。**键位与面板里那四个字母一一对应**：`Ctrl+Alt+B` / `Ctrl+Alt+F` / `Ctrl+Alt+U` / `Ctrl+Alt+P`（命令表有规矩：每条命令都要有键，且**不能有两个命令抢同一个键**）。
- **渲染层接线（`Chrome` 多了一个 `git_box`）**：**问 git 的那只盒子原来根本没画**——按 `N` 会「对着空气打字」。现在它跟别的盒子一样浮在面板上（面板打开时**只画地面**，面板的字不会盖在盒子上）。
- 窗口脚本 **`editor/tools/git-branch-check.ps1`**（本轮新写，**只做了静态校验，没有运行**：运行会抢桌面）。

单测（**+19**：git.rs 11 + 应用层 8）：

- git.rs **4 条纯解析**（不要 git）：分支读对了、git 说的话里没有分支时就是没有、远端读对了、远端没有自己的地址时用读回来的那个。
- git.rs **6 条真 git**（要 git，**在工作区之外跑**）：分支读得出来、切得过去、建得出来、远端读得出来、推得出去、**远端有的能取回来**。
- git.rs **1 条远端分支**（要 git）：**远端上的分支是「建一个跟着它的本地分支」再切过去**——不是 detached HEAD。
- 应用层 **8 条**：分支视图看得见分支与远端、`B` 能回到改过的文件、**状态栏写着当前分支**、面板里能建分支、面板里能切分支、**推送先要确认**、**没有远端时明说**、**`Ctrl+Alt+B` 直接开分支视图**。这 8 条的名字里都有 `git`，所以 `tools/git-unit-check.ps1` 的过滤（名字里有 `git`）**也覆盖得到**。

已知边界（本版本内不做，写在 §7 结转里）：**没有 `launch.json` 那样的 git 配置**（分支名、远端名都是命令行给的）；**没有图形化的冲突解决**；**不能删分支、不能删远端**；**合并与变基不做**；**拉取与推送不认凭据的交互**（要输密码的远端不行）。

### DF-0905 工作区里的设置生效（已实现）

工作区文件里的 `settings` 段**从 DF-0901 起就解析出来了，但一直没有用**——本期的字号还是只从 `%APPDATA%\CodeWeaver\settings.json` 读。这是不成的：工作区文件是**为一个工程写的**，写在里面的设置应当只管这个工程。

验收标准：

- **谁盖谁定了**：**工作区的设置盖用户的设置**（VS Code 的口径）。用户设置文件里写着的东西，在工作区里写了同一个设置时，**工作区说了算**。
- **设置的名字与单位各说各的**：工作区文件用 **VS Code 的名字与单位**（`editor.fontSize`，**像素**）；用户设置文件用**编辑器自己的**（`fontSize`，**百分比**）。两者说的是同一件事——**16 像素就是平常大小（100%）**，编辑器负责换算。
- **工作区没有覆盖时，一切照旧**：用户设置里的字号照用，老样子不变。
- **打开工作区，字号立刻变**：不用重启。
- **工作区的设置不该改用户的文件**：工作区把字号定住时，用户设置文件**一个字都不动**。
- **改不了的时候要明说**：
  - 工作区里的字号**不是一个数字** → 明说「不是一个数字，没有用上」，并**回退到用户的字号**（坏掉的设置不能把编辑器带下水）。
  - 工作区里写了**编辑器还不认的设置名** → 明说「还不认」（不静默忽略）。
  - **字号被工作区定住时**，用户在设置面板或用 `Ctrl+=` 改字号 → **明说「工作区把字号定成 X 了，这里改不了」**，而不是让人以为改了就生效。
- **组件拆分**：合并与换算的规则是**纯计算**，放在新组件 `crates/platform/src/workspace_settings.rs`（不认识窗口，也不认识 `NativeApplication`）。

实现落点：

- **新组件 `crates/platform/src/workspace_settings.rs`（8 个单测）**：两层设置与「谁盖谁」的规则，**纯计算**，不认识窗口。
  - `Settings`——**一层**设置（键 → 值，值是文件写下来的样子）。
  - `Settings::font_size()`：读 `editor.fontSize`（**像素**）→ 百分比（**16 像素 = 100%**）；**没有这一项**是 `Ok(None)`，**写了但不是一个数字**是 `Err`（**说清楚是哪个值坏了**）。
  - `Settings::unknown()`：这一层里**编辑器还不认**的设置名。
  - `resolve(user, workspace)`：**工作区盖用户**；**坏的值退回用户的值**并把错说出来；返回生效的字号、字号**是谁**说的、哪里不对、哪些设置还不认。
- **`crates/platform/src/lib.rs`**：
  - 应用状态多两个字段：**`user_zoom`**（用户设置文件里的字号）与 **`settings_in_force`**（现在生效的是什么、是谁说的）。**这两个是不同的事**：工作区可以把字号定住，而**用户的字号仍是用户的字号**。
  - `apply_the_settings_of_the_workspace()`：算出生效的设置并**立刻用上**（不用重启）。
  - `open_the_workspace()`：读完工作区就套用它的设置，状态栏**把设置的事一起说出来**（「工作区 X 打开了 N 个文件夹，字号 125%（工作区定的）」；坏了的值与还不认的设置名也都说出来）。
  - **工作区让位时**（点面包屑里的文件夹），字号**回到用户的**。
  - `set_zoom()`：改的是**用户的**字号（写进用户的文件），**工作区说了算时生效的字号不动**——并且**明说**（`say_the_size()`：「工作区把字号定成 125% 了，你的 110% 这里用不上」）。
  - 缩放的三个命令与 `Ctrl+滚轮`：**从用户的字号往上加**（不是从生效的字号——那会让用户的字号跟着工作区跑）。
  - 状态栏右边：字号后面写着「（工作区定的）」。
- 单测：**组件 8 条**（像素换算、没有这一项、值坏了要说明、还不认的设置被点名、没有工作区时老样子、工作区盖用户、工作区没写时用户的照用、坏值退回用户）；**应用层 7 条**（工作区的字号生效、**用户的设置文件没有被改**、工作区没写字号时用户的照用、坏值说明并退回、还不认的设置被点名、**工作区定住时改字号改不动且明说**、**工作区让位后字号回到用户的**）。

已知边界（本版本内不做，写在 §7 结转里）：**工作区的设置只有字号这一项**（别的设置名还不认）；**用户设置文件与工作区文件的名字不一样**（`fontSize` 与 `editor.fontSize`），没有统一成一个命名空间；**工作区不能改用户的设置**，反过来也一样；**设置面板里那一行还是用户的字号**（面板改的是用户的字号，工作区说了算时明说用不上）。

### DF-0906 会话恢复（已实现）

编辑器关掉再开，**上次的标签与分屏不在了**——这是个从 V0.4.0 起每一版都写进结转的事。空窗口不是「干净」，是**人得把昨天摆好的东西再摆一遍**。这一项让编辑器记住上次的**窗口形状**：

- **哪些文件开着**（按标签条的顺序）；
- **分成几栏、每栏有哪些标签、哪一栏是当前栏**（分屏视图的布局）；
- **当前栏里哪个标签在前**（人最后在看的那份文件）；
- **工作区文件**（`.code-workspace` 打开着的时候，下次还是这个工作区，不是一个空窗口）。

**不恢复**的是「文件里面的位置」：滚动到第几行、光标停在哪一列——那是下一层的事，写进 §7 结转。这一项只把**窗口的形状**摆回去。

验收标准：

- **启动时恢复**：不带文件参数启动时，编辑器读会话文件，按上次的形状把标签与分屏摆回来。
- **命令行说的算**：给了文件参数就**不恢复会话**——人指名要开那个文件，编辑器不该再塞一堆别的文件进来。
- **会话文件是 JSON**，放在用户目录（`%APPDATA%\CodeWeaver\session.json`），形状是 `{ "workspace": …, "files": […], "columns": [{ "tabs": […], "front": n }], "active": n }`；`files` 的是**绝对路径**（工作区与不在工作目录里的文件都要能找回来）。
- **保存时机是「布局一变就写」**：打开文件、关掉标签、分屏、切标签之后立刻写一次——窗口是被人合上的还是崩掉的，下次都还认得上次的样子；不在退出时才写（崩溃就什么都没了）。
- **写不进去要明说**：状态栏说哪一步写不进去，**但不拦人**（一个写不了的会话文件不该让编辑器不能用）。
- **读不出来要明说**：
  - 文件坏了（不是 JSON、`files` 不是数组、`columns` 里的下标越界）→ 说清楚是哪一步，能用的部分照用；
  - 会话里点名的文件**在磁盘上没了** → 跳过它，并**说名字**；
  - 一个都恢复不了时就是平常的空窗口，并且说一句「上次没有开着的文件」。
- **组件拆分**：会话文件的形状与读写放在新组件 `crates/platform/src/session.rs`（**纯计算**，不认识窗口、不认识 `NativeApplication`）；「按列摆标签」的规则放在 `crates/platform/src/groups.rs`（`Groups::from_columns`，纯状态）；应用层只负责把「哪些文件」变成「打开哪些标签」。
- **测试不碰用户的真文件**：会话路径**默认是空的**（`None`）——`NativeApplication::new(None)` 既不读也不写会话；真实的路径由启动入口（`crates/app/src/main.rs`）显式设置。这样单元测试不会因为跑测试的人自己开着什么文件而变红。
- 单测覆盖：形状解析（正常、坏 JSON、`files` 不是数组、`columns` 下标越界、`front` 越界、空会话）、写读往返、`Groups::from_columns` 的摆法；应用层覆盖：恢复时真的打开了文件与分屏、`session()` 把布局说回来、写失败时明说、没有会话路径时**一个字节都不写**。

**2026-11-27 收口**：形状与读写落在新组件 `crates/platform/src/session.rs`（13 个单测）；按列摆标签是 `crates/platform/src/groups.rs` 的 `Groups::from_columns`（4 个单测）；应用层在 `crates/platform/src/lib.rs`（7 个测试）。几处做法写下来：

- **恢复只摆形状，不装内容**：先按会话打开工作区（如果上次开着），再把文件一个个开成标签；`drop_the_empty_start()` 把「编辑器出生时那个空标签」拿掉——不拿掉的话，它会坐在所有恢复文件的前面。
- **空标签不进会话**：没有文件名的 buffer 找不回来（没有文件可开），`session()` 把它留在外面，**列里的下标跟着重排**，不然恢复之后指向的是别人的标签。
- **`front` 与 `active` 越界不炸**：解析时 `front` 越界改成第一个并说一句；`from_columns` 里同理；`active` 越界改成第一栏。**一个坏数字不该让编辑器起不来**。
- **切换标签的提前返回加了一个条件**：`activate_tab` 原来「这一栏已经是当前栏、这个标签已经在前面」就直接返回；恢复时 `TabBar` 的当前标签还是最后一个打开的，而会话说的是另一个——所以提前返回的条件里加了 **`tabs.active_index() == Some(index)`**，否则恢复之后**画的是 A、标签条却亮着 B**。
- **启动入口的两条路**：不带文件参数 → `resume_the_session()`（读用户目录的会话并摆回去，顺带把会话路径设上）；带了文件参数 → `record_the_session()`（**不恢复**，但把这次的窗口记下来，下次不带参数就回到它）。会话路径**默认不设**，所以单元测试既不读也不写用户的真文件。

### DF-0907 工作区的根可以增删（已实现）

工作区文件里的 `folders` 段**从 DF-0901 起就只能整体打开**：能打开一个工作区，却**不能把文件夹加进去、也不能拿掉一个**。VS Code 的工作区是可以改的——「把文件夹添加到工作区」「从工作区中移除文件夹」是它工作区视图里的两条命令。工程模型少这一层，**一个工作区就成了一次性的**。

验收标准：

- **能把文件夹加进工作区**：命令 `workspace.addFolder` 问路径，回车就加进去——**文件树多一个根**，**工作区文件被写回去**（文件夹那一行真的多了一行）。
- **能把文件夹从工作区拿掉**：命令 `workspace.removeFolder` **把工作区的根列出来**让人挑（一个工作区不止一个文件夹时说「拿掉哪个」是没法回答的），回车就拿掉——文件树少一个根，工作区文件被写回去。
- **路径怎么给**：**相对工作区文件自己所在的目录**（和读工作区文件时一样），或者**绝对路径**。
- **文件夹不在磁盘上 → 明说，不加进去**（一个不在的根进了工作区，树里那一行永远是空的）。
- **已经在工作区里的文件夹不加第二遍** → 明说。
- **没有工作区开着时** → 明说「还没有工作区，先打开一个工作区文件」，不开盒子。
- **写回文件失败要明说**（「加进来了，但工作区文件写不进去：…」），**但不拦人**——树已经是新的了。
- **组件拆分**：根的增删是**纯计算**（在 `crates/platform/src/workspace_file.rs` 里），挑哪个根的盒子是**纯状态**（新组件 `crates/platform/src/workspace_box.rs`，不认识窗口）。

实现落点：

- **`crates/platform/src/workspace_file.rs`**（纯计算，**20 个单测**）：
  - `Workspace::add_root(&mut self, path: &str) -> Result<String, String>`：把路径解成磁盘上的路径（**相对工作区文件自己所在的目录**，绝对路径照旧）；**文件夹不在磁盘上 → Err**（「… 不在了」）；**已经在工作区里 → Err**（「… 已经在工作区里了」）；成功则 `push` 一个 `Root{name, path, there:true}` 并**返回名字**。
  - `Workspace::remove_root(&mut self, path: &Path) -> Result<String, String>`：**不在工作区里 → Err**（「这个文件夹不在工作区里」）；成功则移除并**返回它的名字**。**磁盘上的东西一个字都不动**——拿掉的只是「工作区不再点名它」。
  - `root_name(path)`：**根的名字就是文件夹自己的名字**（取路径的最后一段）。
  - **`same_folder(one, other)`（私有）**：**比的是磁盘上的真实文件夹**，不是写法的字符串。理由写在代码的注释里：文件里的路径是**人怎么写就怎么存**的，同一个文件夹可以写成 `editor` / `./editor` / 全路径——照字符串比会把**同一个文件夹当成两个**加进去。判据是 `canonicalize()`。
- **新组件 `crates/platform/src/workspace_box.rs`（6 个单测）**：挑哪个根的盒子——**只有状态，没有窗口**，不认识 `NativeApplication`。
  - `RootItem{name, path}`——**面板上看到的一行**；`RootBox{roots, selected}`——**根的列表与挑的是哪一个**。
  - `new(roots)` / `roots()` / `selected()` / `selected_root()`：`selected_root()` 在**一个根都没有**时是 `None`（没有东西可挑）。
  - `select_next()` / `select_previous()`：**到头即停，不循环**——上下键在列表的尽头就**停在那儿**，不跳回另一头。
- **`crates/platform/src/commands.rs`**：
  - 新增 `When::HasWorkspace`（**新的一种启用条件**）：这条命令**要工作区开着才准用**；`Context` 多一个 `has_workspace` 字段，`developer_lines()` 里显示「要工作区」。
  - 两条新命令：`workspace.addFolder`（「把文件夹加进工作区」，`Ctrl+Shift+A`）与 `workspace.removeFolder`（「把文件夹拿出工作区」，`Ctrl+Shift+R`）。**键位经检查与命令表里其余 20 多条命令、以及代码里硬编码的 ctrl+shift 组合都不撞**（命令表有规矩：每条命令都要有键，且**不能有两个命令抢同一个键**）。
- **`crates/platform/src/lib.rs`**：
  - 应用状态多两个字段：**`add_folder_box: Option<RenameBox>`**（问路径）与 **`remove_root_box: Option<RootBox>`**（挑根）。
  - `open_the_add_folder_box()`：**没有工作区 → 明说「还没有工作区，先打开一个工作区文件」**，**不开盒子**；开盒子前**把键盘让出来**（`git = None; search = None`），盒子开着的时候所有键都归它。
  - `open_the_remove_root_box()`：**一个根都没有 → 明说**；否则把根列进 `RootBox`。
  - `add_a_folder_to_the_workspace(path)`：调 `add_root`；**失败时盒子保持打开**（方便改路径），成功才关盒子；**先改内存里的工作区并重建树，再写文件**——**写失败只明说**（「加进来了，但工作区文件写不进去：…」），**不拦人**（树已经是新的了）。
  - `remove_a_folder_from_the_workspace(path)`：调 `remove_root`，然后同样重建树、写回文件。
  - `rebuild_the_tree_of_the_workspace()`：**按工作区的根重建多根的树**（`FileForest::many`）——**根变了，树就得跟着变**。
  - `write_the_workspace_back()`：把当前的根写回工作区文件（复用 DF-0901 的写回）。
  - `handle_workspace_box_key()`：**两个盒子共用一个入口**（按 `handle_prompt_key` 之后插进按键路由，盒子开着时**吃掉所有键**）。
  - `a_modal_is_open()`：**两个新盒子都算模态**——不能同时开两个模态。
  - `run_named_command()`：**`workspace.addFolder` / `workspace.removeFolder`** 两条路由；禁用时（没有工作区）明说「还没有工作区，先打开一个工作区文件」。
  - 状态栏右边的工作区段：`· 工作区 {name} · {N} 个文件夹`。
  - **渲染接线（关键）**：`Chrome` 多两个字段 **`add_folder`** 与 **`remove_root`**；`add_folder` 接进既有的 `push_rename_box` 链；新增 **`push_root_box()`** + `root_box_rect()` + `ROOT_ROW_HEIGHT`（22.0）——在正文左上角画「拿掉哪个文件夹？」的列表，**挑中的那一行背后有自己的一块颜色**（`rgb(0.18,0.30,0.52)`）。**这一段是照着上一轮「问 git 的那只盒子根本没画」的教训补的**：按键处理与渲染接线**两处都要接上**，否则用户是「对着空气打字」。
  - **`RenameBox::message` 的标题要短**：用「文件夹路径」，**长规则放状态栏**——标题长了会把输入框的宽度挤掉。
- 单测（**+15**：workspace_box 6 + workspace_file 4 + 应用层 5）：
  - `workspace_box.rs` **6 条**：默认挑第一个、挑下一个、挑上一个、**到头就是尽头**、只有一个根时不动、**一个根都没有时挑不到**。
  - `workspace_file.rs` **4 条**（本轮新增）：`a_folder_can_be_added_to_the_workspace`、`a_folder_that_is_not_there_is_not_added`、`a_folder_that_is_already_there_is_not_added_again`、`a_folder_can_be_taken_out_of_the_workspace`。
  - 应用层 **5 条**：加进去之后**树多一行**且**文件多一行**且状态栏说得对；**文件夹不在磁盘上 → 明说「不在了」**、文件仍是 2 项、**盒子保持打开**；挑第二个根拿掉 → 那个根不见了、文件剩 1 项；**没有工作区 → 明说、不开盒子**；状态栏写着「2 个文件夹」。
- 窗口脚本 **`editor/tools/workspace-roots-check.ps1`**（本轮新写，7 项检查，**只做了静态校验，没有运行**：运行会抢桌面）：加文件夹时**盒子出现** → 写 `gamma` 回车 → **树多一行** → **文件多一行**（在那个根下面） → **磁盘上的工作区文件真的含 `gamma`** → `Ctrl+Shift+R` **挑根的列表出现** → 回车拿掉后**树少一行** → **磁盘文件不再含 `alpha`**。沿用 `git-branch-check.ps1` 的 `Send-Chord` / `Send-Key` / `Send-Text` / `Save-Window` / `Count-Ink` 范式。

已知边界（本版本内不做，写在 §7 结转里）：**加进来的文件夹只有路径**（没有像 VS Code 那样挑一个对话框，路径是敲进来的）；**拿掉文件夹只改工作区文件，不删磁盘上的东西**（也不问）；**工作区的根不能排序**（根的顺序就是文件里的顺序）。

### DF-0908 工作区里的符号（全局符号搜索）（已实现）

工作区能搜**文字**（DF-0902），却搜不了**符号**——「这个函数在哪定义的」「这个类型叫什么」只能一个文件夹一个文件夹地翻。VS Code 的 `Ctrl+Shift+O` 就是一个**符号列表**：写几个字，列表里只剩名字像它的那些，回车跳到定义的那一行。工程模型的这一层少了它，「工程」就只是一堆**文件**，不是一堆**东西**。

这一项给工作区建一个**符号索引**：扫过每个根里的源文件，把**定义**（不是调用）抽出来——函数、方法、类、结构体、枚举、trait、模块、类型、常量、宏——**按名字找得到**，**回车能跳到定义的那一行**。

验收标准：

- **有命令能打开符号面板**：命令 `workspace.gotoSymbol`（`Ctrl+Shift+O`），面板浮在正文上方。
- **列的是工作区所有根里的符号**：工作区开着时是它点名的**每一个**文件夹；没有工作区时是当前文件所在的那个工程（与 DF-0902 的「往哪找」同一套口径）。
- **符号是「定义」，不是「调用」**：同一个名字被调用一百次，列表里只有一处——**那一处是它被定义的地方**。
- **写名字过滤**：写几个字，列表里只剩名字含它的（**不区分大小写**）；**名字开头就含它的排在前面**，其余按找到的顺序。
- **回车跳到定义处**：打开那个文件，光标落在符号**那一行**。
- **找不到要说清楚**：「没有找到叫 X 的符号」，不是「面板里什么都没有」。
- **没有工作区也没有文件 → 明说**（「没有打开的文件，不知道在哪儿找」），不开面板。
- **大工程不能卡死**：扫描跑在**后台线程**上（窗口不冻）；文件太多时**只扫一部分并明说**（上限是多少就说多少）。
- **组件拆分**：**抽符号是纯计算**（`crates/syntax/src/symbols.rs`）；**建索引是纯计算**（`crates/workspace/src/index.rs`）；**面板是纯状态**（`crates/platform/src/symbol_panel.rs`）；**画它的函数在渲染层接上**。
- **语言范围写清楚**：这一轮抽的是 **Rust、Python、JavaScript/TypeScript、Go**；**C/C++ 与 JSON 这一轮不抽**（C 的函数定义套了好几层声明符，抽错了比不抽更坏）。

实现落点：

- **`crates/syntax/src/symbols.rs`（新组件，纯计算，13 个单测）**：
  - `SymbolKind`——符号的种类（函数 / 方法 / 类 / 结构体 / 枚举 / 枚举成员 / 接口 / trait / 模块 / 类型 / 常量 / 变量 / 宏）。`from_capture(name)` 把查询的捕获名翻译成种类，`name()` 给出**中文的说法**（「函数」「方法」「结构体」…）。
  - `Symbol{name, kind, line, column}`——**一个符号**：名字、种类、在第几行第几列（**行从一开始，列从零开始**）。
  - `SymbolScanner`——**一个语言的抽符号器**：**语法树与查询只建一次**，一个文件一个文件地抽（不是每个文件重建一遍）。
  - `symbols_of_text(language, text)`——抽一段文字里的符号（单测用这个）。
  - **查询文件** `crates/syntax/queries/*_tags.scm`（`rust_tags` / `python_tags` / `javascript_tags` / `typescript_tags` / `go_tags`）：每种语言一份，**只写定义**——`(function_item)`、`(struct_item)`、`(class_definition)`、`(function_declaration)`、`(type_spec)` …。**TypeScript 的查询与 JavaScript 的合在一起**（与高亮的查询同一个路子）。
  - **名字是从 `name` 字段读的**，不是从捕获里读的：查询捕获的是**整个定义**，种类才分得出「这是定义，不是调用」。
  - **方法与局部变量的判据**：**看祖先**——函数在 `impl_item`（Rust）、`trait_item`（Rust）或 `class_definition`（Python）里面就是**方法**；东西在函数里面就是**局部的**，不进索引（否则列表会被局部变量淹掉）。
- **`crates/workspace/src/index.rs`（新组件，纯计算，11 个单测）**：
  - `SymbolEntry{path, name, kind, line, column}`——**索引里的一条**：符号加上它在哪个文件。
  - `SymbolIndex{entries, files, skipped, truncated}`——**整个索引**：有多少符号、看了多少文件、跳过多少、是不是被上限截断。
  - `SymbolIndex::matching(needle)`——**名字含这个文字的符号的位置**（**不区分大小写**；**开头就含的排前面**）；返回的是**位置**，不是借用——面板拿着它不会把索引锁住。
  - `index_in(roots, options)`——**在一组根里建索引**：走文件夹（跳过 `target`、`node_modules` 这些）、跳过太大与不是源文件的、**同一个文件只算一次**（两个根套在一起时）。
  - 上限：`MAX_FILES`（5000）、`MAX_SYMBOLS`（50000）、单文件 `MAX_FILE_BYTES`（1 MB，与高亮器的上限一样）与 `MAX_FILE_LINES`（50000）。**被上限截断时 `truncated` 为真**，面板会**明说**。
- **`crates/platform/src/symbol_panel.rs`（新组件，纯状态 + 绘制，8 个单测）**：
  - `SymbolPanel`——**输入框 + 列表 + 后台扫描 + 过滤**：输入框是现成的 `RenameBox`；扫描在**自己的线程**上跑，答案用通道收回来（与查找面板是同一个套路）。
  - `SymbolCommand`——面板回给窗口的三种结果：什么也没发生 / 关掉 / **打开这个符号**。
  - 过滤是**在内存里**做的（索引已经建好了，改一个字不用重扫）；状态栏**跟着过滤走**（「找到 3 个叫 X 的符号」／「没有找到叫 X 的符号」）。
  - `place_of(entry)`——**地方相对它自己那个根说**（与 DF-0902 同一套口径）。
- **`crates/platform/src/commands.rs`**：新命令 `workspace.gotoSymbol`（「在工作区里找符号」，`Ctrl+Shift+O`）。**键位经检查与命令表里其余 30 多条命令、以及代码里硬编码的 ctrl+shift 组合都不撞**。
- **`crates/platform/src/lib.rs`**：
  - 应用状态多一个字段 **`symbol_panel: Option<SymbolPanel>`**；`a_modal_is_open()` 里也算它（**不能同时开两个模态**）。
  - `handle_symbol_panel_key()`：**面板开着时吃掉所有键**（插在查找面板之后、命令框与终端之前）；面板没开时 **Ctrl+Shift+O** 打开它。
  - `open_symbol_panel()`：**没有工作区也没有文件 → 明说**（「没有打开的文件，不知道在哪儿找」），**不开面板**；根多于一个时状态栏**说在几个文件夹里找**。
  - `open_symbol_entry()`：打开那个文件，**光标落在符号那一行**，并把那一行**滚进画面**（不在屏幕上的地方不算打开）。
  - `pump_symbol_panel()`：索引是在**线程上**建的，窗口要**醒过来**去收答案（与查找面板是同一个套路）。
  - **渲染接线（关键）**：`Chrome` 多一个字段 **`symbol_panel`**；`symbol_panel::draw_panel()` 在正文左上角画出**输入行 + 符号列表**（选中行背后有自己的一块颜色 `rgb(0.18,0.30,0.52)`，行高 22）。
- 单测（**+39**：syntax 13 + workspace 11 + platform 8 + 应用层 7）：
  - `syntax/src/symbols.rs` **13 条**：每种语言的查询**都写得对**（查询写坏了，编译期就报错）、Rust 的定义（函数 / 结构体 / 枚举 / 枚举成员 / trait / 模块 / 类型 / 常量 / 宏）、**impl 里的函数是方法**、**调用不是定义**、行号与列号对、Python 的类与方法、**类里的方法也是方法**、JavaScript 的定义与顶层的变量、**函数里的变量不进索引**、TypeScript 的接口 / 类型 / 枚举、Go 的函数 / 方法 / 类型 / 常量、**没有查询的语言没有符号**（JSON 与 C）。
  - `workspace/src/index.rs` **11 条**：文件里的符号进索引、符号在第几行、**不是源文件的被跳过**、**每个根的符号都进来**、**两个根里的同一个文件只算一次**、**文件太多会截断**、**符号太多会截断**、名字含这文字的找得到、**大小写不算**、**开头就含的排前面**、空文字匹配全部。
  - `platform/src/symbol_panel.rs` **8 条**：面板一开就是在建索引、**项目的符号都在面板里**、**写名字过滤**、上下键挑符号、回车返回那个符号、Esc 关掉、**找不到时明说**、**说清找到了几个符号**。
  - 应用层 **7 条**：`Ctrl+Shift+O` 打开面板、**命令也能打开**、面板吃掉按键、Esc 关掉、**没有文件时明说且不开面板**、**回车跳到定义的那一行**、**工作区每个根的符号都在里面**。

已知边界（本版本内不做，写在 §7 结转里）：**索引不跟着文件变**（文件改了，符号还是旧的，得重新打开面板）；**C/C++ 与 JSON 不抽符号**；**变量只有顶层的进索引**；**搜索是子串，不是模糊匹配**；**索引不落盘**（关掉就没了）。

## 4. 未开发功能拆分

### 仍留在 V0.9.0 后面的

- 会话恢复**只恢复形状**：滚动位置、光标、撤销历史还没记（见 §7）。
- **符号索引还不跟着文件变**（DF-0908 做了第一版）：文件改了，索引里的符号还是旧的，得重新打开面板；索引也不落盘。

### V0.10.0：扩展生态（VS Code 的护城河）

- 扩展宿主：扩展是 Node/TypeScript 的程序，跑在已有的 Node 运行时里（`codeweaver-hermes-lab` 那一套）。
- 扩展 API 的第一版：命令、菜单、侧边栏视图、文件读写、编辑器访问。
- 扩展的安装与清单。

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

## 6. V0.9.0 验收命令与结果

### 6.1 命令

```powershell
# 编辑器
cargo build --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml -p codeweaver-editor
cargo test  --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace
cargo clippy --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --all-targets

# 单元级证据：git 模块的检查要在工作区之外跑（低完整性进程起不了 git）
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\git-unit-check.ps1

# 真适配器的检查也要在工作区之外跑（低完整性进程起不了 python.exe）。
# 这个脚本不碰桌面：不起窗口、不抢焦点、不动指针，所以本地就能跑。
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\dap-real-check.ps1

# 运行时与控制台（版本号跟着文档号走，两边都要对）
cd D:\github\DocuFlowAI\codeweaver-hermes-lab; npm test
cd D:\github\DocuFlowAI\codeweaver-workspace; npm run build

# 窗口级验收（会抢桌面、抢焦点、注入按键，留到统一回归那一轮跑）
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\git-branch-check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File D:\github\DocuFlowAI\editor\tools\workspace-roots-check.ps1
```

### 6.2 实测结果

**2026-11-27（V0.9.0 第一轮：工作区文件 DF-0901）**

| 检查 | 命令 | 结果 |
|---|---|---|
| 编辑器全量单元测试 | `cargo test --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --no-fail-fast` | **781 项全过，0 失败**（本轮 +34：workspace 7 + platform 27：workspace_file 16 + 应用层 10 + 文件记号 1） |
| 编辑器静态检查 | `cargo clippy --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --all-targets` | **0 告警**，exit 0 |
| 编辑器构建 | `cargo build --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml -p codeweaver-editor` | **成功**，`editor/Cargo.toml` 版本 = `0.9.0` |
| git 模块单元检查（工作区之外跑） | `powershell -NoProfile -ExecutionPolicy Bypass -File editor\tools\git-unit-check.ps1` | **12 项全过，0 失败** |
| 运行时测试 | `cd codeweaver-hermes-lab; npm test` | **689 项，688 过 / 1 跳过 / 0 失败**，exit 0 |
| 控制台构建 | `cd codeweaver-workspace; npm run build` | **成功**（`tsc && vite build`） |
| 窗口级验收 | `editor\tools\workspace-check.ps1`（本轮新写） | **未跑**：脚本会抢桌面。本轮只做了静态解析校验：**0 解析错误、无 BOM、无非 ASCII 字节** |

本轮把**产品版本从 `0.8.0` 抬到了 `0.9.0`**：`editor/Cargo.toml`（`Cargo.lock` 由 cargo 自己更新）、`codeweaver-hermes-lab/package.json` 与它的 `package-lock.json`、`codeweaver-workspace/package.json` 与它的 `package-lock.json`、`src-tauri/tauri.conf.json`。顺手把 `src-tauri/Cargo.toml` 里那个**一直停在 `0.6.0`** 的 crate 版本也同步了（它的 `Cargo.lock` 条目一起改）——`AGENTS.md` 说「跨子项目不得出现不同产品版本」。**ACP 的协议版本仍是 1**（`PROTOCOL_VERSION` / `ACP_PROTOCOL_VERSION`）：那是协议版本，跟着协议走，不跟着产品版本走。

本轮修掉的两个真问题：

- **字段重名**：新加的「打开着的工作区」本来也叫 `workspace`，而那个名字**已经被文件服务占着**（`codeweaver_workspace::Workspace`，负责读写文档）。两个是不同东西，却撞了名——编译直接报 `field workspace is already declared`。新的那个改叫 **`open_workspace`**。
- **借用撞车**：侧边栏的标题要问「有没有工作区」，而画窗口的那一段**先把渲染器借走了**（`self.renderer.as_mut()` 是对整个 `self` 的可变借用）。标题只能在**借渲染器之前**算好——和旁边那些「在借渲染器之前读好」的值（状态栏、任务面板、断点）是同一套路。

**2026-11-27（V0.9.0 第二轮：全局搜索覆盖所有根 DF-0902）**

| 检查 | 命令 | 结果 |
|---|---|---|
| 编辑器全量单元测试 | `cargo test --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --no-fail-fast` | **790 项全过，0 失败**（本轮 +9：workspace 4 + platform 5） |
| 编辑器静态检查 | `cargo clippy --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --all-targets` | **0 告警**，exit 0 |
| 编辑器构建 | `cargo build --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml -p codeweaver-editor` | **成功**，版本仍是 `0.9.0` |
| git 模块单元检查（工作区之外跑） | `powershell -NoProfile -ExecutionPolicy Bypass -File editor\tools\git-unit-check.ps1` | **12 项全过，0 失败** |
| 运行时测试 | `cd codeweaver-hermes-lab; npm test` | **689 项，688 过 / 1 跳过 / 0 失败**，exit 0 |
| 控制台构建 | `cd codeweaver-workspace; npm run build` | **成功**（`tsc && vite build`） |
| 窗口级验收 | `editor\tools\search-roots-check.ps1`（本轮新写） | **未跑**：脚本会抢桌面。本轮只做了静态解析校验：**0 解析错误、无 BOM、无非 ASCII 字节** |

本轮踩到的一个坑，写在这里是为了下一个人别再踩：**「同一个地方只算一次」不能只按文件记**。头一版按 `PathBuf` 去重，结果**同一个文件里两行都有那个词时，第二行被吞了**——而那明明是两处地方。判据是「**文件 + 行**」：两个根套在一起时，那个文件的**同一行**只出现一次，同一个文件的**不同行**是不同的地方。头一版的两个既有用例（「处数有上限」「找整词」）当场变红——**它们本来就是对的，是新代码错了**。

**2026-11-27（V0.9.0 第三轮：真调试适配器 debugpy DF-0903）**

| 检查 | 命令 | 结果 |
|---|---|---|
| 编辑器全量单元测试 | `cargo test --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --no-fail-fast` | **807 项全过，0 失败**（本轮 +17：dap 14 + dap 集成 2 + platform 集成 1） |
| 编辑器静态检查 | `cargo clippy --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --all-targets` | **0 告警**，exit 0 |
| 编辑器构建 | `cargo build --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml -p codeweaver-editor` | **成功**，版本仍是 `0.9.0` |
| git 模块单元检查（工作区之外跑） | `powershell -NoProfile -ExecutionPolicy Bypass -File editor\tools\git-unit-check.ps1` | **12 项全过，0 失败** |
| **真适配器检查（debugpy，工作区之外跑）** | `powershell -NoProfile -ExecutionPolicy Bypass -File editor\tools\dap-real-check.ps1` | **1 项全过，0 失败**（2.23 秒）：对着 **debugpy 1.8.22** 跑通**握手 → 断点 → 停住 → 栈帧 → 变量（`total = 42`）→ 继续 → 退出（退出码 0）** |
| 运行时测试 | `cd codeweaver-hermes-lab; npm test` | **689 项，688 过 / 1 跳过 / 0 失败**，exit 0 |
| 控制台构建 | `cd codeweaver-workspace; npm run build` | **成功**（`tsc && vite build`） |
| 窗口级验收 | 本轮**不涉及窗口**（改的是协议与会话的层） | **无**：本轮没有新的窗口级脚本；旧的那些仍然待跑 |

**这一轮是第一次有「真实运行时通过」的证据**（调试这一块）。以前调试的证据全是「对着假适配器通过」——那是**契约**，不是**运行**。本轮两者的关系写在 §6.2 的下一段里。

本轮记下来的两件事，是为了下一个人别再踩：

- **假适配器证明不了真适配器**。仓库里的 `fake-dap-adapter.rs` 是**跟客户端同一只手写的**：它按客户端以为的协议回答，所以它跟客户端**永远**一致。本轮对着 debugpy 一跑，就跑出两个假适配器**永远**暴露不出来的真问题（**握手的顺序**与 **`source.path` 的形态**）。**「对着假适配器全绿」不是「对着真适配器能用」的证据。**
- **协议文档上的顺序不一定是适配器要的顺序**。debugpy **要知道了程序怎么起，才肯说它准备好了**——它要先看 launch 的参数，才知道这个会话是什么形状。所以真正的顺序是 VS Code 的那个：`initialize` → `launch` → （`initialized`）→ `setBreakpoints` → `configurationDone`。仓库原来的客户端在**等一个永远不会来的事件**（对着 debugpy 是死锁）。**对标成熟实现（VS Code 的 `debugSession.ts`）比照着协议文档猜要靠得住。**

本轮的验收脚本 `tools/dap-real-check.ps1` 与 git 那个是**同一个套路**：测试二进制在仓库里构建（**低完整性**），**复制到 `%LOCALAPPDATA%\CodeWeaver\check` 再跑**（普通完整性），普通完整性的进程才起得了普通完整性的 `python.exe`。脚本**不碰桌面**（不起窗口、不抢焦点、不动指针），所以**本地就能跑**——这跟那些必须留到统一回归的窗口级脚本不一样。Python 与 debugpy 装在**仓库之外**的虚拟环境 `%LOCALAPPDATA%\CodeWeaver\check\debugpy-venv` 里，**不污染用户自己的 Python**。脚本把**输出与报告**留在 `editor\.dev-logs\dap-real-check.{log,json}`。

**2026-11-27（V0.9.0 第四轮：Git 分支与远端 DF-0904）**

| 检查 | 命令 | 结果 |
|---|---|---|
| 编辑器全量单元测试 | `cargo test --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --message-format=short` | **826 项全过，0 失败**（本轮 +19：git.rs 11（4 条纯解析 + 7 条真 git）+ 应用层 8） |
| 编辑器静态检查 | `cargo clippy --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --all-targets` | **0 告警**，exit 0 |
| 编辑器构建 | `cargo build --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace` | **成功**，版本仍是 `0.9.0` |
| git 模块单元检查（工作区之外跑） | `powershell -NoProfile -ExecutionPolicy Bypass -File editor\tools\git-unit-check.ps1` | **31 项全过，0 失败**（上一轮 12 项 + 本轮 19 项：git.rs 11 + 应用层 8） |
| 运行时测试 | `cd codeweaver-hermes-lab; npm test` | **689 项，688 过 / 1 跳过 / 0 失败**，exit 0 |
| 控制台构建 | `cd codeweaver-workspace; npm run build` | **成功**（`tsc && vite build`） |
| 窗口级验收 | `editor\tools\git-branch-check.ps1`（本轮新写） | **未跑**：脚本会抢桌面。本轮只做了静态解析校验：**0 解析错误、无 BOM、无非 ASCII 字节** |

本轮修掉的四个真问题：

- **命令表的键位不能空**。命令表里每条命令都必须有键（`every_command_of_the_editor_has_a_key`），而且**不能有两个命令抢同一个键**。新加的四条命令第一版键位写的是空字符串，`command(...)` 直接 panic——**一整片应用层测试跟着变红**（命令表是在构造应用时就建的）。最后定在 `Ctrl+Alt+B/F/U/P`：**与面板里那四个字母一一对应**，也不撞任何已有的键。
- **`git pull` 不会自己知道该合并哪个**。分支还没跟着远端时，`git pull --ff-only` 只会说「不知道该合并哪个」——**这句话在编辑器里等于没做事**。改成**把远端与分支说清楚**（`git pull --ff-only <远端> <分支>`）之后，快进就快进、快进不了就明说。
- **问 git 的那只盒子根本没画**。`GitBox`（新分支的名字、推送的确认）**处理了按键，却没有被画出来**——按 `N` 会「对着空气打字」。渲染层（`Chrome`）多了一个 `git_box`，盒子现在跟别的盒子一样浮在面板上。
- **远端上的分支不能直接切**。`git switch origin/main` 会说「那是个远端的分支」，而退回的 `git checkout origin/main` 更糟：它把仓库丢进 **detached HEAD**——**程序在一个谁也不是的地方**（状态栏会写「分支 HEAD」）。改成 VS Code 的做法：**建一个跟着它的本地分支**（`origin/main` → `main`）再切过去。

本轮记下来的两件事，是为了下一个人别再踩：

- **读 git 说的话要看全 refname**。`git branch -a --format=%(refname:short)` 会把远端的 `refs/remotes/origin/HEAD` 缩成 `origin`——**看着像一个本地分支**。用全 refname（`refs/heads/` 是本地、`refs/remotes/` 是远端）才分得清；`refs/remotes/*/HEAD` 是远端的指针，**跳过**。
- **「解析」与「问 git」要分开**。`parse_branches` / `parse_remotes` 是**纯计算**，单测**不需要 git**，在仓库里就能跑；真 git 的那几条才需要把测试二进制搬出工作区（低完整性起不了 `git.exe`）。这样分开的另一个好处：**单测不用 git 也能在别人的机器上跑**。

**2026-11-27（V0.9.0 第五轮：工作区里的设置生效 DF-0905）**

| 检查 | 命令 | 结果 |
|---|---|---|
| 编辑器全量单元测试 | `cargo test --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --message-format=short` | **841 项全过，0 失败**（本轮 +15：workspace_settings 8 + 应用层 7） |
| 编辑器静态检查 | `cargo clippy --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --all-targets` | **0 告警**，exit 0 |
| 编辑器构建 | `cargo build --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace` | **成功**，版本仍是 `0.9.0` |
| git 模块单元检查（工作区之外跑） | `powershell -NoProfile -ExecutionPolicy Bypass -File editor\tools\git-unit-check.ps1` | **31 项全过，0 失败**（与上一轮同：这一轮没有动 git） |
| 运行时测试 | `cd codeweaver-hermes-lab; npm test` | **689 项，688 过 / 1 跳过 / 0 失败**，exit 0 |
| 控制台构建 | `cd codeweaver-workspace; npm run build` | **成功**（`tsc && vite build`） |
| 窗口级验收 | `editor\tools\workspace-check.ps1`（本轮**加了 2 项**：5 项 → 7 项） | **未跑**：脚本会抢桌面。本轮只做了静态解析校验：**0 解析错误、无 BOM、无非 ASCII 字节** |

这一轮定下来的那一条口径是文档里早就写着「下一步要定」的那条：**谁盖谁**。答案是 VS Code 的那个：**工作区盖用户**。理由也简单：用户设置文件是**给所有人、所有工程**的，工作区文件是**给这一个工程**的——后写的那个更具体，就该它说了算。

这一轮记下来的三件事，是为了下一个人别再踩：

- **「生效的字号」与「用户的字号」是两个东西**。工作区把字号定住时，**用户的字号仍是用户的字号**（它还在用户的文件里），只是**画出来的不是它**。编辑器因此多了一个字段 `user_zoom`（用户的）与一个 `settings_in_force`（现在生效的是什么、是谁说的）——**只有一个字号字段是不够的**：改字号命令若从「生效的字号」往上加，**用户的字号就会跟着工作区跑**（用户按一次 Ctrl+=，他文件里的字号就变成了工作区的字号）。
- **改不动的东西要明说**。工作区定了字号，用户在设置面板或用 `Ctrl+=` 改，**字号纹丝不动**——不说清楚，人会以为是自己没按对。现在状态栏明说「工作区把字号定成 125% 了，你的 110% 这里用不上」，状态栏右边也写着「（工作区定的）」。
- **窗口级脚本要自己定下用户的字号**。编辑器从 `APPDATA` 读用户的设置；脚本不改这个变量的话，**跑脚本的人自己的字号**决定脚本看到什么（他把字号调成 300%，「工作区定了 150%」的检查就反了）。`workspace-check.ps1` 现在把 `APPDATA` 指向**自己的文件夹**并写一份 `{"fontSize": 100}`——**检查要自己说了算**。

**2026-11-27（V0.9.0 第六轮：会话恢复 DF-0906）**

| 检查 | 命令 | 结果 |
|---|---|---|
| 编辑器全量单元测试 | `cargo test --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --no-fail-fast` | **869 项全过，0 失败**（本轮 +24：session 13 + groups 4 + 应用层 7） |
| 编辑器静态检查 | `cargo clippy --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --all-targets` | **0 告警**，exit 0 |
| 编辑器构建 | `cargo build --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml -p codeweaver-editor` | **成功**，版本仍是 `0.9.0` |
| 窗口级验收 | 本轮不涉及窗口（改的是启动与状态） | **无新增脚本**；会话恢复的窗口行为留给统一回归 |

这一轮记下来的三件事，是为了下一个人别再踩：

- **「出生时那个空标签」必须先拿掉**。编辑器不带文件启动时 `panes[0]` 是一个 `untitled`；恢复文件会把它留在标签条最前面——**恢复出来的窗口前面永远挂着一张白纸**。`drop_the_empty_start()` 只在「只有一个标签、没有文件、没有改动」时动手，别的窗口它不碰。
- **空标签不进会话，列的下标要跟着重排**。`session()` 跳过没有文件名的 buffer，但它**不能只跳过**：列里存的是标签在标签条里的位置，跳过之后后面全要往前挪。这一步错了，恢复出来的窗口会把 A 放成 B 的位置。
- **`activate_tab` 的提前返回骗人**。它原来只看「这一栏是当前栏、这个标签在前」，恢复时 `TabBar` 的当前标签是最后一个打开的，而会话说的是另一个——提前返回于是把「标签条亮着 B、正文画着 A」留了下来。条件里补了 `tabs.active_index() == Some(index)`，**状态的两份记录必须说同一件事**。

**2026-11-27（V0.9.0 第七轮：工作区的根可以增删 DF-0907）**

| 检查 | 命令 | 结果 |
|---|---|---|
| 编辑器全量单元测试 | `cargo test --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --message-format=short` | **880 项全过，0 失败**（本轮 +15：workspace_box 6 + workspace_file 4 + 应用层 5） |
| 编辑器静态检查 | `cargo clippy --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --all-targets` | **0 告警**，exit 0 |
| 编辑器构建 | `cargo build --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml -p codeweaver-platform` / `-p codeweaver-editor` | **成功**（5.28s / 5.30s），版本仍是 `0.9.0` |
| git 模块单元检查（工作区之外跑） | `powershell -NoProfile -ExecutionPolicy Bypass -File editor\tools\git-unit-check.ps1` | **31 项全过，0 失败**（与上一轮同：这一轮没有动 git） |
| 运行时测试 | `cd codeweaver-hermes-lab; npm test` | **689 项，688 过 / 1 跳过 / 0 失败**，exit 0 |
| 控制台构建 | `cd codeweaver-workspace; npm run build` | **成功**（`tsc && vite build`，built in 9.54s） |
| 窗口级验收 | `editor\tools\workspace-roots-check.ps1`（本轮新写，7 项） | **未跑**：脚本会抢桌面。本轮只做了静态解析校验：**0 解析错误、无 BOM、无非 ASCII 字节** |

这一轮记下来的三件事，是为了下一个人别再踩：

- **同一个文件夹可以有好几种写法**。工作区文件里的路径是**人怎么写就怎么存**的：`editor` / `./editor` / 全路径——**照字符串比会把同一个文件夹当成两个**加进去。判据是 `canonicalize()`：**比的是磁盘上的真实文件夹**，不是写法。头一版没有这一层，「已经在工作区里了」这条检查**对同一种写法是对的、换个写法就漏了**——这类 bug **不会让任何一个单测变红**（每个用例都只写了一种写法），只能靠**同一个文件夹的两种写法**去撞它。
- **写回失败不拦人，但要说清楚**。顺序是**先改内存里的工作区、重建树，再写文件**：写失败时**树已经是新的了**（人已经看见新文件夹了），这时候拦人是**拦一个已经发生的事**。所以只明说「加进来了，但工作区文件写不进去：…」。
- **命令表的键位不能空，也不能撞**。命令表有两条规矩：每条命令**都要有键**（空字符串会让 `command(...)` 直接 panic，一整片应用层测试跟着变红），**不能有两个命令抢同一个键**。新加的 `Ctrl+Shift+A` / `Ctrl+Shift+R` 与命令表里其余 20 多条命令、以及代码里硬编码的 ctrl+shift 组合都**逐个对过**，不撞。

**这一轮加了一个新的启用条件**：`When::HasWorkspace`。原来的条件是「总能用」与「有东西才准用」两三种，「要工作区开着才准用」是新的那一种——它让「**没有工作区时明说『还没有工作区，先打开一个工作区文件』**」这条验收标准**能被触发**（命令还在，禁用分支的说法也写清楚了）。

**2026-11-30（V0.9.0 第八轮：工作区里的符号 DF-0908）**

| 检查 | 命令 | 结果 |
|---|---|---|
| 编辑器全量单元测试 | `cargo test --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --message-format=short` | **919 项全过，0 失败**（本轮 +39：syntax 13 + workspace 11 + platform 8 + 应用层 7） |
| 编辑器静态检查 | `cargo clippy --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace --all-targets` | **0 告警**，exit 0 |
| 编辑器构建 | `cargo build --manifest-path D:\github\DocuFlowAI\editor\Cargo.toml --workspace` | **成功**（Finished dev profile in 12.80s），版本仍是 `0.9.0` |
| git 模块单元检查（工作区之外跑） | `powershell -NoProfile -ExecutionPolicy Bypass -File editor\tools\git-unit-check.ps1` | **31 项全过，0 失败**（与上一轮同：这一轮没有动 git） |
| 运行时测试 | `cd codeweaver-hermes-lab; npm test` | **689 项，688 过 / 1 跳过 / 0 失败**，exit 0 |
| 控制台构建 | `cd codeweaver-workspace; npm run build` | **成功**（`tsc && vite build`，built in 9.40s） |
| 窗口级验收 | `editor\tools\symbol-check.ps1`（本轮新写，5 项） | **未跑**：脚本会抢桌面。本轮只做了静态解析校验：**0 解析错误、无 BOM、无非 ASCII 字节** |

这一轮记下来的四件事，是为了下一个人别再踩：

- **抽符号不要自己写解析器**：编辑器**本来就在用 tree-sitter**（做高亮），符号要的是「**定义**」——`(function_item)`、`(class_definition)`、`(function_declaration)`、`(type_spec)`……**每种语言一份标签查询**就够了。**查询写错了不会静默**：节点名不对，**查询在编译期就报错**（`Query::new` 返回错），单测里一条 `every_query_of_the_symbols_can_be_built` 就把它兜住。
- **节点名与字段名要实测，不能照记忆写**。本轮先写了一个**一次性探针**（把五种语言的解析树打出来），才动手写查询：Rust 的 `struct_item` 名字是 `type_identifier` 而不是 `identifier`，Go 的 `method_declaration` 名字是 `field_identifier`，JavaScript 的 `method_definition` 名字也是 `property_identifier`——**照记忆写必错**。探针用完就删（它不该留在仓库里）。
- **捕获整个定义，不要捕获名字**。捕获名字的话，「这是个定义」与「这是个调用」**分不出来**（高亮的查询里两者是同一个捕获名 `@function`）。现在的做法是**捕获整个定义，名字从它的 `name` 字段读**：种类从捕获名来，名字从字段来。
- **方法与局部变量要看祖先**。Rust 的方法在 `impl_item` 里面（隔了两层），Python 的方法在 `class_definition` 里面；**函数里的变量是局部的**，不进索引——不然一个几千行的文件会把列表淹掉。

这一轮的**取舍**也写下来：**C/C++ 与 JSON 这一轮不抽符号**（C 的函数定义套了好几层声明符，抽错了比不抽更坏）；**索引是快照**（文件改了不会自动更新）；**搜索是子串不是模糊匹配**；**索引不落盘**。

### 6.3 环境约束（影响验收怎么跑）

沿用 V0.8.0 §6.3：工作区带 **Low 完整性标签**，在仓库里构建出的程序都以低完整性运行，低完整性进程起不了中等完整性的 `node.exe` 与 `git.exe`。因此窗口级脚本把编辑器复制到 `%LOCALAPPDATA%\CodeWeaver\check` 再运行，验收用的工程也放在工作区之外并带一张空的 `[workspace]` 表。

单元测试落文件要写进 **crate 自己的 `target/`**（`crates/platform/src/testing.rs` 的 `scratch()` / `scratch_dir()` / `scratch_project()`），不能写 `%TEMP%`。

### 6.4 待跑的验收

- V0.8.0、V0.7.0 与 V0.6.0 留下来的窗口级脚本都还没跑；本期补五个（`workspace-check.ps1` 7 项、`search-roots-check.ps1` 4 项、`git-branch-check.ps1` 13 项、`workspace-roots-check.ps1` 7 项、`symbol-check.ps1` 5 项），随统一回归一起跑。
- **`workspace-check.ps1` 起两个编辑器**：一个用普通文件打开（标题是「资源管理器」、状态栏没有工作区），一个用工作区文件打开（标题是工作区名、状态栏有「· 工作区 proj」）。两者的**标题那一块**和**状态栏右边那一块**比一比，像素不一样就说明它变了。这么比是因为**没法读屏幕上的字**——只能比像素。
- 行的位置是**算出来的**：侧边栏从 48 开始，段标题 28 高，一行 22 高，一级缩进 14，记号占 15。所以第一个根在第 0 行（y=28）、它的文件在第 1 行（y=50）、第二个根在第 2 行（y=72）、它的文件在第 3 行（y=94）。点第一个根之后行会往上挪一格，所以「第二个根下面那个文件」的位置会空出来——这就是「点一下能收起」的证据。
- **`search-roots-check.ps1` 量的是「地方的列」**：搜索面板的框在 (16,16)，「找到几处」那行在 y=66，地方那一列从 y=90 开始，一行 22 高。地方的字色是 `rgb(0.62,0.70,0.86)`——**文字不用 sRGB 换算**（`To-Bytes`，不是 `To-Pixel`）。两个根各有一处时，第一行和第二行**都**该有字；只搜一个根时第二行是空的。
- **`git-branch-check.ps1` 数的是分支视图里的四种颜色**：列表从 x=16 起，第一行在 y=42，一行 22 高；**当前分支是绿的**（`rgb(0.42,0.78,0.56)`，`●` 在前）、**远端的名字是橙的**（`rgb(0.93,0.74,0.42)`，占前 96 像素）、**远端的地址是蓝的**（`rgb(0.62,0.70,0.86)`，从 x=116 起）、**挑中的那一行背后有一块自己的颜色**（`rgb(0.18,0.30,0.52)`）。**文字不用 sRGB 换算，块要换算**（`To-Bytes` 与 `To-Pixel` 的区别）。那只问 git 的盒子浮在面板上（`rgb(0.10,0.12,0.16)`，在 (244,86) 380×40），面板打开时**只画地面**，盒子的地才算数。
- **`workspace-check.ps1` 现在也有工作区的设置那两项**：工作区文件里写着 `editor.fontSize: 24`（**24 像素 = 150%**），检查**点开文件树里的那个文件**，量**正文第一行的墨迹**——工作区那次的墨迹要比用户那次的**多三成以上**（字大了）；状态栏右边那一段也要**更多墨迹**（多出来的是「（工作区定的）」）。脚本**把 `APPDATA` 指向自己的文件夹**并写一份 `{"fontSize": 100}`——**跑脚本的人自己的字号不能决定检查看到什么**。
- **`workspace-roots-check.ps1` 查的是「工作区的根能不能增删」**：加文件夹时**盒子要出现**（正文左上角那块 `rgb(0.10,0.12,0.16)` 的地面），写 `gamma` 回车 → **树多一行**且**文件多一行** → **磁盘上的工作区文件真的含 `gamma`**（不是只改了内存）→ `Ctrl+Shift+R` **挑根的列表要出现**（宽 380、行高 22、**挑中的那一行背后有自己的一块颜色** `rgb(0.18,0.30,0.52)`）→ 回车拿掉后**树少一行** → **磁盘文件不再含 `alpha`**。行高与侧边栏那棵树一样是 22，所以**树多一行就是往下挪 22 像素**。
- **`symbol-check.ps1` 查的是「工作区里的符号能不能找到」**：面板浮在正文左上角（**底色 `rgb(0.10,0.12,0.16)`**，宽 560），输入行高 40，**列表的行高 22**、第一行在 y=110。检查量的是**底色的像素**（**块要 sRGB 换算**，`To-Pixel`）：面板开着时那块地方是面板的底色，回车打开符号之后**底色没了**（面板走人了）。过滤是看**第二行**：写上名字之后第二行**空了**，第一行**还有字**。最后看**状态栏左边**：打开符号之后多了一句「打开了 …」，**墨迹比之前多**。
- **本轮新写的五个脚本只做了**静态**校验**（PowerShell 解析 0 错误、无 BOM、无非 ASCII 字节），**没有运行**——运行会抢桌面。
- **本轮的 `dap-real-check.ps1` 是跑过的**（第三轮）：它**不碰桌面**——不起窗口、不抢焦点、不动指针——所以它跟那些窗口级脚本不是一回事，**本地就能跑**。它跑的是**协议与会话这一层**（进程之间的对话），不是窗口上的东西。真适配器那一层的证据因此是**可追溯的**（`editor\.dev-logs\dap-real-check.{log,json}`）。

## 7. 本期结转

- **窗口级的证据仍然空着**：V0.6.0 与 V0.7.0 留下的十四个脚本，加上 V0.8.0 的七个与本期的五个（`workspace-check.ps1`、`search-roots-check.ps1`、`git-branch-check.ps1`、`workspace-roots-check.ps1`、`symbol-check.ps1`），一次都没跑（会抢桌面），统一回归那一轮跑全套。
- **工作区里的设置现在生效了**（DF-0905）：工作区的设置**盖过**用户的设置（VS Code 的口径），工作区用 `editor.fontSize`（像素）、用户文件用 `fontSize`（百分比），换算在**一个地方**做。**但只有字号这一项**——工作区里写别的设置名，编辑器**还不认**（会明说）。
- **两个文件的名字还没有统一**：`fontSize` 与 `editor.fontSize` 是两套名字、两套单位，靠编辑器换算；没有统一成一个命名空间。
- **工作区的设置面板那一行还是用户的字号**：面板改的**是用户的字号**，工作区说了算时它**用不上**（明说，但面板本身没有标出「这一行现在不算数」）。
- **会话恢复只恢复形状**（DF-0906）：哪些文件开着、分成几栏、哪一栏在前、哪个标签在前、开着的工作区——**这些下次启动都还在**。**不在的**是文件里面的位置：滚动到第几行、光标停在哪一列、撤销历史，这些还没记。
- **工作区的根现在能增删了**（DF-0907）：`Ctrl+Shift+A` 把文件夹加进去、`Ctrl+Shift+R` 把根列出来挑一个拿掉，改完**工作区文件被写回去**。**不在的**是：加文件夹**只能敲路径**（没有挑文件夹的对话框）、**拿掉只改工作区文件不删磁盘上的东西**（也不问）、**根不能排序**（顺序就是文件里的顺序）。
- **搜索还是按文件夹一个个走**：没有索引，大工程里搜一遍要时间；每个根搜完才轮到下一个。
- **符号索引是快照，不跟着文件变**（DF-0908）：`Ctrl+Shift+O` 打开符号面板，**写名字过滤**，**回车跳到定义的那一行**。**不在的**是：文件改了之后索引**不会自动更新**（得重新打开面板）；**C/C++ 与 JSON 不抽符号**；**变量只有顶层的进索引**；**过滤是子串不是模糊匹配**；**索引不落盘**（关掉就没了）。
- **搜索的「路径包含」过滤是相对每个根说的**：两个根里各有一个 `src` 时，过滤 `src` 两个都算数。
- **工作区名只在两个地方看得见**：侧边栏标题与状态栏右边；**窗口标题条上还没有**（编辑器现在不设窗口标题）。
- **调试只对着一个真适配器验过**：本轮验的是 **debugpy**（Python）。别的语言的真适配器（codelldb、gopls、vscode-js-debug）**一个都没碰过**——握手顺序这一层已经按 VS Code 的口径改了，但**别的适配器各有各的脾气**，还得一个一个验。
- **调试没有控制台**：适配器说的话只是**列在面板里**，不能像 VS Code 那样在控制台里输入。
- **命中次数与多线程没有**：断点不知道被命中了几次，线程也只有一个。
- **调试的 launch 配置很粗**：现在**只能调「当前打开的那个文件」**，没有 `launch.json`，也没有「先起服务再调」「跑起来带参数」这些说法。
- **分支与远端只有「做」没有「改」**：能列、能切、能建、能取回/更新/推送，但**不能删分支、不能删远端、不能改名**；**没有图形化的冲突解决**。
- **合并与变基不做**：`pull` 只快进（`--ff-only`）——分支走散了时 git **明说**并且**什么都不改**。编辑器没有合并冲突的那扇窗。
- **远端的凭据不交互**：要输密码的远端（走 HTTPS 且要口令）**推不了**——git 的 stdin 是接成 null 的，它会自己说「问不出来」，编辑器不会挂死，也不会偷偷把密码记下来。
- **远端上的分支切过去时会多一个本地分支**：挑 `origin/main` 再回车，会建一个跟着它的本地分支 `main` 并切过去（**不是 detached HEAD**）。这是 VS Code 的做法，也是唯一不把仓库丢在「谁也不是的地方」的做法。
