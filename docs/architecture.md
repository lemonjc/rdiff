# rdiff 架构

## Workspace

```
crates/
  rdiff-core/        纯逻辑引擎（无 GPUI / 无窗口）
    src/text.rs      编码/行尾/行切分/二进制检测/比较选项/输出序列化
    src/diff.rs      成对行 diff（similar Myers）+ 成对对齐元素
    src/align.rs     两路/三路对齐、手动对齐锚点与校验
    src/fine.rs      行内字符级 fine diff 与高亮区间
    src/merge.rs     合并结果分类、合并组模型与选择/全局/正则/编辑/渲染
  rdiff/             二进制：CLI + 无头 --auto + GPUI 界面
    src/cli.rs       KDiff3 / git 兼容参数解析
    src/engine.rs    文件加载、对齐/合并准备、--auto 无头写输出、.orig 备份
    src/config.rs    --cs Key=Value 映射、--confighelp 与配置键表
    src/search.rs    多窗格字符范围查找与高亮映射
    src/export.rs    自包含 HTML 对照视图（按 locale 输出）与浏览器打开
    src/stats.rs     文本/二进制会话统计（行数、字节、相等性、冲突）
    src/shortcuts.rs 可重绑全局快捷键定义与纯函数绑定规格
    src/settings.rs  %APPDATA%/rdiff/settings.json（外观/编辑器/语言/快捷键/颜色）
    src/syntax.rs    syntect + two-face 语言识别、scope→语义类别、跨行字符 spans（无 GPUI 依赖）
    locales/         rust-i18n 文案（zh-CN.yml 中文回退、en.yml 英文词典）
    src/editor.rs     OutputEditor：输出区扁平编辑、选区、撤销/重做快照（纯逻辑）
    src/row_metrics.rs RowMetrics / InputWrapStore / OutputWrapStore：变高行几何与折行缓存
    src/view_model.rs 渲染用投影（InputModel / OutputModel，可单测）
    src/ui/mod.rs    应用启动、主题、窗口图标与资产（`AllAssets` 完整 Lucide 图标目录）
    src/ui/style.rs  视觉令牌（高度/圆角/颜色 tint）、语义图标映射、原创品牌图标 helper、图标按钮/pill/菜单项/对话框外壳原语
    assets/          应用图标（`rdiff.svg` 母版、`rdiff-mark.svg` 单色版、`rdiff-256.png`、`rdiff.ico`、`rdiff.rc`）
    build.rs         Windows 下嵌入资源 ID 1 的 exe/窗口/任务栏图标
    src/ui/paint.rs  canvas 自绘：输入对齐窗格、概览条、输出窗格
    src/ui/app.rs    RdiffApp：状态、交互、快捷键、弹层、保存/关闭
docs/architecture.md
```

## 核心数据流

1. `SourceText` 读取字节：BOM/UTF-8 试探/`chardetng`+`encoding_rs` 回退识别编码；记录行尾风格（LF/CRLF/CR/Mixed/None）并归一化为 `\n`；按行切分（空文件 0 行）；解码文本含 `\0` 视为二进制。`SourceText::reload_with_encoding` 保留原始字节并按显式编码重新解码（匹配 BOM 剥离并记录 `bom`/`encoding_had_errors`）；`encode_text` 按编码与 `bom` 标志序列化。
2. `diff_lines` 用归一化行键（默认忽略空白，可选忽略大小写/数字/C++ 注释）做 Myers diff，输出 `DiffStep { equal, remove, add }` 列表；`pairwise_align` 将其展开为 `PairOp`（改动块内按位置配对，多余行单独成行）。`ignore_comments` 在 `line_keys` 中跨行维护 `/* */` 状态并跳过字符串/字符字面量。
3. 三路对齐（`align_rows`）：
   - A–B 与 A–C 分别做成对对齐；
   - 沿 A 的行轴合并：每个 A 行同时带上它在 B、C 中的配对行（缺失为 None）；
   - A 行之间的“间隙”中，只存在于 B 与只存在于 C 的插入行用 B–C diff 互相对齐（相同行对齐到一起）；
   - `AlignRow` 记录 A/B/C 行号、空白不敏感相等标志、纯空白行标志与三对行内 `FineDiff`；
   - 手动对齐锚点把三个文件切成独立片段，锚点区间按行号 zip，片段递归对齐。
