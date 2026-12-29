# rdiff 现代化 UI 改造（现代中性工作台）

## 当前状态与下一步

- 阶段：**全部完成**（2026-12-29 用户授权「按计划实施，记得及时commit」）。阶段 1（`21d5c1ce21`）、阶段 2（`30d16f1585`）与阶段 3（视觉验收/截图/最终回归）均已完成并验收，详见 [progress.md](progress.md)。
- 已确认方向（用户回答）：
  - **布局**：`workbench` —— 窄标题栏 + 统一图标工具栏；合并模式显示上下文操作条；低频操作收进「更多」菜单。
  - **风格**：`modern-neutral` —— 8px 圆角、细边框、柔和 hover/选中底色、Lucide 图标；亮/暗主题一致并尊重现有自定义颜色。
  - **范围**：`chrome-only` —— 保留现有输入窗格 / 输出区 / 概览条几何、拖拽、快捷键与全部功能，只重做界面框架与控件（标题栏、工具栏、窗格头、查找条、状态栏、空态、弹层、toast）。
- 下一步允许动作：无待实施项；R1–R6 已满足（真实窗口亮/暗、中文/English、1000×640、菜单/弹层截图与全量测试），仅 OS 文件对话框、物理打印与 Linux/macOS 等原有未验证项保持记录。
- 过程与验证记录写入同目录 [progress.md](progress.md)；设计依据与代码现状见下文「现状与依据」。

## 现状与依据

当前界面全部为文字按钮堆叠，缺少图标、层级和空间分组：

- `crates/rdiff/src/ui/app.rs:4102` `render_title_bar`：标题栏显示 `rdiff`、模式/输出路径和整段快捷键提示文字。
- `crates/rdiff/src/ui/app.rs:4147` `render_command_bar`：单行 `h-9` 内放 20 余个 `.small().label(...)` 文字按钮（打开/粘贴/重载/保存/另存/合并视图/上一个/下一个/查找/当前/首个/末个差异/选项/设置/显示空白/添加手动对齐/清除手动对齐/主题）。
- `crates/rdiff/src/ui/app.rs:4322` `render_merge_bar`：合并模式再堆一整行文字按钮（未解决计数、已解决/空白文字、当前组、采用 A/B/C、全局选择、自动解决、拆分/合并差异、全部设为冲突、自动前进、正则输入、应用正则）。
- `crates/rdiff/src/ui/app.rs:4450` `render_pane_header`：角色点 + 字母 + 文件名 + 编码下拉 + 行尾文本 +「更换」「清空」文字按钮，全部小字号平铺。
- `crates/rdiff/src/ui/app.rs:4622` `render_overview`、`4840` `render_workspace`、`5027` `render_empty_state`、`5099` `render_status_bar`：工作区几何/拖拽已稳定；空态只是居中文字 + 文字按钮 + 单行最近文件文本；状态栏是长字符串 + 两个文字按钮。
- `crates/rdiff/src/ui/app.rs:5999` 起设置面板与 `render_modal`（`6926`）等弹层为文本行 + 普通按钮堆叠；`find` 条、打开弹层、统计、确认弹层、toast 也复用同一套朴素样式。
- 可用能力（无需新增外部依赖）：
  - `crates/rdiff/Cargo.toml` 已启用 `gpui-kit` 的 `component` + `assets`；`crates/rdiff/src/ui/mod.rs:42` 已注册 `gpui_kit::assets::Assets`。
  - `gpui-kit-assets` 0.13.0 自带约 1830 个 Lucide SVG 图标（`IconName` 编译期目录），可通过 `gpui_component::icon::Icon` / `IconName` 使用。
  - `gpui-component` 0.13.0 提供 `Button`（`icon`/`tooltip`/`compact`/`ghost`/`toggled`/`dropdown_caret`）、`TabBar`（`segmented`/`pill`/`underline`）、`Switch`、`Select`、`Popover`、`Menu`、`Kbd`、`Tooltip` 等，实施前按 0.13.0 实际 API spike 确认。
- 既有约束：
  - 用户此前明确「不用切换标签页」；保持单窗口工作台，不引入文档标签页。
  - `crates/rdiff/src/ui/app.rs` 的 `rust-i18n` 词典测试要求 `app.rs`/`export.rs` 中所有界面字面量在 `crates/rdiff/locales/en.yml` 有条目且英文无中文残留（新增 tooltip、菜单项、空态、弹层文案必须同步补词）。
  - 现有无头 GPUI 测试大量按元素 id（如 `open-btn`、`save-btn`、`choose-A-btn`、`pane-replace-0`、`print-btn`、设置页 id 等）和部分文字 label 断言；重构必须保留 id/行为，确需改结构时同步更新断言而不是静默删测试。
  - 主题/自定义颜色经 `ui/paint.rs::palette` 传入画布；字体族/字号影响折行缓存与点击换算，本次不改其数据流。

