# Findings — rdiff P1+P2 缺口补齐计划依据

## 1. 依据与来源

- 用户请求（2026-12-29）：写下分阶段实现上轮对比中缺失功能的计划。问答确认：范围 **P1 + P2**（文件级 diff/merge 对齐 KDiff3），**只写计划**，P3 大模块另立后续计划。
- v1 交付记录：[../12-29-rdiff-gpui-diff-merge/task_plan.md](../12-29-rdiff-gpui-diff-merge/task_plan.md)、[../12-29-rdiff-gpui-diff-merge/progress.md](../12-29-rdiff-gpui-diff-merge/progress.md)；当前 HEAD `b7bbee8`，工作树干净（撰写本计划前）。
- KDiff3 参考实现：`D:\repos\kdiff3-code\kdiff3`（0.9.98，`src-QT4/` 与 `doc/en/index.docbook`；GPL-2.0，仅作行为参考，不复制代码/文案/测试数据）。
- rdiff 现状：`crates/rdiff-core/`（文本/对齐/合并纯逻辑）、`crates/rdiff/`（CLI + GPUI）、`README.md`、`docs/architecture.md`。

## 2. KDiff3 功能证据（按计划阶段归类）

### S1 打开/输入
- 打开对话框、最近文件列表（`RecentAFiles/RecentBFiles/RecentCFiles/RecentOutputFiles`，`src-QT4/optiondialog.cpp:586-590`）；每窗格 info line 可编辑文件名 + 浏览按钮（`doc/en/index.docbook:387-398`）。
- 粘贴与拖放输入：`doc/en/index.docbook:365-386`；空打开对话框可直接粘贴文本比较。
- 同名文件路径消歧：`pdiff.cpp` 的 `improveFilenames`（同名输入补父目录差异）。
- 重载 `F5`：`kdiff3.cpp:490`（`fileReload`）。
- KIO 远程 URL：`doc/en/index.docbook:1798-1880`（P3，不在本计划）。

### S2 差异/合并选项与安全
- Ignore numbers / Ignore C/C++ comments / Ignore case：`optiondialog.cpp:887-901`；Try Hard 默认开、Diff3AlignBC 默认关：`optiondialog.cpp:922-930`。
- 注释处理实现：`diff.cpp:766, 805-807, 1045-1094`（`removeComments` 把注释替换为空白；纯注释行 `bContainsPureComment`；`fineDiff` 里注释/空白行视为等值，见 `diff.cpp:2380-2412` 附近）。
- 空白显示两开关：`ShowWhiteSpaceCharacters`、`ShowWhiteSpace`（`optiondialog.cpp:567-568`，`kdiff3.cpp:554-556`）；行号：`ShowLineNumbers`（`optiondialog.cpp:569`）。
- 输入窗格概览/摘要列：`doc/en/index.docbook:410-432`（summary column 色块、空白差异棋盘格、缺行断线；overview 压缩 A 的摘要）。
- Auto-advance 延迟 0–2000ms 默认 500：`optiondialog.cpp:963`；合并设置文档：`doc/en/index.docbook:908-973`。
- 空白冲突自动解决默认值（2/3 文件）：`optiondialog.cpp:978-991`；`--qall` 全局关闭自动解决：`main.cpp:213`、`kdiff3.cpp:228-232`。
- 修改输出后重算警告：`mergeresultwindow.cpp:326-333`（“The output has been modified. Continue?”）。

### S3 编码与行尾
- 每文件编码选择/自动检测/输出编码 Auto Select：`optiondialog.cpp:1547-1607`；窗格编码标签可点选编码：`difftextwindow.cpp:1891-1926, 2078-2091`。
- 输出编码选择器（Codec from A/B/C…）与行尾选择器（Unix/DOS/Conflict）：`mergeresultwindow.cpp:3250-3400`；行尾冲突提示：`mergeresultwindow.cpp:2844-2846`；`LineEndStyle` 选项：`optiondialog.cpp:839`。