4. `fine_diff` 对文本不同的行做字符级 Myers diff：只有存在连续 ≥4 个相等字符时才保留细粒度差异，否则整行高亮；超长行降级为整行。
5. `classify_row` 复刻 KDiff3 `mergeOneLine` 的结果类别（A 为 base：仅 B/仅 C 改动、双方相同修改、双方不同修改冲突、删除/新增/修改组合等共 14 种），并标记空白冲突（行键相等仅因空白/忽略选项不同，或三侧均纯空白）。
6. `OutputSettings` 由 `default_output_settings` 计算（A 的编码/BOM 与主导行尾；A 无行尾回退到 B/C；`Mixed` 归一到 LF），并携带 `line_ending_conflict`（任一输入 `Mixed` 或存在多种非 `None` 行尾）。GUI 的 `Session` 记录输出编码选择（自动 / 来自某输入 / 指定编码）与行尾选择（自动 / LF / CRLF / CR），在 `refresh_output_settings` 覆盖默认值。
7. `MergeDoc` 把连续同类行组合为 `MergeGroup`（Stable / Delta / Conflict），并提供行级编辑原语 `set_line_text` / `insert_line` / `delete_line`（冲突占位与未解决冲突组拒绝修改；删除到空的分组不产生输出行）：
   - 自动合并：Stable 保留 A 行；Delta 采用自动来源（B/C）；Conflict 生成占位行，未解决时 `output_lines()` 返回 `Err(未解决数)`；
   - `choose` 切换当前组来源（再次点击取消；清空选择回到冲突），`set_chosen` 直接设置来源（支持 A+B 顺序拼接），`choose_global` 按作用域（全部/未解决/仅空白冲突）重置并全局决定，`reset_auto`、`set_deltas_to_conflicts`；
  - `apply_regex_auto_merge`：`^(?:pattern)$` 整行匹配冲突组首行（A、B、三路时 C，缺失侧按空串），匹配则组采用 C（两路 B），多行组在首行后拆分；
  - `split_at_row_bounds` 在选区首行前与末行后切开所在合并组并保留已有输出行/编辑/删除；`join_groups` 把选区触及的多个组合并为一个未解决冲突占位组；两者使 `has_manual_changes` 为真并受统一确认/保存门禁保护；
  - `edit_line` 修改/拆分输出行并标记 edited；
   - `output_lines` / `render_text` 生成合并结果，编码与行尾由 `OutputSettings`（默认取 A）决定。
