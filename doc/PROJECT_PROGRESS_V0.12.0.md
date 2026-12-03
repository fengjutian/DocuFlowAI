# CodeWeaver V0.12.0 编辑体验闭环

## 1. 目标

本期完成编辑器核心体验、搜索与文件管理、标签页和布局三组能力。界面入口不算完成；每项必须有实现、自动化测试和可追溯验收结果。

## 2. 编辑器核心体验

- 修复异步补全归属。只接受最近一次请求的响应，显示和确认时均校验标签、文档、缓冲区版本及光标。

- 正文汉字优先使用统一的简体中文字体。验证中英混排的字形与光标测量共用同一排版路径。

- 应用菜单栏可用。File、Edit、Selection、View、Go、Run、Terminal 七个标题各自打开真实菜单；菜单里的每一条都是编辑器真实存在的命令，快捷键与命令表一致，现在用不了的命令写暗。

- 浮层盖住底下的字。窗口分两轮画：先所有矩形，再所有字。浮在字上的东西改到第三轮画——菜单、补全列表、悬浮提示、代码操作、标签页与资源管理器的右键菜单、快速打开、符号面板——底下的字不再透过面板显出来。

- 窗口的颜色由主题管着，VS Code 的主题直接内置。颜色按 VS Code 的 token id 命名（`editor.background`、`menu.background`、`sideBar.background`…），VS Code 自带的主题（Dark 2026、Light 2026、Dark Modern、Dark+、Dark VS、Light Modern、Light+、Light VS、High Contrast Black）以原始 JSON 收进 `editor/vendor/vscode-themes/`；每个绘制函数都从调色板取色，不再各写一份。默认主题是 VS Code 1.150 自带的 **Dark 2026**（编辑区 `#121314`、侧栏 `#191A1B`），VS Code 的其余主题可在设置里挑。

- 参数签名提示；Semantic Tokens；Inlay Hints；CodeLens。
- 补全 snippet/占位符跳转/resolve。

### VS Code 源码迁移

原样搬运 VS Code 分段前缀树及依赖，验收覆盖精确查找、父级和子级匹配、逐段区分同名前缀及子树删除。后续可用于目录级规则索引。

模糊搜索先原样迁入 VS Code `scoreFuzzy` 算法及两个直接使用的字符判断函数。验收覆盖评分、命中位置、连续匹配限制及 Windows 路径分隔符。快速打开 UI 接入单独验收。

运行时配置接入原版 VS Code JSONC 解析器。验收覆盖注释、尾逗号、原文错误位置及现有配置字段校验。

补全接入验收：LSP `insertTextFormat: 2` 的补全通过原版解析器展开，按一次编辑事务替换当前补全前缀，选中第一个占位符或定位到 `$0`；解析失败时保留缓冲区并在状态栏说明。连续 Tab 导航另行验收。

原样搬运阶段先将 `snippetParser.ts`、唯一直接依赖 `charCode.ts` 和上游 `LICENSE.txt` 放入编辑器仓库的 `vendor/vscode-snippet/`。保留上游相对路径与源码内容。验收包含源文件哈希一致、独立 TypeScript 编译和运行 smoke test，编辑器补全接入单独验收。

完整的十项候选模块、上游源码入口及建议顺序见 [VS Code 源码借鉴与迁移清单](VSCODE_SOURCE_MIGRATION.md)。

下一步实现基础 snippet 展开：识别 `$1`、`${1}`、`${1:默认文本}` 和 `$0`，保留占位符的 UTF-8 字节范围，供补全接入和导航使用。验收覆盖转义、Unicode、相同编号的占位符以及不支持的语法。

首批迁移 `vscode-main/src/vs/editor/contrib/snippet/browser/snippetParser.ts` 中可独立运行的 snippet 扫描逻辑，逐段移植至 Rust，保留上游版权和 MIT 声明。使用上游 token 分类和扫描顺序，并覆盖 UTF-8 边界。完整 snippet 展开、占位符导航与 LSP 能力声明分别验收，扫描器通过测试不代表已支持完整 snippet。
- 实时诊断波浪线、行内诊断和快速修复入口。
- 括号匹配、括号着色、缩进参考线。
- 自动缩进、智能 Enter、括号与引号自动闭合。
- 保存时格式化、保存时 Code Action、自动保存与失焦保存。
- 大纲视图、面包屑符号下拉、Peek Definition/References。