### S4 输出编辑器
- 合并输出为完整编辑器：任意选区/复制粘贴、插入/覆盖、自动缩进、Tab 设置、撤销：`doc/en/index.docbook:499-543, 662-758`；KDE 动作 cut/copy/paste/select all：`kdiff3.cpp:503-508`。
- 输出摘要列（A/B/C/m/?）、`<Merge Conflict>`、`<Merge Conflict (Whitespace only)>`、`<No src line>`：`mergeresultwindow.cpp:1800-1825, 3250-3277`。
- 未解决冲突禁存：`doc/en/index.docbook:466-467`、`mergeresultwindow.cpp:2835-2840`；保存 `.orig` 备份：`optiondialog.cpp:1317`（`CreateBakFiles` 默认 true）、`mergeresultwindow.cpp:2858`。

### S5 布局/导航
- 首页/末页/当前差异、前后差异/冲突/未解决：`kdiff3.cpp:541-565`；快捷键（Ctrl-Up/Down 差异、Ctrl-PgUp/PgDn 冲突、Ctrl-Space 当前差异）。
- Word wrap 开关：`optiondialog.cpp:571`、`kdiff3.cpp:610`；`show/hide A/B/C 窗格`、焦点切换、分栏方向切换：`kdiff3.cpp:596-604`；Overview 模式 Normal/AB/AC/BC：`kdiff3.cpp:606-610`。
- 概览/滚动条联动：`pdiff.cpp:570-640`；可变行高（word wrap 重算 `postRecalcWordWrap`、`Diff3WrapLine`）。

### S6 查找/段落/打印/统计
- 查找/下一个：`kdiff3.cpp:514-520`、`doc/en/index.docbook:759-770`。
- Split/Join Diff：`kdiff3.cpp:589-590`；`pdiff.cpp:1406-1435`（`slotSplitDiff`/`slotJoinDiffs`）；`mergeresultwindow.cpp:1505-1575`（`splitAtDiff3LineIdx` 在选区首行/末行后切分；`slotJoinDiffs` 合并多组并插入冲突占位）。
- 打印：`kdiff3.cpp:501, 791-850`（Qt 打印机对话框；`QT_NO_PRINTER` 时提示未实现）；`doc/en/index.docbook:771-806`。
- 自动复制选区：`optiondialog.cpp:828`；总计差异/冲突统计与二进制相等状态：`mergeresultwindow.cpp:885-912`、`pdiff.cpp:775-784`。

### S7 设置/语言/快捷键/CLI 覆盖
- 字体/颜色/编辑器/Tab/缩进：`optiondialog.cpp:669-828`；语言列表：`optiondialog.cpp:1499`；RTL：`1625`；快捷键配置对话框：`pdiff.cpp:1448`。
- 可忽略命令行参数：`main.cpp:40-80`、`optiondialog.cpp:1660`；`--cs`/`--config`/`--confighelp`：`main.cpp:218-220`；`kdiff3.cpp:183-223`。

### P3（不在本计划，仅记录）
- 目录比较/合并：`directorymergewindow.cpp`（3501 行）、`doc/en/index.docbook:1320-1797`。
- 历史/日志自动合并、排序、最大条数、IrrelevantMergeCmd：`optiondialog.cpp:1040-1115`。
- 预处理命令（PreProcessorCmd/LineMatchingPreProcessorCmd）：`optiondialog.cpp:910-917`、`doc/en/index.docbook:1057-1319`。
- KIO/KPart/KDevelop/Explorer/clearCase 集成：`doc/en/index.docbook:1798-1908`。

## 3. rdiff 现状锚点（实现起点）