## 已确认决策

| 决策 | 结论 | 来源 |
|---|---|---|
| D1 顶栏与操作区 | 窄标题栏 + 统一图标工具栏；合并模式显示上下文第二行；低频操作收进「更多」菜单 | 用户回答（layout=workbench） |
| D2 视觉风格 | 现代桌面中性风：8px 圆角、细边框、柔和 hover/选中底色、Lucide 图标；亮/暗一致并尊重自定义颜色 | 用户回答（style=modern-neutral） |
| D3 改造范围 | 仅重做界面框架与控件；保留窗格/输出/概览几何、拖拽、快捷键、全部功能 | 用户回答（scope=chrome-only） |
| D4 依赖与契约 | 不新增外部依赖（复用已启用的 gpui-kit component/assets）；不改变 diff/merge 算法、设置 schema、CLI 契约 | 现状与既有契约 |
| D5 实施路线可调整 | 组件 API 细节与具体排版可在阶段内调整，但下表的用户可见结果与验收必须满足 | 本计划 |

## 设计规范

### 整体结构与层级

```text
┌ TitleBar（保留 gpui-component 窗口控件/拖拽区）────────────────────────────┐
│ [◆ rdiff]  [Diff]  src/main.rs ↔ src/main.rs        5 个差异  [◐] [⚙]      │ 44px
├ Command toolbar ─────────────────────────────────────────────────────────┤
│ [📂 打开] [💾 保存*]  │ [↑][↓] [查找]  3/12▾ │ [合并视图] [空白] [选项] [⋯] │ 46px
├ Find bar（Ctrl+F 时显示，紧凑浮层/条）────────────────────────────────────┤
│ [🔍 查找] [Aa] 1/8  [‹][›][×]                                            │ 36px
├ Merge bar（仅合并模式）──────────────────────────────────────────────────┤
│ [未解决 2] [已解决 1] · [采用 A][采用 B][采用 C] │ [全局选择…] [自动解决]  │ 44px
│ [拆分差异][合并差异][全部设为冲突] [自动前进]        [正则输入][应用]       │
├ Workspace（保持现有窗格/输出/概览几何与拖拽）─────────────────────────────┤
│ pane header 34px: [● A] src/base.rs   [UTF-8·自动 ▾] [LF] [换文件][清空]    │
│ pane content / overview / output editor（不改几何）                       │
├ Status bar ──────────────────────────────────────────────────────────────┤ 28px
│ [DIFF] 行 3/120              [5 差异] [UTF-8] [LF]  │ [导出 HTML][统计]     │
└──────────────────────────────────────────────────────────────────────────┘
```

### 设计令牌（`ui/style.rs` 或等价模块，集中定义）

- 间距：4 / 8 / 12 / 16 / 24 px；工具栏左右 padding 12px，组间用 1px 竖分割线 + 8px gap。
- 圆角：控件 6px，卡片/面板 8px，模态框 12px，pill 9999。
- 高度：TitleBar 44px，工具栏 46px，合并条 44px，窗格头 34px，查找条 34px，状态栏 28px；常规控件 30–32px，紧凑控件 26–28px，图标按钮 28×28 或 30×30。
- 字号：界面正文 12px，次要说明 11px，标题/品牌 13–14px；沿用现有字体设置仅作用于代码画布，不改变界面字体体系。
- 图标：Lucide 14–16px，线性图标与文字间距 6px；纯图标按钮必须有 tooltip（含快捷键提示，如 `上一个差异 (Shift+F8)`）。
- 颜色：一律取 `gpui_kit::component::Theme` token（`background`/`muted`/`popover`/`border`/`primary`/`danger`/`success`/`warning`/`muted_foreground` 等）或 `paint::palette` 的语义色；hover 用 `tint(primary, 0.08)` 或主题 `accent`，选中/激活用 `tint(primary, 0.14)` + 主色文字，不再散落硬编码色值。自定义颜色仍只覆写 diff/merge 语义色，不破坏 chrome 对比度。
- 交互态：所有可点击按钮具备 hover、active、disabled、toggled 四态；禁用态保持可读但明显降透明度；图标按钮保持 28px 点击热区，不靠细边框。