验收：支持能力的真实 LSP 可在窗口中触发并正确失效；文本编辑保持一次语义操作一次撤销；无服务或服务失败时状态栏说明原因。

## 3. 搜索与文件管理

- 全局替换预览与逐项确认。
- 大小写、整词、正则、include/exclude 与 `.gitignore`。
- 结果折叠和上下项导航。
- 文件复制、剪切、粘贴、复制路径、拖放与目录移动。
- 定位当前文件；文件监控同步新增、删除和重命名。

验收：搜索和文件操作均有失败反馈；覆盖脏文件、路径冲突和外部变化；删除继续走确认策略。

## 4. 标签页和布局

- 标签页排序、跨分栏移动、固定、预览和恢复关闭。
- 保存全部、关闭已保存、关闭所有。
- 可拖动侧栏、底部面板与分栏。
- Zen Mode、全屏、居中布局。
- Problems/Output/Terminal/Debug Console 标签化底部面板。

验收：布局和标签状态可恢复；批量关闭不丢未保存内容；鼠标拖动有边界限制并有单元测试。

## 5. 状态

- 进行中：搜索与文件管理、布局补齐。验收覆盖替换审批和外部修改保护、Explorer 移动及目录同步、分栏拖动与窗口状态恢复。

- 进行中：统一底部面板。Problems、Output、Terminal 和 Debug Console 共用标签栏，验收覆盖点击跳转、键盘焦点、任务与终端独立运行、显示状态与高度恢复。

- 进行中：工作台与标签页。已接入 Windows 文件夹选择器、最近项目、侧栏更多操作、焦点指示、侧栏及面板拖动，以及标签页拖动、固定、预览、恢复与批量操作。窗口级验收待统一回归。

- 进行中：首次启动工作台。空资源管理器提供打开文件夹入口，标题与操作按钮分配独立区域，未配置的 Agent 默认收起并提供配置提示。验收覆盖目录打开、窄侧栏和 Agent 初始布局。

- 已实现：智能 Enter、自动缩进、括号与引号自动闭合；专项测试 4 项。
- 已实现：诊断波浪线、行尾诊断、当前行快速修复灯泡；Code Action 请求携带当前行诊断；专项测试 2 项。
- 已实现：应用菜单栏。七个标题各自打开菜单，条目全部对应真实命令，快捷键取自命令表；点击条目运行命令，键盘上下键移动、回车执行、Esc 关闭。菜单专项测试 18 项。
- 已实现：浮层第三轮。窗口先画矩形、再画字，浮层最后画；菜单、补全列表、悬浮提示、代码操作、两个右键菜单、快速打开与符号面板都挪进浮层。渲染 crate 13 项测试通过。
- 已实现：窗口配色改为主题驱动。此前窗口没有主题层，颜色由各绘制模块各自硬编码（文档地面 `#030404`、强调蓝 `#4D94F5`、侧栏 `#050506`），因此与 VS Code 无关；V0.11.0 的 DF-1102 也写明「不逐像素复制 VS Code」。现已建主题层并内置 VS Code 官方主题 JSON，全部绘制调用改为从调色板取色，连窗口清屏色也归入主题。默认主题已改成 VS Code 1.150 自带的 Dark 2026，CodeWeaver Dark 保留在设置里可挑（`editor/tools/*.ps1` 里 22 个脚本共 73 处颜色常量是精确断言，容差 6~14/255；31 个脚本各自把 `workbench.colorTheme` 钉在 CodeWeaver Dark 上，验收颜色与默认主题互不相干），VS Code 的七个主题作为可选项摆进设置（Dark 2026、Light 2026、Dark Modern、Dark+、Light Modern、Light+、Dark High Contrast；Dark VS 与 Light VS 是 Dark+/Light+ 站着的底，只作 include 源）。窗口级视觉验收待统一回归。
- 进行中：参数签名提示。
- 计划：其余条目。

## 6. 验收记录