- CLI：`crates/rdiff/src/cli.rs`（选项解析 90-140 行；测试 180-350 行）；`crates/rdiff/src/main.rs`（0 文件现在直接报错退出 2，第 35-38 行；`--qall` 仅关闭启动正则，48-58 行）；`crates/rdiff/src/engine.rs`（`TextSession { sources: Vec, three_way, merge, rows, doc, output, output_settings, options, aliases }`，17-30 行；`prepare` 34-100 行；`write_output`/`try_auto_save`）。
- 设置：`crates/rdiff/src/settings.rs`（仅 5 项：theme、show_whitespace、auto_advance、regex_auto_merge、regex_on_merge_start；`%APPDATA%\rdiff\settings.json`）。
- 视图模型：`crates/rdiff/src/view_model.rs`（`InputModel::build` 71 行、`overview_marks` 113 行、`OutputModel::build` 161 行、`OutputRowView` 139 行）。
- UI：`crates/rdiff/src/ui/app.rs`（动作定义 36-53 行；键绑定 117-131 行；状态字段 88-110 行左右；`advance_to_next_unsolved` 580 行；`add_manual_anchor` 697 行；`begin_edit` 822 行；`should_close` 990 行；`render_command_bar` 1106 行；`render_merge_bar` 1192 行；`render_output_area` 1426 行含固定高度 `h(px(236.))` 1505 行；弹层 1600-1830 行）。
- 绘制：`crates/rdiff/src/ui/paint.rs`（`ROW_HEIGHT=22.0` 固定行高；`InputPaint`/`OutputPaint`/`OverviewPaint`；`palette(cx)` 由主题派生）。
- 核心：`crates/rdiff-core/src/text.rs`（`SourceText`、编码检测、`DiffOptions` 305 行、`default_output_settings` 392 行）、`diff.rs`（`diff_lines`/`pairwise_align`）、`align.rs`（`AlignRow`、`AlignAnchor`、`align_rows`）、`fine.rs`（`fine_diff`、`changed_ranges`）、`merge.rs`（`MergeDoc`、`choose`/`set_chosen`、`choose_global` 500 行、`set_deltas_to_conflicts` 530 行、`apply_regex_auto_merge` 583 行、`output_lines`、`edit_line`）。
- 测试基线：`cargo test --workspace` 共 70 项（45 core + 19 rdiff 单测 + 6 CLI 集成），`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过。

## 4. 平台/栈能力核实（决定阶段路线）

- **文件拖放**：gpui-pre 0.3.16 提供 `ExternalPaths`（路径集合，`interactive.rs:715`）与元素 `on_drop`（`elements/div.rs:591`），平台 `FileDropEvent` 事件（`interactive.rs:758-782`）；可做文件路径拖放。**未发现**外部纯文本拖放的类型化投递 API；文本输入经 `cx.read_from_clipboard()`（`app.rs:2088`）实现 `Ctrl+V` 粘贴。文本拖入列为未验证探测项。
- **剪贴板**：`App::read_from_clipboard`（gpui-pre `app.rs:2088`）返回 `ClipboardItem`；写剪贴板 v1 已用 `cx.write_to_clipboard`。
- **计时器**：`cx.background_executor().timer(Duration)` + `cx.spawn(...)`（rgit `src/app.rs:752-763` 的用法）；用于 auto-advance 延迟与取消（代次计数）。
- **快捷键**：`cx.bind_keys` / `cx.clear_key_bindings`（gpui-pre `app.rs:2995, 3001`）。注意：`clear_key_bindings` 会清空全局绑定（含 gpui-component 输入框的 Input 上下文绑定），因此快捷键自定义推荐“启动时按设置构造绑定列表（带 Rdiff 上下文）”，不调用清空；修改后重启生效。
- **可调分栏**：gpui-component `h_resizable`/`v_resizable`/`resizable_panel`（`gpui-component/src/resizable.rs:29-34`）。
- **多行编辑引擎**：gpui-component `input` 导出 `InputState`/`TextareaState`/`EditorState`、`Undo`/`Redo`/`SelectAll`、`LineDecoration`/`LineDecorationCollection`/`LineDecorationProvider`、`GutterDecoration`、`RangeDecoration`（`gpui-component/src/input/mod.rs:33-46`）；gpui-base `InputEvent::{Change, PressEnter, Focus, Blur}` 与 `InputEditsEvent`（编辑批次 + 每步 Rope 快照，`gpui-base/src/input/base/state.rs:145-166`）；装饰集合 API 见 `gpui-base/src/input/editor/decorations.rs:233-467, 893-1035`。→ S4 推荐路线的基础，但仍需 spike 验证行装饰/同步映射。
- **文本换行**：gpui-pre 文本系统有 `LineWrapper`（`text_system/line_wrapper.rs:30,77`）、`WrappedLineLayout` 与 `layout_line`（`text_system/line_layout.rs:805,874`）；可用于 S5 同步折行（按 (行文本, 宽度, 字体) 缓存）。
- **组件**：gpui-component 有 `dialog`、`setting`、`select`、`combobox`、`menu`、`color_picker`、`popover`、`checkbox`、`switch`、`tooltip` 等模块（`src/` 目录列表），支撑 S3/S7 选择器与设置面板。
- **打印**：gpui-pre/gpui-component 无原生打印 API。→ S6 推荐「生成自包含 HTML 对照视图 + 系统默认浏览器打开/打印」，HTML 生成器纯函数可测；原生打印对话框列为不在范围/未验证。
- **i18n**：crates 缓存有 `rust-i18n 4.2.4`（rgit 已使用同生态）；S7 引入 `locales/zh-CN.yml`、`locales/en.yml`。
- **窗口几何**：`Window::viewport_size()`（gpui-pre `window.rs:3551`）可在关闭/渲染时读取尺寸；`WindowBounds` 可恢复尺寸。
- **编码**：`encoding_rs` 支持 UTF-8/UTF-16LE/BE 与遗留编码（GBK/GB18030/Shift_JIS/windows-1252 等），不支持 UTF-32 → S3 编码列表限定其支持范围，UTF-32 维持现有回退（记录限制）。

## 5. 设计决策与理由（拟议，用户可在实施前调整）

1. **会话槽位化（S1）**：把 `TextSession.sources: Vec` 重构为 `inputs: [Option<SourceText>; 3]` + `output: Option<PathBuf>` + 每槽位来源（文件/内存）与显式 diff/merge 模式；空槽在 UI 显示占位；≥2 输入才计算对齐；`--auto` 无头契约保持（有 `-o` 且无冲突时照旧，不涉及 GUI 槽位）。
2. **注释忽略（S2）**：在 `normalize_key` 层面剥离 C/C++ 注释（`//`、`/* */`，处理字符串/字符字面量），并沿用 KDiff3 的“纯注释行视为空白类”语义参与空白冲突标记与默认解决；不引入完整 C 语法解析，边界写入文档与测试。
3. **摘要列（S2）**：在自绘输入窗格左侧增加固定窄列（约 18px）绘制色块/字母/棋盘格/缺行断线；不改变行号逻辑（行号整体右移）。
4. **确认机制（S2）**：集中 `has_manual_changes()` + `confirm_modified(action)` 弹层；所有可能导致重算/丢失编辑的用户动作统一走该入口，避免各阶段遗漏。
5. **输出编辑器（S4）**：推荐把输出区升级为可编辑多行文本（gpui-component 编辑引擎 + 行/边栏装饰映射 MergeDoc），以获得任意选区、剪贴板、撤销、插/删行；冲突占位行**只读且未解决时不可保存**（编辑不能静默解决冲突）。若 spike 不成立，回退“结构化行内就地编辑 + 命令/撤销栈”，验收要求不变。
6. **Word wrap（S5）**：采用 GPUI 文本排版折行 + 行高缓存；所有几何计算（绘制、点击、滚动、导航、概览）统一走 `RowMetrics`，避免保底近似换行导致跨栏错位。
7. **打印（S6）**：HTML 导出 + 浏览器打印；不引入平台打印机驱动。
8. **快捷键（S7）**：按键映射存设置，启动时绑定（带 Rdiff 上下文），不调用 `clear_key_bindings`；修改后重启生效。
9. **语言（S7）**：`rust-i18n`，默认 zh-CN，可切 en；切换后重启生效（或即时切换若 API 安全，实施时记录）。
10. **Kdiff3 有而本计划明确不做**：Try Hard（`similar` Myers 本身精确最小，无贪心截断，无对应开关；记录差异）、Diff3AlignBC（本实现始终做 B/C 间隙对齐）、保留回车选项（旧代码中已注释）、P3 项。

## 6. 尚待探测/未验证

- S1：外部编辑器纯文本拖入（GPUI 仅有文件路径拖放类型）→ 失败则仅保留 `Ctrl+V` 粘贴。
- S4：gpui-component 编辑器行装饰/边栏/编辑批次与 MergeDoc 同步的实际可行性（spike）。
- S5：word wrap + 虚拟化在 10k+ 对齐行下的交互表现（记录数据，不设未经验证的硬阈值）。
- S6：真实打印机输出（不在范围）；浏览器打印/存储 PDF 视为完成证据。
- S7：即时语言切换与 gpui-component 组件内置文案的本地化边界（组件内置字符串是否跟随；若不可控，记录为限制）。
- 跨平台（Linux/macOS）仍不在本机验证范围。