### 各区域具体设计

1. **标题栏（保留 `TitleBar` 外壳）**：`TitleBar::new()` 保留窗口拖拽/最小化/最大化/关闭能力；内部左侧品牌图标（Lucide `GitCompareArrows`/`FileDiff` 等，放在 24px 圆角 accent 底片上）+ `rdiff` 字样 + 模式小徽章（`DIFF`/`MERGE`）；中间显示当前输入名/输出路径（单行 truncate，附 tooltip 显示完整路径）；右侧未保存状态用暖色小圆点/「未保存」chip，随后主题（`Sun`/`Moon`/`Monitor`，tooltip 显示当前模式）与设置（`Settings`）纯图标按钮。移除标题栏里的整段快捷键说明，快捷键改为各按钮 tooltip + 设置快捷键页。
2. **命令工具栏**：按功能分组（组间 1px 竖线）：
   - 文件组：`打开…`（图标+文字，保留 `open-btn`）、`保存`/`保存*`（图标+文字，primary，保留 `save-btn`）、`另存为`（图标，tooltip）、`粘贴输入`/`重载` 移入「更多」菜单或保留为工具图标（实现时按宽度测试定，保证 1000px 不溢出）。
   - 导航组：上一个/下一个差异为两个图标按钮（`ChevronUp`/`ChevronDown` 或 `ArrowUp`/`ArrowDown`，tooltip 带 `Shift+F8`/`F8`）；查找为图标按钮（`Search`，`Ctrl+F`）；当前/首个/末个差异合并进一个「差异计数」分段/下拉按钮（如 `3/12 ▾`，内部菜单保留当前/首/末三项，保留原按钮动作语义与可点击路径）。
   - 视图/模式组：合并视图切换用带 `GitMerge` 图标的 toggled 按钮（保留 `merge-toggle-btn`）；显示空白用 `Pilcrow`/`Eye` 图标 toggled 按钮（保留 `whitespace-btn`）；选项用 `SlidersHorizontal` 图标按钮（保留 `options-btn`）；「更多」用 `Ellipsis` 图标按钮打开菜单（保留 `more-menu-btn`，菜单项保留原动作与快捷键提示）。
   - 「更多」菜单收纳低频操作：手动对齐添加/清除（带禁用态，原 `manual-add-btn`/`manual-clear-btn` id 保留在菜单项）、以及未在主栏展示的粘贴/重载/另存为等；所有动作点击后走原有 handler 与确认逻辑，菜单点击外部/Esc 关闭并把焦点还给根容器。
3. **合并上下文操作条**（仅 merge 模式，保留现有 `render_merge_bar` 行为）：
   - 左侧冲突摘要用紧凑 stats：未解决冲突（`danger` pill，0 时 `success`）、已解决、空白冲突（普通 muted 数字 + tooltip 解释）；不再拼长句。
   - 当前组操作：`采用 A / B / C` 做成带角色色点的分段按钮（保留 `choose-A-btn` 等 id 与 `Alt+1/2/3` tooltip），A/B/C 在不足三路时隐藏第三项；`全局选择…` 保留按钮（`global-menu-btn`）。
   - 右侧工具组：`自动解决`（保留 `auto-solve-btn`）、`拆分差异`/`合并差异`（保留原 id）、`全部设为冲突`（保留 `deltas-to-conflicts-btn`）、`自动前进` toggled（保留 `auto-advance-btn`）；正则输入用带 `Regex` 前缀图标的紧凑输入框 + `应用正则` 图标/按钮（保留 `apply-regex-btn`）。窄宽度下该条允许换行/横向分组，不裁切控件。