- 异步补全按 JSON-RPC 请求 ID 丢弃过期响应，显示及应用时校验标签、URI、缓冲区版本和光标。LSP 补全集成测试通过，确认响应携带原请求 ID。`codeweaver-platform` 编译检查通过，窗口级切页和乱序响应验收待完成。

- 正文中英混排已统一常用汉字的首选字体，汉字与拉丁文本共用正文设置字号。渲染 crate 11 项测试通过，覆盖截图中的两组常用汉字的字体选择。窗口级视觉验收待完成。

- 应用菜单栏接上了真实命令。此前点击七个标题中的任何一个都只是打开命令面板，标题本身是装饰。`crates/platform/src/menu_bar.rs` 现在写着菜单表：每个标题一条菜单，菜单里的每一条是编辑器真实存在的命令 id；旁边的快捷键取自命令表的 keybinding，不另写一份；现在用不了的命令（例如没有打开文件时的「保存文件」）写暗，点击时状态栏说明原因。专项测试 18 项：菜单里没有空菜单、每条命令在 `default_registry()` 里真的存在（菜单不再有点了没反应的条目）、快捷键与命令表一致、命中与绘制用同一套行高（点到的和画出来的是同一个）、分隔线不是可选项、键盘移动不会停在分隔线上、菜单开在自己的标题下面、渲染层确认菜单的地、每条的名字和快捷键都被画出来。`cargo test -p codeweaver-platform` 通过 902 项。窗口级点击与键盘验收待统一回归。

- 渲染器加了浮层这一轮，浮在字上的东西不再被底下的字透出来。此前窗口只分两轮：先所有矩形、再所有字，于是**任何画在第一轮的浮层都被全窗口的文字压着**——截图里菜单下面透出文件树的字就是这个原因（补全列表、悬浮提示、代码操作、两个右键菜单同样如此）。现在 `FrameScene` 多了 `overlay_quads` 与 `overlay_glyph_runs`，绘制顺序是：窗口的矩形 → 窗口的字 → 浮层的矩形 → 浮层的字，浮层的字在所有字之后画。菜单、补全列表、悬浮提示、代码操作、标签页与资源管理器右键菜单、快速打开、符号面板全部挪进浮层；面板型窗口（设置、命令面板、搜索、Git、开发者面板）仍旧整窗覆盖，不受影响。渲染 crate 13 项测试通过（新增 2 项：浮层的矩形与文字与窗口的分开存放），平台 crate 903 项通过，编辑器 workspace 全量测试通过。窗口级视觉验收待统一回归。

- VS Code 分段前缀树已原样搬运至 `editor/vendor/vscode-prefix-tree/`。五份 TypeScript 文件和 MIT 许可证通过 SHA-256 核对。TypeScript 严格编译和 Node 测试通过，覆盖精确查找、父子匹配、相邻路径区分和子树删除。待接入目录级规则索引。

- VS Code `scoreFuzzy` 函数及直接使用的辅助实现已提取至 `editor/vendor/vscode-fuzzy/`，保留原函数体、源码出处与 MIT 许可证。独立 TypeScript 严格编译和 Node 测试通过，覆盖 CamelCase 命中位置、连续匹配限制、路径分隔符和无匹配结果。快速打开与命令面板尚未调用该实现。

- 运行时配置已接入 VS Code `json.ts`。上游源文件 SHA-256 一致。独立生成 ES2022 模块和声明，运行时工程构建通过，配置与服务端相关测试 32 项通过。读取接受注释和尾逗号，语法错误报告原文件行列。通过控制台更新配置时，原有写入逻辑会重新生成普通 JSON。

- 原版 VS Code snippet 解析器已接入补全确认。支持 LSP `insertText` 和 `textEdit`，解析结果一次写入缓冲区并选中首个占位符。将本机测试程序复制到 `%LOCALAPPDATA%` 后，补全测试 5 项全通过，覆盖真实 Node 解析、Unicode 选区及一次撤销。需要 PATH 上的 Node.js 和启动子进程的权限。窗口级 LSP 验收和连续 Tab 跳转待完成。