8. `engine::open_session` 加载输入并构建 `Session`（rows + 可选 MergeDoc）；`try_auto_save` 实现 `--auto`：无冲突写输出退出 0，有冲突返回 `None` 继续 GUI；二进制相同按 KDiff3 规则选择来源直接复制，不同报错。`--auto` 遇到行尾冲突直接按默认行尾写出，不询问。`engine::write_output` 与二进制 `--auto` 复制在 `create_backup_files` 开启且目标已存在时先复制为 `<输出>.orig`（覆盖旧备份，备份失败中止保存且不改目标）；新建目标不生成备份。
9. GPUI 界面：`InputModel`/`OutputModel` 把 session/doc 投影为渲染模型；`OutputModel` 跳过没有输出行的空分组（未解决冲突仍保留占位行）；`editor::OutputEditor` 在 `MergeDoc` 之上维护扁平输出缓冲的选区（anchor/cursor，UTF-8 字节列）、编辑原语（单行/多行替换、换行拆分、粘贴、Backspace/Delete、插行/删行）与快照撤销/重做（仅快照 `groups`，连续输入合并一步；外部重算调用 `reset` 清理历史并裁剪光标）。
10. 变高几何与折行：`row_metrics::RowMetrics` 保存每行折行段数（`counts`）、高度（`counts × 22px`）与前缀 `tops`，提供 `row_at_y` / `visible_rows` / `scroll_to_show` / `clamp_scroll`（全项目统一行高几何）。`InputWrapStore` 按侧缓存折行段数（键：data_version + 折行宽度，宽度取决于窗格宽度、行号开关与 `paint::input_wrap_width`），合并可见输入侧的最大折行数生成行高；`OutputWrapStore` 同理缓存输出区。折行由 GPUI `TextSystem::line_wrapper` + `wrap_line` 计算，`paint` 的 `prepaint` 阶段在拿到 `bounds` 后更新共享 store 并返回本帧 `RowMetrics`；若合并高度/折行状态变化则 `window.refresh()` 再触发一帧以让先绘制的窗格同步。`paint.rs` 按可变行高绘制折行段、选择/光标（折行后的列↔段映射使用 `wrapped_col_for_point` / `ShapedLine::split_at`）与滚动条（`vertical_scrollbar`/`horizontal_scrollbar` 几何同时用于命中与拖动）。
11. 布局：工作区为自管比例布局——输入区与输出区按 `layout_output_ratio` 用 `flex_grow` 分配垂直空间（合并模式输出区可拖），相邻可见输入窗格按 `layout_pane_ratios` 分配并插入 8px 分隔条（默认 1px 线，悬浮/活动态主色加粗并叠加主色轨道；左右/上下 resize 光标，拖拽期间用绘制阶段 `set_window_cursor_style` 保持光标）；拖动在 root `on_mouse_move` 更新比例、`on_mouse_up` 写盘并刷新以清除活动态。`pane_hidden` 仅跳过窗格绘制与折行高度合并，不改变 alignment/doc/输出；`split_orientation` 切换并排/上下；`show_line_numbers` 控制行号槽宽度与绘制。滚动条在输入窗格与输出区画布内绘制并在 `on_*_click` 中优先命中，拖动通过 root `on_mouse_move` 更新共享 `input_scroll_y`/`output_scroll_y`/`h_offset`；滚轮/Shift+滚轮按像素增量滚动（换行开启时禁用水平滚动）。窗口尺寸在 `should_close` 时记录 `window.viewport_size()` 到设置，启动时恢复居中尺寸。

12. 概览条与变高几何：`InputModel::overview_marks_for` 按标准（变化 + 未解决冲突）或 A↔B / A↔C / B↔C 成对差异输出 `(row, kind)`；`paint_overview` 使用 `InputWrapStore.metrics` 的 `row_top` 与 `total_height` 定位刻度，并用 `input_scroll_y` / 视口高度绘制可见区指示；概览点击按同一 `RowMetrics::row_at_y` 反查行号，保证与自动换行行高一致。
13. 查找、统计与导出：`search::find_all` 遍历 A/B/C 当前行与 `OutputModel` 行（跳过冲突占位），返回按对齐行/侧排序的字符范围命中；`collect_highlights` 生成输入行与输出行的范围表供 `paint_char_highlights` 绘制。`stats::compute_stats` 汇总各输入行数/字节/编码/行尾、两两文本或原始字节相等性、二进制全等状态与合并冲突计数。`export::render_html` 渲染自包含 HTML 对照表（输入列 + 可选合并输出列、转义、语法色/细粒度/行级/冲突/空白样式；语法使用固定浅色语义色板并与 fine 背景组合为同一 span），`write_html_report` 写临时文件并由 `open_in_browser` 调用系统默认浏览器。
14. 自动复制与设置：`auto_copy_selection` 开启时，输入行选区变化把各存在侧文本带 `A:`/`B:`/`C:` 标签写入剪贴板，输出编辑器选区变化复制纯文本；`last_auto_copy_*` 记录上次选区避免重复写入。`create_backup_files` 与 `auto_copy_selection` 持久化于 `Settings`，并在选项弹层「保存与剪贴板」与概览模式一同提供切换。