4. **查找条**：输入框加 `Search` 图标，`Aa` 做成 26px pill；命中计数做成轻 pill；上一个/下一个/关闭为图标按钮（保留原 id 与行为）；背景用 `surface` + 细边框 + 8px 圆角，与工作区形成轻微层次。
5. **窗格头**：34px 高度，背景 `muted`/surface 轻分层；左侧角色徽章（彩色圆点 + `A/B/C`，保留 `pane-*` 相关可点击元素）；文件名主文字 + 截断；编码下拉改成带 `ChevronDown` 的紧凑 chip（保留 `pane-encoding-btn-{side}` 等 id）；行尾用 `LF`/`CRLF` 小 pill；`更换`/`清空` 改为 `FilePenLine`/`X` 图标按钮 + tooltip（保留 `pane-replace-{side}`/`pane-clear-{side}` id）。空占位窗格用图标 + 标题 + 说明 + 主按钮（保留 `placeholder-paste-{side}`）。
6. **工作区/输出区**：几何、`RowMetrics`、拖拽分隔条、概览条、输出编辑器行为保持不变；仅统一分隔条 hover 高亮、输出区 header 控件为 chip 样式、画布外框与标题区视觉衔接。概览条保留现有宽度和点击命中几何（不改 `OVERVIEW_WIDTH` 等计算）。
7. **状态栏**：左侧模式 pill + 当前行/总行（`行 3/120`），空态/二进制保留原意；右侧把差异/冲突计数、输出编码、行尾分别做成紧凑 chips（保留所有信息），`导出 HTML`/`统计` 改为图标按钮 + tooltip（保留 `print-btn`/`stats-btn` id，图标可用 `FileDown`/`BarChart3`）；去掉已不再需要的常驻「↑↓/PgUp/PgDn 导航」长文字，改由 tooltip/快捷键页承载。
8. **空态**：居中 420–460px 卡片（轻边框 + 8px 圆角 + `popover`/`surface` 背景），依次为品牌/文件图标、标题 `rdiff`、一句说明、主按钮 `打开文件…`（`FolderOpen` 图标，保留 `empty-open-btn`）+ 次按钮 `粘贴剪贴板`（`ClipboardPaste` 图标，保留 `empty-paste-btn`）、最近文件列表（每项文件图标 + truncate 路径 + 打开 affordance，保留 `recent-empty-{path}` id）、底部拖放提示。无最近文件时不渲染空列表占位。
9. **弹层与 toast**：
   - 统一 `modal_shell` 原语：遮罩、12px 圆角、`border` 1px、`popover`/`background` 背景、可选 shadow（先确认 gpui 0.3.16/组件 API 支持）、最大高度与内部滚动；标题行含 icon + 标题 + 右上角 `X` 关闭图标按钮（保留原关闭按钮 id），正文 16–20px padding，底部按钮右对齐且主操作在右。
   - 应用到全部弹层：打开弹层（槽位选择、输出选择、最近）、选项、全局选择、未保存确认、关闭确认（放弃用 danger）、行尾确认、统计、设置五页；设置页签用分段/下划线 TabBar 或现有按钮重排为 tab 样式（保留现有 tab id 与全部设置项）；开关统一 Switch/复选行；颜色行使用圆角色块 + hex Input + 默认按钮；快捷键页键位用 `Kbd` 样式；确认弹层信息层级清晰（标题、正文、危险操作警示）。
   - toast 用圆角胶囊卡片 + 图标 + 阴影/边框，位于状态栏上方居中。
10. **国际化与标识**：所有新增可见文案（tooltip、菜单、空态说明、状态词、按钮 tooltip）用 `tr/trf` 并在 `locales/en.yml` 增加英文；保留既有元素 id，新增 `more-menu-btn`、菜单项等稳定 id 以便无头测试。

## 结果与验收

| 编号 | 用户可见结果 | 验收证据 |
|---|---|---|
| R1 | 顶栏/工具栏不再是一排文字按钮；图标 + tooltip + 分组清晰，主操作（打开/保存）有明确层级；1000×640 最小窗口不溢出、不遮挡 | 无头渲染帧断言关键 id/元素存在与点击；真实窗口 1000×640 截图（不可用则记录环境限制并给出无头证据） |
| R2 | 所有原命令仍可从界面触达（含被收进「更多」的粘贴/重载/另存/手动对齐等），禁用/选中态正确，点击行为与快捷键不变 | 既有无头 GPUI 交互测试更新/通过；新增「更多」菜单打开、菜单项点击、Esc/外点关闭、手动对齐禁用态测试 |
| R3 | 合并上下文条、窗格头、查找条、状态栏、空态、toast 视觉统一且信息完整；合并冲突计数/角色选择/正则/自动前进可用 | 合并/查找/状态/空态相关既有测试通过；新增 id/状态断言与无头渲染帧 |
| R4 | 所有弹层（打开/选项/全局/确认/统计/设置）使用统一 modal 外壳与控件层级，行为、焦点、Esc、确认逻辑不变 | 设置/选项/打开/确认/统计既有测试通过；弹层标题/关闭按钮/页签结构断言 |
| R5 | 亮/暗主题、自定义颜色、中文/English、1000×640 下无硬编码错色/裁切/中文残留 | `cargo fmt --check`、clippy、`cargo test --workspace` 全绿；词典覆盖测试通过；亮/暗/英文截图与最小尺寸检查 |
| R6 | diff/merge 引擎、布局几何、拖拽、滚动命中、设置 schema、CLI 行为无回归 | 全量测试通过；无引擎/CLI/设置结构变更 |