- VS Code snippet 原版解析器、`charCode.ts` 和许可证已复制到 `editor/vendor/vscode-snippet/`。三份文件的 SHA-256 与本地 `vscode-main` 一致。独立严格模式 TypeScript 编译通过，Node smoke test 覆盖选项占位符、同编号镜像和 `$0`。编辑器补全尚未调用该实现。

- 基础 snippet 展开器已通过 `editor-core` 单元测试（27 项全通过），覆盖默认文本、同编号占位符、转义、Unicode 字节范围和不支持的语法。补全接入、导航及真实 LSP 验收仍待完成。

- VS Code snippet 扫描器已移植到 `editor/crates/editor-core/src/snippet.rs`，许可证随 crate 保留。`cargo test -p codeweaver-editor-core` 通过 26 项测试，新增测试覆盖标点、整数、变量名、混合 Unicode 文本及 EOF 的 UTF-8 字节范围。补全入口尚未接入，完整 snippet 能力仍待验收。

- 窗口配色改为主题驱动。此前**仓库里没有主题层**：颜色由每个绘制模块各自写死一份（文档地面 `#030404`、强调蓝 `#4D94F5`、侧栏 `#050506`、状态栏 `#040405`），跟 VS Code 的 token 体系毫无关系；`doc/PROJECT_PROGRESS_V0.11.0.md` 的 DF-1102 也明确写着「以信息密度和层级为目标，不逐像素复制 VS Code」。所以「颜色为什么不是 VS Code 的颜色」的根因是**从来没按 VS Code 的那套来**，不是某处写错了色值。
  做法：`crates/platform/src/theme.rs` 与 `theme/{builtin,parse,scopes}.rs` 构成主题层，颜色按 VS Code 的 token id 命名（`editor.background`、`sideBar.background`、`menu.selectionBackground`…），VS Code 自带主题以原始 JSON 收进 `editor/vendor/vscode-themes/`（Dark 2026 / Light 2026 / Dark Modern / Dark+ / Dark VS / Light Modern / Light+ / Light VS / High Contrast Black，附上游 LICENSE）。每个绘制函数新增 `theme: &Palette` 作为最后一个参数（约定：参数名 `theme`，位置在最后）。
  应用侧接线（`crates/platform/src/lib.rs`）：`NativeApplication` 持有 `theme: theme::Theme`（启动时取 `theme::builtin::registry().default_theme()`），`Chrome` 带 `theme: &'a theme::Palette`，`build_scene` 开头取出 `let theme = chrome.theme;`，再传给**每一个**绘制调用——面包屑、行号槽、缩略图、菜单栏、弹出菜单、活动栏、侧栏、侧栏行、状态栏、命令面板、启动器、搜索面板、快速打开、符号面板、补全列表、代码操作、资源管理器菜单、标签页菜单、Git 面板、调试控制台、开发者面板、底部面板、文档正文。
  默认主题**已改成 VS Code 1.150 自带的 `Dark 2026`**（编辑区 `#121314`、侧栏 `#191A1B`、标签栏 `#202122`）：用户要「VS Code 的深色 设置默认」。`crates/platform/src/theme/builtin.rs` 的 registry 把 `Dark 2026` 放在第一位（`Registry::default_theme()` 取第一个），`crates/platform/src/settings.rs` 里 `workbench.colorTheme` 的默认值随之变成 `Dark 2026`，两处断言同步改。编辑器自己那套 **CodeWeaver Dark** 仍在设置里可以挑，只是不是默认了——它的 JSON 一个字没改：那些槽位值本来就是作者写下的意图值，旧管线把意图值当线性值写进 sRGB 表面才让屏幕偏亮，管线修好后正好显示成作者写的颜色。
  为了让「默认主题是哪一个」和「验收脚本断言哪一种颜色」互不相干：编辑器读的是 `%APPDATA%\CodeWeaver\settings.json` 里的 `workbench.colorTheme`，而**每个验收脚本现在都把 `APPDATA` 指向自己的一份**（`tools/` 下 31 个脚本全部覆盖，目录名取自脚本名，互不串味），脚本因此永远看到同一套颜色，与运行验收的人机器上选了什么主题无关。做法照的是原本就在 `bracket-check.ps1` 里的那个写法。
  主题由脚本自己钉：每个脚本在自己的 `%APPDATA%` 里写 `{"workbench.colorTheme": "CodeWeaver Dark"}`（`tools/` 下 31 个脚本全部覆盖；其中五个本来自己写 `{"fontSize": 100}` 的脚本把主题**并进同一个 JSON**，没有另写一次覆盖掉字号）。选 CodeWeaver Dark 是因为它的槽位**全是不透明的**，屏显值就是槽位值，不必算半透明颜色与底色混合的结果；`Dark 2026` 有几个槽位带 alpha（选区、括号匹配、菜单选中、focusBorder），断言它们要同时知道底色再算混合，容易脆。
  窗口的**清屏色**原来写在 render crate 里（`FrameScene::default()` 的 `Color::rgb(0.047, 0.055, 0.071)`），换浅色主题时窗口四周会留一圈深色。新增槽位 `window_background`（CodeWeaver Dark 取 `#0C0E12`，与原值差 0.015/0.025/0.105 个 255 分量，远在容差内），`build_scene` 把 `scene.clear` 交给主题。
  文字颜色（scope → 种类）这里踩了一个坑并修掉：编辑器只有十六种**种类**，主题里却是成百上千条 **scope** 规则。原算法按「越具体越优先」挑，结果 Dark Modern 里那条 Java 通配符导入的规则（`variable.language.wildcard.java` → `#d4d4d4`）把**所有关键字**都染成了灰白，而 VS Code 里只有 Java 的 `import *` 是那个颜色。改成 VS Code 真正的做法：每种**种类**配一个**代表 scope**（关键字 `keyword`、运算符 `keyword.operator`、数字 `constant.numeric`、常量 `variable.other.constant`……），一条规则只有在它的 scope 是代表 scope 的**前缀**时才给这个种类上色，好几条都算数时取最长、一样长取写在后面的。代表 scope 取的是一族 scope 的**根**，不是某一种语言的，所以只说一种语言的规则不会再污染整个种类。修完 Dark Modern 的关键字回到 VS Code 的 `#569CD6`，字符串 `#CE9178`、注释 `#6A9955`、数字 `#B5CEA8`、函数 `#DCDCAA`、类型 `#4EC9B0`、常量 `#4FC1FF` 全部与 VS Code 一致；七个主题逐个核过。文档见 `editor/docs/THEME.md`。
  状态：主题接线相关的编译错误（12 处 + 15 处 E0061）全部清零，`cargo check -p codeweaver-platform` 通过。主题相关单测 **29 项全通过**（`theme/builtin.rs` 9 项，钉住 Dark Modern 的 `editor.background` = `#1F1F1F`、Dark+ 继承 Dark 的 `#1E1E1E`、Light Modern 地面为白、Dark Modern 的 `keyword` = `#569CD6`、Dark 2026 的 `editor.background` = `#121314` 与 `sideBar.background` = `#191A1B`；`theme/parse.rs` 14 项，覆盖 JSONC 注释/尾逗号、`#RGB`/`#RGBA`/`#RRGGBB`/`#RRGGBBAA`、`include` 的先读后覆盖、最长前缀规则、单一语言的规则不污染整个种类；`theme/scopes.rs` 4 项、`theme.rs` 2 项）。平台 crate 全量 **945 项通过 / 0 失败**（1 项忽略；单线程跑，并行跑会因 git.exe 争用和 quick_open 的 3 秒超时随机变红）。窗口级视觉验收（切换主题后逐屏比对）待统一回归。