15. 设置、国际化与快捷键：`settings::Settings` 新增字体族/字号、Tab 宽度/空格/自动缩进、语言、`shortcuts`、`custom_colors`、`ignorable_cmdline_options`；`normalize` 裁剪范围并规范化语言，`reset_defaults` 保留最近列表与配置文件路径。UI 使用 `rust-i18n`：`src/ui/app.rs`/`src/export.rs` 通过 `translate(locale, key)` 动态查词（中文源文案作为回退键，`en.yml` 覆盖全部界面字面量；`locales/zh-CN.yml` 声明回退语言），语言切换通过显式 `locale` 参数立即重绘并更新 Input 占位符与本地化冲突占位。`shortcuts::SHORTCUTS` 定义全局动作 id/默认键/标签，`shortcut_specs` 为纯函数；启动时在 `Rdiff` 上下文用 `KeyBinding::load` + `cx.bind_keys` 生成绑定（不调用 `clear_key_bindings`），`OutputEditor` 固定绑定另含 `OutputTab` 覆盖 Root 的 Tab 焦点导航；快捷键在设置面板捕获后保存，重启生效。
16. 字体与颜色渲染：`InputPaint`/`OutputPaint` 携带 `font_family`/`font_size`，`shape_line`、折行 wrapper、字符宽度、前缀宽度与输出点击列换算全部使用配置字号；wrap 缓存键加入 `font_key`（family+size）触发重算。`paint::palette(cx, &custom_colors)` 在主题 Palette 上应用 `side_a/b/c`、`diff_bg`（覆盖 a/b/c 行背景）、`conflict_bg`、`current_bg`、`ws_delta_bg` 的 `#RRGGBB[AA]` 覆盖，亮/暗主题共用。输出编辑器在 Enter 时复制当前行前导空白（自动缩进开启），Tab 键通过 `OutputTab` action 按 `tab_size` 插入到下一 Tab 停靠点的空格或字面制表符。
17. 界面框架（现代中性工作台）：`ui/style.rs` 集中 `TITLE_BAR_HEIGHT`/`COMMAND_BAR_HEIGHT`/`FIND_BAR_HEIGHT`/`PANE_HEADER_HEIGHT`/`STATUS_BAR_HEIGHT`、`tint`、语义 `icons::*`（Lucide，经 `AllAssets` 解析）、`icon_button`（28px ghost 图标按钮 + tooltip + `accessibility_label`）、`label_button`、`pill`、`divider_*`、`menu_item`（真实 Button，左对齐 + 可选快捷键提示）与 `modal_shell`/`modal_header`/`modal_body`/`modal_footer`/`setting_switch_row`。`render_title_bar` 保留 `gpui_component::TitleBar` 外壳与窗口控件，内部展示品牌图标、`DIFF/MERGE/BIN` 徽章、路径摘要、未保存 pill、主题与设置图标按钮；`render_command_bar` 分组为打开/保存（图标+文字）、粘贴/重载/合并视图/上下差异/查找/空白/选项/更多（图标或图标+文字）、`render_delta_menu`（`当前/总数 ▾` + 首/当前/末差异）与 `render_more_menu`（另存为 + 手动对齐添加/清除），菜单为受控 `Popover` 并在关闭时恢复根焦点。`render_merge_bar` 用 pill 统计 + 采用 A/B/C + 图标文字工具组 + 正则输入（flex_wrap 允许 1000×640 换行）；`render_pane_header` 用角色徽章/行尾 pill/图标更换清空；`render_output_area`/`render_find_bar`/`render_status_bar`/`render_empty_state`/`render_binary_notice` 与 toast 使用同一套 pill/图标/卡片样式。全部弹层（打开/选项/全局/确认/行尾/统计/设置）使用统一对话框外壳，`Switch` 用于选项与设置开关，危险操作使用 danger 按钮；关闭/取消弹层恢复根焦点。