**验收结论（2026-12-29）**：R1–R6 全部满足。R1/R3/R5 由真实窗口亮/暗、中文/English、1000×640 截图与无头可见性测试证明；R2 由菜单/差异计数/采用与保存的真实交互、既有快捷键测试及 `modern_chrome_menus_tooltips_and_states` 证明；R4 由真实设置弹层截图、无头弹层 X/关闭断言与既有确认/选项/统计/打开/设置测试证明；R6 由全量 `cargo test --workspace`（108+8+60）、`cargo fmt --check`、clippy 与既有 `--auto`/CLI 回归证明。证据与未验证项见 [progress.md](progress.md)。

## 推荐路线与工作包

### 阶段 1：设计基础与组件原语

- 新增 `crates/rdiff/src/ui/style.rs`（或 `theme.rs`）：集中尺寸、圆角、间距、颜色 helper 与语义原语：
  - `surface_card`/`toolbar_group`/`divider_v` 等布局 helper；
  - `icon_button(id, icon, tooltip, toggled/disabled)`、`label_button(id, icon, label, variant)`、`chip/pill`、`menu_item`、`modal_shell`（先做 spike 验证 `gpui_component::button::Button::icon/tooltip`、`Icon::new(IconName::...)`、`Popover`/`Menu`/`Tooltip`/`Kbd`/`TabBar` 在 0.13.0 的确切签名及无头窗口中的行为；无法直接复用时用轻量自绘 wrapper，仍使用 Lucide 图标与主题 token）。
  - 图标语义映射集中定义（打开/保存/另存/粘贴/重载/上一下一差异/查找/合并/空白/选项/更多/主题/设置/导出/统计/窗口/关闭等），使用编译期存在的 `IconName` 变体，避免散落字符串。
- 先做最小 spike（编译 + 一个无头窗口渲染 frame），确认图标不空白（`with_assets` 已注册）与 Popover/Tooltip 层级；记录任何 API 调整到 `progress.md`。
- 验收：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check`；新增原语的最小无头测试（按钮图标/禁用/tooltip 文案存在）。

> **状态（2026-12-29）**：阶段 2 已完成（合并条/查找条/窗格头/输出头/状态栏/空态/binary notice/toast/全部弹层统一 + Switch 设置控件 + 英文词典 + 2 项现代 UI 无头测试；验证见 [progress.md](progress.md)）。

### 阶段 2：界面框架与控件重做

按依赖顺序修改 `crates/rdiff/src/ui/app.rs`（必要时在 `ui/paint.rs` 调整输出/概览的画布外框样式，不改几何）：

1. **标题栏 + 命令工具栏 + 更多菜单**：替换 `render_title_bar`/`render_command_bar` 的文本平铺；加入分组、图标、tooltip、模式徽章、路径截断、主题/设置图标按钮、差异计数下拉与「更多」Popover/Menu；保留原 id 与 handlers；处理菜单关闭/焦点恢复。
2. **合并上下文条**：重排 `render_merge_bar`；保留 `choose-*`/`global-menu-btn`/`auto-solve-btn`/`split-diff-btn`/`join-diff-btn`/`deltas-to-conflicts-btn`/`auto-advance-btn`/`apply-regex-btn` 与正则输入行为；窄宽度布局检查。
3. **查找条 + 窗格头 + 状态栏 + 空态 + toast**：按设计规范替换控件样式；保留编码/行尾下拉交互与 id、`pane-*` id、`print-btn`/`stats-btn`、`empty-*`/`recent-empty-*`、查找条 id；空态最近列表纵向卡片行。
4. **弹层统一**：引入 `modal_shell` 应用到 `render_open_modal`、`render_options_modal`、`render_global_menu`、`render_close_confirm`、`render_confirm_modified`、`render_line_ending_confirm`、`render_stats_modal`、`render_settings_modal` 及 `find`/toast；保留所有交互逻辑与 id；确认/危险操作视觉区分；设置内部控件改为 Switch/chip/色块/页签样式（不改变设置字段与行为）。
5. **本地化**：同步 `crates/rdiff/locales/en.yml`；新增 tooltip/菜单/空态/弹层字面量全部进 `tr/trf`；运行词典覆盖测试。
- 验收：阶段 2 完成后运行 `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、相关无头 GPUI 测试，再补全所有受影响的测试断言（更新因菜单收纳而改变点击路径的测试，保留行为断言）；不删减功能或静默跳过失败测试。