- 窗口颜色管线修好，**屏幕上的像素就是主题里的十六进制**。上一条「颜色为什么不是 VS Code 的颜色」的根因查到底了：根子不在主题，在**渲染器**。窗口表面是 sRGB 格式，而**色块**的颜色被当线性值写进去，硬件写出来时又按 sRGB 转了一次 → 同一个颜色，色块比文字亮一截（VS Code 的 `Dark 2026` 里编辑区地面是 `#121314`，当时屏显 `#626262`，近一倍的亮度；侧栏 `#191A1B` 屏显 `#565656`）；**文字**走 glyphon，它自己做了 sRGB→线性，所以文字一直是对的，只有方块错。
  做法：`crates/render/src/scene.rs` 新增 `Color::to_linear()` 与 `srgb_to_linear()`（标准 sRGB 曲线，与 glyphon 里那条同一条），`crates/render/src/lib.rs` 在色块进表面前统一转换（`quad_instance()` 一处，浮层走同一条路）；清屏色不再交给 GPU 的 clear——各后端语义不一致（DX12 原样写、Vulkan 先转 sRGB），改成**整屏画一个矩形**，和别的色块走同一条路。文字路径一行没动。
  实测（抓编辑器自己的窗口，PrintWindow + PW_RENDERFULLCONTENT，1618×1047，两次抓取一致）：编辑区地面 `(18,19,20)` = `#121314`、侧栏 `(25,26,27)` = `#191A1B`、活动栏 `(25,26,27)` = `#191A1B`、正文最亮像素 `(187,190,191)` ≈ `#bfbfbf`（抗锯齿边缘略暗）——**与 VS Code 的值逐位相同**；改前同一处抓到的地面是 `#626262`、侧栏 `#565656`。渲染 crate **17 项测试通过**（新增 4 项：主题色往返屏幕不变、色块进表面时是线性值、地面矩形盖住整个窗口、文字与色块同色），平台 crate **953 项通过 / 0 失败**。约定同步改掉：`AGENTS.md` 里「方块要 sRGB 换算、文字不用」那条已经作废（两边现在同一套换算），`editor/docs/adr/0009-syntax-highlighting.md` §9 记了这次的前后对照。