18. 语法高亮：`syntax.rs` 用 `LazyLock<SyntaxSet>`（`two_face::syntax::extra_newlines`）与 `ParseState`/`ScopeStack` 跨行解析，把 TextMate scope 归约为 11 类 `SyntaxKind`，输出每行字符区间 `SyntaxSpan`。自动识别顺序为特殊文件名（Makefile/Dockerfile/CMakeLists.txt 等）→ 扩展名（`.h` 优先 C、`.jsx` 用 TypeScriptReact）→ 文件名 token → 首行 shebang/mode line。`Session` 保存会话级 `language_overrides` / `output_language_override`（`None` 自动、`"plain"` 纯文本、其他为 syntax 名）；输出自动语言优先输出文件名，其次首个非纯文本输入语言。`RdiffApp` 为每个输入与输出维护 `SyntaxCacheState`（key = 语言 + 内容哈希，spans 用 `Arc` 复用，generation 丢弃过期后台结果）；≤256 KiB 同步计算，大输入后台计算，大输出编辑经 120ms 去抖后台重算并保留旧 spans；`refresh_syntax` 在 `sync_models`、语言切换/开关切换/设置重置时触发，主题切换只换 `SyntaxPalette` 不重解析。`paint.rs` 新增亮/暗 `SyntaxPalette`（语义前景色，独立于自定义 diff 背景覆盖）；`build_styled_runs` 在字符边界上合并语法前景色与 fine-diff 背景，`slice_syntax_spans` 按折行段/可见空白字符映射裁剪，输出占位/冲突行跳过语法。语言选择 Popover（输入窗格头与输出头）支持搜索、自动检测、纯文本与全部内置语言，选中态使用 `choice_button`。

## 交互模型