> **状态（2026-12-29）**：阶段 3 已完成（真实窗口亮/暗/中文/English/1000×640、更多与差异菜单、设置/选项弹层、空态与保存后截图验收；替换 `docs/screenshots/` 四张截图；最终 `cargo fmt --check`、clippy、`cargo test --workspace` 全绿；见 [progress.md](progress.md)）。

### 阶段 3：视觉验收、文档与回归

- 真实窗口验收（若桌面会话可用）：用样例 2 文件 diff / 3 文件 merge 分别检查亮/暗主题、中文/English、1000×640 与默认 1320×880，截图保存到临时/验收记录；检查标题栏拖拽/最小化/最大化/关闭、tooltip、菜单、弹层焦点、弹窗 Esc、toast。
- 无头验收（桌面锁定时的替代证据）：`window.render_frame` 覆盖空态、diff、merge、查找条、各弹层；交互测试覆盖更多菜单、差异跳转菜单、图标按钮、状态 chips、主题/语言切换；确认无 panic/布局断言失败。
- 文档：`README.md` 更新界面章节/快捷键说明（若按钮位置改变但快捷键不变，说明「更多」菜单入口）；`docs/architecture.md` 增加 `ui/style.rs` 与图标/modal 原语说明、测试清单；`progress.md` 记录截图/测试/环境限制。
- 最终全量：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`；git 临时场景回归（difftool/mergetool 命令与 `--auto` 不受影响）；每个阶段独立 commit。

## 风险与技术验证点

- **组件 API 版本差异**：`gpui-component` 0.13.0 的 Button/Tooltip/Popover/Menu/TabBar API 可能与预期不同；阶段 1 先做编译 spike，若内建组件不适合无头测试或层级不可控，回退到自绘轻量原语（仍用 Lucide `Icon` + 现有 Button/Input + 主题 token），不新增外部依赖。
- **图标目录**：只使用 `gpui_kit_assets::IconName` 实际存在的变体；用编译错误/Metadata 验证名称，避免运行期空白图标。
- **测试选择器与弹出层**：大量无头测试直接 `window.click("id")`；把动作移入 Popover 后需先打开菜单再点击，或保留同 id 的菜单项并更新测试路径。先盘点 `#[gpui_kit::test]` 中依赖旧按钮位置/文字的断言，再改 UI，避免大面积返工。
- **标题栏窗口控件**：不要用自绘 `div` 替换 `TitleBar` 外壳而丢失 Windows 拖拽/最小化/最大化/关闭；内部自定义内容保留 `TitleBar::window_options()` 与 `TitleBar::new()` 的窗口控制区。
- **焦点与根级事件**：根容器有 `track_focus`、拖拽/鼠标处理与全局 action；图标按钮/菜单/弹层必须正确阻止冒泡、关闭后把焦点还回根容器，避免破坏输出编辑器输入与快捷键。
- **无头可测性**：tooltip 悬停和 Popover 需要 GPUI 事件时序；优先保证元素 id/可点击性可测试，tooltip 文案通过组件属性或测试 helper 断言，必要时把 tooltip 文本抽成纯函数测试。
- **i18n 词典测试**：新增任何中文/英文界面字面量都会触发 `locale_dictionary_covers_ui_literals_and_english_has_no_chinese`；保持 `tr/trf` 用法一致，英文翻译不含中文。
- **范围控制**：不触碰 `rdiff-core`、diff/merge 算法、`settings.rs` schema、`cli.rs` 行为、`RowMetrics`/布局比例计算；只改 chrome 与控件原语。

## 验证与停止条件

- 每阶段结束：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、该阶段相关测试/无头渲染检查；阶段验收结果写入 `progress.md` 并提交。
- 失败处理：若测试因 UI 结构变化失败，先确认行为期望是否未变；行为未变则更新选择路径/断言，行为变化须回到设计确认，不跳过、不降级。
- 无法验证项：桌面会话锁定导致真实窗口截图/窗口按钮鼠标拖拽/桌面快捷键无法实测时，明确标记「未验证」，提供无头 GPUI 渲染帧、事件测试与编译期图标检查作为替代证据，不伪称已验证。
- 停止条件：R1–R6 全部满足或明确标记未验证；所有新增/变更文案中英文齐全；不再有未完成工作包；全量检查通过。若出现需要用户决定的新取舍（例如是否改动工作区布局），先停下来提问。