- 2026-12-02 默认主题切换到 VS Code 1.150 自带的 **Dark 2026**。上游 `extensions/theme-defaults/package.json` 里这个主题的 id 与 UI label 都叫「Dark 2026」（`package.nls.json` 的 `dark2026ThemeLabel`），我们的注册名与上游一字不差。做法：`crates/platform/src/theme/builtin.rs` 的 registry 把 `Dark 2026` 排在第一位（`Registry::default_theme()` 取第一个），`crates/platform/src/settings.rs` 里 `workbench.colorTheme` 的默认值随之变成 `Dark 2026`（设置页下拉里它是第一项，CodeWeaver Dark 是第二项），两处断言同步改；应用侧取默认主题的三个入口（`lib.rs`、`editor_view.rs`、`menu_bar.rs`）都走 `registry().default_theme()`，跟着就变了。CodeWeaver Dark 保留在设置里可挑，它的 JSON 一个字没改——那些槽位值本来就是作者写下的意图值，旧管线把意图值当线性值写进 sRGB 表面才让屏幕偏亮，管线修好后正好显示成作者写的颜色。编辑器 workspace 全量测试通过（**1555 项 / 0 失败 / 1 忽略**，平台 crate 953 项），`cargo clippy -p codeweaver-platform --all-targets` **0 error**、24 条告警都不在本轮改动的文件里。窗口级视觉验收（默认主题下逐屏比对）待统一回归。

- 窗口级验收脚本的颜色基线重刷：**79 处**断言。渲染管线改掉之后屏幕像素就是主题的十六进制，方块和文字不再有两套换算，脚本里那套 `To-Pixel`/`To-Bytes` 的换算函数也就没有意义了。`editor/tools/` 下 22 个带颜色断言的脚本、共 **79 处**颜色常数（此前记作 73 处，漏的是 window-check 的 5 处和 workbench-check 的 1 处——它们用的是 `To-Screen` 而不是 `To-Pixel`）全部改成**裸字节** `@(r, g, b)`，每条后面注明它是主题里的哪个槽位，例如 `$BAR_RGB = @(4, 4, 5)   # the ground of the bar with the activities, activityBar.background`；`To-Pixel`/`To-Bytes`/`To-Srgb` 三个换算函数在脚本里已无用途，删掉（作为长度换算的那份 `To-Screen` 保留）。
  值不是把旧字面量机械换算出来的，是**逐条对着当前代码查出主题槽位**再取值；有几处旧常数早就过期了：activity-bar 的 `$BAR_RGB` 对应的是**菜单栏**的地面（活动栏自己的地面旧时是 `(0.015, 0.017, 0.021)`，现在是 `activityBar.background` = `#040405`）；search 的 `$BOX_RGB` 是搜索框的 `codeweaver.list.background`、不是输入框；breadcrumbs 的 `$DIRECTORY_RGB` 是**侧栏**里的目录名；git 的 `$NEW_RGB`/`$ADDED_RGB`/`$STAGED_RGB` 分别是 `codeweaver.git.modified`/`untracked`/`added`；debug 的 `$FRAME_RGB` 与 `$VARIABLE_RGB` 现在都是 `codeweaver.text.soft`。槽位值的唯一来源是主题侧（`crates/platform/src/themes/codeweaver-dark.json` 的键）与代码侧（`crates/platform/src/theme.rs` 的 `Window` 结构，`slot()` 按「主 id → 回落 id → 编辑器自己的默认值」取值）。
  静态校验：31 个脚本的 PowerShell 语法全过，写进各自隔离 `%APPDATA%` 的 31 份 `settings.json` 全部是合法 JSON（其中五个本来自己写 `{"fontSize": 100}` 的脚本把主题**并进同一个 JSON**，没有另写一次覆盖掉字号）。**窗口级脚本本地不能跑**（会杀进程、抢焦点、注入按键），这 79 处只能在统一回归那一轮验证。