- 点击输入行 → 选中行并同步当前合并组与输出窗格位置（焦点回到根容器，避免误编辑输出）；点击/拖动输出行 → 聚焦输出编辑器、设置选区/光标，同时同步当前组与输入窗格。
- 输出编辑器（`F2` 或点击输出区聚焦）：键入、`Enter` 插行/拆分、`Backspace`/`Delete` 删除或合并行、方向键/Home/End（+Shift 选区）、鼠标拖选；`OutputEditor` context 绑定 `Ctrl+A/C/X/V/Z/Shift+Z/Y/Enter/D`（覆盖全局 `Ctrl+V` 粘贴输入）；冲突占位行只读并提示先采用 A/B/C；`Esc` 收起选区并交还根焦点。编辑经 `after_editor_change` 标记未保存并重建 `OutputModel`；采用 A/B/C、全局选择、自动解决、正则、选项、手动对齐、重载/换文件等外部重建调用 `editor.reset` 清理撤销栈并同步光标。
- 导航：`InputModel::delta_blocks` 预计算差异块——合并模式取 `GroupKind != Stable` 的 `MergeGroup`（尊重 Split/Join），普通 diff 把连续 `changed || conflict` 行合并为块；`F8`/`Shift+F8`、命令栏上一/下一差异与差异下拉 `当前/总数` 均按块计数，下一/上一差异跳到相邻块起始行，`Ctrl+Space` 当前差异在块内回到当前块起始行否则跳到下一块起始行，`Ctrl+Home`/`Ctrl+End` 跳到首/末块起始行。状态栏「差异行」仍统计行数；输入区聚焦时 `↑/↓/PgUp/PgDn/Home/End` 仍按行移动并同步输入/输出滚动与选中（输出编辑器聚焦时由编辑器的方向键逻辑消费）。
- 查找与 Diff 段落：`Ctrl+F` 打开查找条（`InputState` 值变化经 `cx.observe` 同步，支持 IME 与 `set_value`），`F3`/`Shift+F3` 在输入与输出命中间循环定位并高亮；关闭清除高亮。合并操作栏「拆分差异」/「合并差异」调用 `MergeDoc::split_at_row_bounds` / `join_groups`，走统一确认并标记未保存。
- 布局操作：选项弹层中可切换自动换行、行号、并排/上下、各输入窗格显示、概览模式（标准 / A↔B / A↔C / B↔C）、保存备份与自动复制开关，并「恢复默认布局」（重置比例/隐藏/方向/窗口尺寸并从比例重建滚动位置）；分隔条、概览条与滚动条按 `RowMetrics` 几何交互，拖动在鼠标释放时保存设置。
- 保存/导出/统计：保存覆盖既有输出前按 `create_backup_files` 写 `<输出>.orig`；状态栏「导出 HTML」与 `Ctrl+P` 生成临时 HTML 并交给默认浏览器；「统计」打开 `Modal::Stats` 展示 `stats::compute_stats` 结果（文本或二进制）。
- 当前组采用/取消 A/B/C（Alt+1/2/3 或按钮）：遵循 KDiff3 的“点击切换 + 多选按点击顺序拼接”语义；清空选择回到未解决冲突。自动前进开启时，解决冲突后按 `auto_advance_delay_ms` 延迟跳到下一个未解决冲突（延迟期间导航/选择/编辑/采用/弹层会取消；0 立即）。
- 全局选择、自动解决、全部设为冲突、正则应用、手动对齐变更、选项变更、重载/换文件/粘贴/拖放/切换模式在会重置手动选择或编辑时，经统一 `PendingAction` 确认弹层（继续/取消）后执行。
- 选项弹层：忽略大小写/数字/C/C++ 注释（重算对齐，持久化），显示空白字符与高亮空白差异（仅影响绘制，持久化）。
- 合并开始（GUI 与 `--auto`）时，未解决空白冲突按 `white_space_2file_default`/`white_space_3file_default` 自动采用对应来源（`--qall` 关闭），随后再按设置运行正则自动合并。
- 未解决冲突 > 0 时禁用保存/另存；关闭有未保存合并结果的窗口时弹出确认（保存并退出 / 不保存退出 / 取消）。
- 退出码：保存后关闭返回 0；未保存关闭或取消返回 1；纯 diff/二进制视图关闭返回 0。
- 语言下拉（输入窗格头/输出头）：自动检测（tooltip/菜单项显示检测到的语言）/ 纯文本 / 搜索全部内置语言；选择写入 `Session.language_overrides` 或 `output_language_override`，立即刷新该窗格与输出缓存；替换/清空输入槽清除对应覆盖，语言覆盖仅在当前会话有效。
- 输入编码下拉（窗格头）：自动检测 / `TextEncoding::CHOICES` 列表 / 手动标签输入；手动覆盖设置 `InputSlot.encoding_manual=true` 并按原始字节重新解码，`F5` 重载保留覆盖；变更走统一 `PendingAction` 确认（手动合并修改存在时）并刷新缓存行。
- 输出编码/行尾下拉（输出栏）：选择写入 `Session.output_encoding_choice` / `output_line_ending_choice` 后调用 `refresh_output_settings`，立即影响状态栏与保存字节；合并结果存在时标记未保存。
- 行尾冲突：输出栏显示「输入行尾不一致：A=LF B=CRLF；当前按 LF 保存」警告；保存时若行尾仍为自动且存在冲突，弹出 `ConfirmLineEnding`（按 X 保存 / 取消，可携带关闭窗口意图），确认后写出；显式选择行尾则跳过询问。
- 设置面板（`Ctrl+,` / 标题栏设置图标）：分页「外观/编辑/差异与合并/快捷键/最近与重置」；外观页编辑主题、语言、字体族/字号、7 个自定义颜色（文本 hex 输入 + 色块 + 默认按钮，输入有效即写 `custom_colors` 并触发重绘），编辑页切换换行/行号/语法高亮/空白字符/空白差异/方向/窗格显隐/Tab 宽度/空格/自动缩进/自动复制/备份，差异与合并页切换忽略选项（会走确认重算）、自动前进与 ±50ms 延迟、空白默认来源、正则与启动正则开关；快捷键页点击键按钮进入捕获（应用级 `intercept_keystrokes` 在动作分发前截获，Esc 取消并恢复默认），修改重启生效；最近与重置页清除最近列表、恢复默认设置（保留最近与路径）和重置窗口/分栏；设置面板保持自定义 modal 风格（未引入 gpui-component dialog/setting/color_picker，改用现有 Button/Input 与 hex 色块，记录为路线调整）。
- 语言切换：`set_language` 更新 `Settings.language` 并立即重绘，更新 regex/encoding/find/设置文本 Input 的占位符、把内存输入名从旧语言「剪贴板文本」重命名并重建本地化 `OutputModel`；`--cs Language=...`/设置文件/默认 zh-CN 同一命名空间。
- 设置持久化：主题、显示空白字符、高亮空白差异、语法高亮、忽略大小写/数字/注释、自动前进与延迟、空白冲突默认来源、正则与合并开始自动运行开关、最近文件、`create_backup_files`、`auto_copy_selection`、字体族/字号、Tab 宽度/空格/自动缩进、语言、`shortcuts`、`custom_colors`、`ignorable_cmdline_options`。