- 2026-12-02 搜索、Explorer 与布局：编辑器 workspace 全量测试通过，平台 crate 875 项，workspace crate 74 项。覆盖逐项替换确认与变化跳过、路径包含和排除、忽略规则、复制与移动保护、外部目录刷新、分栏尺寸和布局恢复。全屏快捷键另通过专项测试，真实窗口验收待统一回归。

- 2026-12-02 统一底部面板：编辑器 workspace 全量测试通过，平台 crate 872 项通过。覆盖窄栏命中、终端与任务并存、控制台焦点和草稿保留、底栏标签与高度恢复。窗口级验收待统一回归。

- 2026-12-02 工作台与标签页：编辑器 workspace 全量测试通过，其中平台 crate 869 项。覆盖最近项目恢复、拖动重排与跨栏、预览替换、固定保护、恢复关闭及批量关闭遇到磁盘冲突时保留未保存内容。原生选择器与窗口交互待统一回归。

开发期仅运行不干扰桌面的单元测试和编译检查；窗口级脚本在全部功能收口后串行执行并在此回填。

- 2026-12-02 首次启动工作台：平台 crate 单元测试 864 项通过，覆盖空资源管理器入口、无效目录、打开目录后保留根目录，以及窄侧栏标题预留。窗口级验收待统一回归。

## 7. 运行时与控制台（同一版本内的另一条线）

本仓库除了编辑器这一条线，还带着 **Agent 运行时**（`codeweaver-hermes-lab`）与**控制台**
（`codeweaver-workspace`）。0.11.0 期间在这一侧完成的 DF-1107（请求级幂等键）、DF-1108（控制台
按提交意图带键）、DF-1109（全局审批中心）、DF-1110（CI 门禁与依赖登记）随 0.12.0 的版本号一起
发布，验收记录在 [PROJECT_PROGRESS_V0.11.0.md](./PROJECT_PROGRESS_V0.11.0.md) 里；这一节记的是
0.12.0 期间在这一侧新做的东西。

### DF-1111 设计偏差裁决：journal 是事实源，数据库与队列留给触发条件

问题：设计 §11 的九张表与 §17 的 Task Queue / 独立 Agent Worker **没有实现**，也没有人写下为什么，
读起来像遗漏。

验收标准：

- 决策写进 `codeweaver-hermes-lab/docs/DECISION_LOG.md`（**D-079**）：事实源是**每个执行一个只追加的
  journal 文件**加快照的不可变记录文件。
- 理由写明：今天的产品是单项目、单操作者、单机回环，耐久性要求是「记录扛得住崩溃并且能重放」，
  journal 用更少的零件做到了；数据库要回答的是「跨项目、跨用户查询」，那是多租户（§16.4）才需要的。
- **触发条件写明**：多租户/企业版，或者「任务必须在服务进程死了之后继续跑」——两者任一出现，数据库
  成为事实源、journal 变成它写出的审计尾迹（不是「以后把 journal 迁进表里」）。
- 设计文档 §11 与 §17 各自加一段说明：这两章是**目标形态**，不是当前实现，并指向 D-079。
- 不改的东西也要写明：只追加、可重放、可审计、快照不可变、一次语义变更一次事务——都不变；HTTP
  接口不变，控制台页面不用重写（它们读的是服务端的记录）。

### DF-1112 策略快照浏览（运行时与控制台）

问题：每个执行到底被授了什么权限——授了什么、拒了什么、允许写哪些路径、什么时候过期——快照在执行
开始前就写好了，但**没有任何地方能一次看完**：追溯页一次只能查一个执行。

验收标准：

- 运行时：`GET /api/v1/policy-snapshots` 列出所有已记录的策略快照，新的在前。
- 控制台新增「策略快照」页：快照、执行（点进去看那个执行）、版本、授予的能力、拒绝的能力、允许的
  路径、过期时间，可按快照/执行/任务/项目过滤。
- 读的是服务端存下来的记录，控制台不从事件流重建。

### 验收记录（运行时与控制台）

- `codeweaver-hermes-lab`：`npm run typecheck` 0 错误；新增 API 测试 1 项（列出策略快照：授了什么、
  拒了什么、允许哪些路径）。
- `codeweaver-workspace`：`npx tsc --noEmit` 0 错误；`npx vite build` 成功。新增「策略快照」页与导航入口。
- D-079 已写进决策日志，设计文档 §11 / §17 各加一段指向它。

### DF-1113 技能实测维度聚合（运行时）

问题：评分报告里的维度只覆盖「运行时做了什么」，**技能这条链路没有进分数**：绑定了技能不等于技能真的
投进了提示词，带技能跑出来的结果也没有单独看过。

验收标准：

- 评分新增两个维度：`skillDelivery`（投进提示词的技能数 / 绑定的技能数）与 `skillOutcome`（带技能的
  执行里评测通过的占比），各占权重 0.05。
- **绑定与投递是两个事实**：`skill.bound` 与 `skill.delivered` 分开计数，投递数来自 journal 里的
  `skill.delivered` 条目——绑了但没送到，不算投递。
- 没有证据时维度是「未测量」而不是 0：一个从没带过技能的运行时不会被这两个维度压下去（未测量维度
  退出、权重重新归一化）。
- `skillOutcome` 只看**带技能且被评测过**的执行：`blocked` 不算通过（D-020），没评测过的算「跑过但
  未证明」，分子分母都不进。

### DF-1114 评分参与选路（运行时与控制台）

问题：评分一直只是看板上的一个数字。真实执行流进 journal 之后它才有资格参与选路——但**必须有闸门**，
否则等于用自己的指标给自己打分。

验收标准：

- **可开关、默认关**：开关存在服务端磁盘上（`routing.scoreAware`），控制台有开关，改动进审计日志。
- **样本不足不参与**：执行记录少于 `MIN_SCORED_EXECUTIONS`（3）的运行时不参与；没有评分的运行时
  （未测量）也不参与。
- **默认运行时永远优先**：操作者显式指定的默认运行时先赢，评分不改写显式选择。
- **只在本层内选**：优先级分层先定，只有最高层参与；评分在层内挑最高分，并列时回到原策略。
- 评分读不出来（journal 读不了）时**不阻塞选路**：回落到原策略，并把原因记下来（`lastScoreError`）。
- 评分有 30 秒缓存，避免每次选路都重扫整份 journal。

### 验收记录（运行时与控制台，DF-1113 / DF-1114）

- `codeweaver-hermes-lab`：`npm run typecheck` 0 错误；`npm test` **747 项、746 通过、0 失败、1 跳过**
  （跳过的是仓库原有那一项）。本轮新增 21 项：技能两个维度 4 项、评分选路 9 项、配置持久化与审计
  5 项、API 路由 3 项。
- `codeweaver-workspace`：`npx tsc --noEmit` 0 错误；`npx vite build` 成功。运行时机页新增「选路策略」卡：
  开关、参与门槛（服务端给的数字，不在前端写死）、各运行时的样本量与是否参与。
- **真实运行时证据：未做**。本轮只有 Mock 契约与单元测试；评分选路要真的生效，需要真实执行流进
  journal、打开开关后再观察一次选路落在谁身上。