## CLI 契约

- `rdiff [OPTIONS] <FILE1> <FILE2> [FILE3]`，选项与位置参数任意顺序；`--base` 把第一个文件设为 A；`-m`/`-o`/`--out` 进入合并模式；`-o` 隐含合并。
- 兼容 git 内置 kdiff3 模板：
  - `rdiff --L1 "$MERGED (A)" --L2 "$MERGED (B)" "$LOCAL" "$REMOTE"`
  - `rdiff --auto --L1 ... --L2 ... --L3 ... -o "$MERGED" "$BASE" "$LOCAL" "$REMOTE"`
  - `rdiff --auto --L1 "$MERGED (Local)" --L2 "$MERGED (Remote)" -o "$MERGED" "$LOCAL" "$REMOTE"`（两文件合并）
- `--auto` 无 `-o` 时 stderr 提示并忽略；`--qall` 关闭合并开始时的自动解决/正则自动合并。
- `--config <file>` 先于严格参数解析读取 JSON 设置（`Settings::load_from_path`，错误退出 2，并设置 `path_override`）；`--cs Key=Value`（可重复）经 `config::apply_assignment` 映射到设置并覆盖文件值，未知键/非法值退出 2；`--confighelp` 在应用 `--config` 与 `--cs` 后打印键/当前值/说明并退出 0；解析时用 `Settings::ignorable_options()`（默认 `-u;-query;-html;-abort`，分号分隔）忽略命中的未知选项。

## 测试

- `crates/rdiff-core` 单元测试：编码/行尾/二进制、成对 diff、对齐不变量（含随机输入）、fine diff、14 种合并分类、选择/全局/正则/编辑/手动锚点/序列化。
- `crates/rdiff` 单元测试：`syntax` 语言检测表/特殊文件名/shebang/语言列表搜索/scope 语义映射/多行注释与三引号/Unicode 字符 spans、`export` HTML 语法类与 fine 组合/转义、`paint` styled run 合并与折行/可见空白裁剪、会话语言覆盖优先级、`SyntaxHighlight` 配置覆盖、语言选择 Popover 搜索与输入/输出切换、语法开关持久化/缓存复用/过期 generation 丢弃/输出编辑刷新；CLI 解析形态（含 `--cs`/`--config`/`--confighelp`/ignorable）、`config` 键映射与校验、engine 准备与二进制/CRLF 输出与 `.orig` 备份、view model 投影与概览模式、`editor::OutputEditor`、`row_metrics::RowMetrics/WrapStore`（行高/命中/可见行/滚动/合并可见侧/缓存失效/字体键）、`search` 命中遍历/高亮映射、`export` HTML 转义/表格列/输出标记与英文 locale、`stats` 文本与二进制统计、`shortcuts` 纯函数规格与非法键回退、settings 全字段读写/迁移/规范化/`load_from_path`/`reset_defaults`、`paint` 颜色解析与 Palette 覆盖、`locale_dictionary_covers_ui_literals_and_english_has_no_chinese` 词典覆盖测试、`ui::style` tint/菜单行/模态外壳原语测试、无头 GPUI 交互测试（打开/选项/编码/行尾/输出编辑器/Tab/自动缩进/换行重排与点击命中/概览点击变高几何/分隔条与滚动条拖动/窗格显隐与方向/导航与布局持久化/查找条/拆分与合并差异组/自动复制/备份保存/统计弹层/设置面板字体颜色语言即时切换与重置/快捷键捕获与启动重绑/最近管理/重置布局/现代标题栏与命令栏 tooltip 和更多/差异菜单/1000×640 亮暗中英文最小窗口可见性）。
- `crates/rdiff/tests/cli.rs`：子进程验证 `--auto` 无头写出、二进制复制、错误退出码（2/1）、`--config`/`--cs` 优先级与 `--auto` 结果、`--confighelp` 输出、ignorable 默认/自定义行为。
- UI 手动验收：真实窗口截图与交互（diff、merge、冲突解决、手动对齐、正则合并、双击/快捷键、保存）。
