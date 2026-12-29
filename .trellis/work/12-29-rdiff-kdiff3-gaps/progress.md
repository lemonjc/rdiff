# Progress — rdiff KDiff3 P1+P2 缺口补齐

## 2026-12-29

- 计划提交：`22fc931` docs(trellis): add staged plan for KDiff3 P1+P2 gaps。
- 用户「按计划实施」：授权 S1–S7 逐阶段实现、验收并提交。
- 开始 **S1（文件槽位与打开闭环，G1）**。

### S1 完成（G1 文件槽位与打开闭环）

- 实现：
  - 新增 `crates/rdiff/src/session.rs`：`Session { inputs: Vec<InputSlot>, output, merge, options, aliases, rows, doc, output_settings, is_binary, binary_copy_source }`；`InputSlot` 区分文件/内存来源；`Session::compute(anchors)` 统一计算；`pane_labels()` 同名文件按最小父目录后缀消歧（参考 KDiff3 `improveFilenames`），内存源重复时按槽位字母消歧。
  - `engine.rs` 改为 `open_session(cli, settings)` / `try_auto_save(&Session, cli)` / `write_output(path, &Session)`；启动正则自动合并仍受 `--qall` 控制。
  - `cli.rs`：允许 0/1 个文件（空参打开空态 GUI；1 个文件填充 A 槽等待第二输入）；`--auto` 无头仍要求 2/3 输入 + `-o`；更新单测。
  - `main.rs`：0/1 文件不再退出 2；CLI 输入/输出记入最近文件。
  - `settings.rs`：新增 `recent_inputs`/`recent_outputs`（去重、最近在前、上限 20）；旧 settings.json 兼容。
  - `ui/app.rs`：`RdiffApp` 改为持有 `Session`；新增空态视图（打开/粘贴/最近文件）、「打开文件」弹层（A/B/C 输入槽 + 输出槽 + 最近文件 + 比较/合并）、每窗格头「更换」「清空」、占位窗格（等待第二输入/粘贴剪贴板）、拖放文件（`on_drop::<ExternalPaths>`）、`Ctrl+V`/「粘贴输入」写内存源、`F5` 重载、`合并视图` 模式切换；标题/状态栏适配槽位与 0/1 输入。
  - `crates/rdiff/Cargo.toml` 增加 dev 依赖 `gpui-kit` 的 `test-support`（仅测试用），引入 `#[gpui_kit::test]` 无头窗口测试。
- 验证：
  - `cargo test --workspace`：38 rdiff 单测（含 8 项无头 GPUI 交互测试）+ 6 CLI 集成 + 45 core 全通过；`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过。
  - 无头 GPUI 测试覆盖：空态打开/关闭打开弹层（Esc）、最近文件填入打开弹层并「比较」生成 diff、`Ctrl+V`/占位窗格「粘贴剪贴板」生成第二输入并重算、清空输入回到占位/空态、合并视图切换（diff↔merge）、`Alt+3` 选择 C + `Ctrl+S` 保存输出、`F5` 重载磁盘更新、拖放路径处理（2 文件→diff；3 文件→三路）。
  - 环境限制：本机 Windows 会话于 18:08 锁定（`LogonUI.exe` 运行），桌面截屏/实时窗口自动化不可用；S1 真实窗口截图与 rfd 原生文件选择点击、OS 文件拖放事件未实测（逻辑已由无头测试/单测覆盖）。

### S2 完成（G4/G5 差异选项、空白显示与安全保护）

- 实现：
  - `rdiff-core/src/text.rs`：`DiffOptions.ignore_comments`；`strip_c_comments` 词法剥离 `//`、`/* */`（跨行状态；跳过字符串/字符字面量）；`line_keys` 跨行生成归一化键。
  - `rdiff-core/src/merge.rs`：空白/注释/大小写/数字导致的仅忽略差异归为空白类冲突；`validate_regex`；`has_manual_changes()` 与自动结果比较。
  - `rdiff/src/settings.rs`：新增 `ignore_case` / `ignore_numbers` / `ignore_comments`、`show_whitespace_chars`（旧 `show_whitespace` 迁移）、`highlight_whitespace_delta`、`auto_advance_delay_ms`（裁剪 0–2000，默认 500）、`white_space_2file_default` / `white_space_3file_default`（0–3）；`diff_options()`、`white_space_default()`。
  - `rdiff/src/engine.rs`：合并开始且 `!cli.qall` 按设置 `choose_global(UnsolvedWhitespaceConflicts, side)` 后再运行正则自动合并；`Settings::default()` 的忽略选项接入 `open_session`。
  - `rdiff/src/view_model.rs` / `ui/paint.rs`：输入摘要列（差异/冲突/空白差异小标记）绘制；`highlight_whitespace_delta` 行底色 + 摘要标记；`show_whitespace_chars` 控制空格/Tab 可见字符。
  - `rdiff/src/ui/app.rs`：统一 `PendingAction` + `Modal::ConfirmModified` 确认弹层覆盖手动对齐、全局选择、正则应用、自动解决、全部设为冲突、选项变更、重载、切换合并模式、换文件/清空/粘贴/拖放/打开新会话（`has_manual_changes()` 判定）；`Modal::Options`（忽略大小写/数字/注释、显示空白字符、高亮空白差异）；`auto_advance_delay_ms` 定时前进（代次编号，`select_row`/`select_group`/`nav_*`/`choose_current`/`begin_edit`/弹层等取消待跳转；0 立即）；`toggle_whitespace` 改为字符显示，新增 `toggle_highlight_ws`；无头测试隔离 settings 路径。
- 验证：
  - `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿：47 rdiff（含 3 项 S2 无头 GPUI 测试）+ 6 CLI + 53 core。
  - core 测试覆盖：忽略大小写/数字/注释（字符串内 `//`、字符字面量、跨行块注释、代码+行尾注释）；仅注释/空白差异判为空白冲突；合并默认空白来源（3 文件默认 C、2 文件默认 A、`--qall` 保留冲突）；`has_manual_changes` 状态（选择/编辑/重置/自动等价选择/无差异转换）；`ignore_case` 影响对齐键。
  - 无头 GPUI 测试覆盖：选项弹层切换忽略大小写后重算并持久化 `ignore_case`；显示选项切换保持弹层打开并写 `highlight_whitespace_delta`；手动采用 C 后全局选择弹确认、取消保留输出、继续按全局重算；auto-advance 延迟 300ms 需推进时钟后跳到下一未解决冲突，`F8` 导航取消待跳转。`window.render_frame` 覆盖摘要列/选项弹层/确认弹层绘制路径。
  - 环境限制：18:25 工作站仍锁定（`LogonUI.exe` 运行），S2 真实窗口截图/实时延迟观感未重拍；由无头渲染帧与时钟推进测试替代。

### S3 完成（G3 编码与行尾控制）

- 实现：
  - `rdiff-core/src/text.rs`：`TextEncoding::CHOICES` 列表（UTF-8/UTF-16 LE/BE、GBK/GB18030/Big5/Shift_JIS/EUC-JP/EUC-KR、windows-1252/1251、ISO-8859-2、KOI8-R，均可经 `from_label` 往返）；`SourceText::reload_with_encoding` 保留 `raw` 按显式编码重解码（识别匹配 BOM、记录 `encoding_had_errors`）；`encode_text` BOM 开关测试；`OutputSettings.line_ending_conflict` 检测（任一 Mixed 或多种非 None 行尾）；`default_output_settings` 输出具体行尾（A 主导，A 无行尾回退 B/C，Mixed 归一到 LF）。
  - `rdiff/src/session.rs`：`InputSlot.encoding_manual` + `set_encoding_override(Option<TextEncoding>)`（None 恢复自动检测）、`reload()` 保留手动编码覆盖；`OutputEncodingChoice { Auto, Input(usize), Encoding }`、`LineEndingChoice { Auto, Lf, CrLf, Cr }`；`Session::refresh_output_settings` 叠加用户选择，`line_ending_prompt_needed`、`line_ending_conflict_detail`。
  - `rdiff/src/ui/app.rs`：输入窗格头编码下拉（Popover：自动检测 + 编码列表 + 标签输入；显示「自动/手动」；重解码走 `PendingAction::SetInputEncoding` 确认保护并刷新缓存行）；输出栏编码下拉（自动沿用 A / 来自 A/B/C / 指定编码 + 标签输入）与行尾下拉（自动/LF/CRLF/CR），立即更新状态栏与保存字节并标记未保存；行尾冲突警告 chip；保存前 `ConfirmLineEnding` 弹层（取消保留文件、确认按默认行尾写出；关闭窗口触发的保存携带 `close_after`）；Popover 关闭/选择后恢复根焦点，保证快捷键继续工作；Esc 关闭下拉。
  - `rdiff/src/engine.rs`：`--auto` 无头遇到行尾冲突直接按默认行尾写出（无弹窗）；输出选择（UTF-16LE 无 BOM + CRLF、来自 B 复制编码与 BOM）写盘字节断言。
- 验证：
  - `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿：55 rdiff（含 4 项无头 GPUI 测试）+ 6 CLI + 58 core。
  - core 测试：编码列表往返、显式编码重解码/恢复自动/GBK 与 UTF-16 显式解码、BOM 开关输出字节、默认输出设置与行尾冲突矩阵（冲突/A 主导/Mixed 归一/全无行尾/CR）。
  - session/engine 测试：输入覆盖开关手动标记并恢复；重载保持手动编码；输出选择叠加（来自 B / 指定编码 / 显式行尾 / 自动还原）；`--auto` 混合行尾直接写出 A 默认 LF；显式 UTF-16LE+CRLF 与来自 B 的 BOM 字节断言。
  - 无头 GPUI 测试：输入编码下拉切换 windows-1252 重解码（缓存行同步更新）并恢复自动检测；手动合并选择后改输入编码弹确认（取消保留、继续重解码并重置自动合并）；输出编码/行尾下拉生效并影响保存字节；自动行尾+冲突触发保存确认（取消不写文件、确认按 LF 写出 UTF-8），显式行尾保存不提示。
  - 环境限制：18:34 工作站仍锁定（`LogonUI.exe` 运行），S3 真实窗口截图未重拍；由无头 Popover 点击/渲染帧与字节断言替代。

### S4 完成（G2 可编辑输出区）

- 路线：按计划第 4 条回退路线（API 核实：gpui-base 的 `LineDecorationCollection` 仅对 `EditorState` 开放且 gutter 仅支持 SVG 图标，无法直接承载 A/B/C/m/? 文本标记与冲突占位只读；保留自绘结构化输出区，新增自建扁平编辑引擎 `OutputEditor`，验收项不变）。
- 实现：
  - `rdiff-core/src/merge.rs`：`MergeDoc::set_line_text` / `insert_line` / `delete_line`（冲突占位拒绝；未解决冲突组拒绝插入；删除可清空分组；编辑标记 `edited=true`）。
  - `rdiff/src/editor.rs`（新模块）：`OutputEditor`（anchor/cursor、UTF-8 字节列、选区/全选/复制文本、键入/多行粘贴替换、Enter 拆分、Backspace/Delete 删除或合并行、Ctrl+Enter 插行、Ctrl+D 删行、`insert_text` 连续单行输入合并撤销、`undo`/`redo` 仅快照 groups、`reset` 外部重算清理历史并裁剪）；扁平行映射与 `OutputModel` 一致（空分组无行、未解决冲突占位只读）。
  - `rdiff/src/view_model.rs`：`OutputModel` 跳过空分组、移除未使用的 `line` 字段；空分组不产生占位行（`output_model_skips_empty_groups`）。
  - `rdiff/src/ui/paint.rs`：输出区绘制选区底色与光标（`ShapedLine::split_at` 计算前缀宽度，`col_for_x` 将点击坐标映射到字节列）；保留源色条/A-B-C/m/? 标记/冲突样式。
  - `rdiff/src/ui/app.rs`：移除 v1 逐行编辑弹层（`EditState`/`begin_edit`/`commit_edit`/`cancel_edit`/`render_edit_modal`/Textarea 依赖）；`F2` 与「编辑 (F2)」按钮改为聚焦输出编辑器并定位当前组；`output-editor` 元素 `track_focus(output_focus)` + `key_context("OutputEditor")`，新增 `OutputSelectAll/Copy/Cut/Paste/Undo/Redo/LineBelow/DeleteLine` 绑定（覆盖全局 `Ctrl+V`）及 `on_key_down` 处理键入/Enter/Backspace/Delete/方向/Home/End/Tab；鼠标按下/拖动/释放设置光标与选区并同步当前组/输入窗格；编辑经 `after_editor_change` 标记未保存、重建模型、同步当前组并滚动；外部重建（选择 A/B/C、全局选择、自动解决、正则、选项、手动对齐、重载/换文件/粘贴/打开）调用 `editor.reset`；点击输入窗格/概览回到根焦点并同步编辑器光标到当前输出行；`Esc` 收起选区返回根焦点。
- 验证：
  - `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿：65 rdiff（含 7 editor 单测 + 3 项 S4 无头 GPUI 测试）+ 6 CLI + 59 core。
  - core 测试：`set_line_text`/`insert_line`/`delete_line` 行为与未解决冲突占位拒绝；编辑/插入/删除后输出与 `has_manual_changes`。
  - editor 单测：冲突占位只读（编辑/退格/换行/删行/全选替换均拒绝且无历史）；行内编辑、多行粘贴拆分、退格合并行、Enter 拆分；连续键入合并一步撤销与导航后分组撤销；跨行选择复制/替换、Ctrl+A 替换跨分组折叠单行；插行/删行/撤销重做/删空恢复；两文件冲突选择后可编辑；外部重建裁剪光标并清空历史。
  - 无头 GPUI 测试：F2 聚焦键入/换行/新行输入/Ctrl+S 保存文件内容一致/Home+Backspace 合并行/撤销重做；剪切复制粘贴、Ctrl+A+替换、撤销重做；鼠标点击定位、鼠标拖选、选区替换、Ctrl+Enter 插行与 Ctrl+D 删行；冲突占位只读提示与未解决禁存（不写文件）、Alt+2 解决后可编辑并保存；`m` 标记对应 `OutputRowView { edited: true, source: Some(B) }`。
  - 环境限制：18:49 工作站仍锁定（`LogonUI.exe` 运行），S4 真实窗口截图未重拍；由无头 GPUI 键鼠/剪贴板事件与文件字节断言替代。

### S5 完成（G6/G7 布局、折行显示与导航）

- 路线调整（相对计划拟议 gpui-component `h_resizable/v_resizable`）：采用自管比例布局（`flex_grow` + 5px 分隔条 + root 鼠标拖动），以获得精确的比值持久化、与窗口缩放同步、统一折行宽度计算及无头可测；用户可见验收（可拖分栏、比例/窗口尺寸持久化、重置布局）不变，记录于此。
- 实现：
  - `rdiff/src/row_metrics.rs`（新模块）：`RowMetrics`（counts/heights/tops、`row_at_y`、`visible_rows`、`scroll_to_show`、`clamp_scroll`、`counts_combined`）；`InputWrapStore`（按侧折行段数缓存，键为 data_version + 折行宽度，合并可见侧最大段数，水平内容宽度）；`OutputWrapStore`；单测 5 项。
  - `rdiff/src/settings.rs`：新增 `word_wrap`、`show_line_numbers`、`split_orientation`（`side_by_side`/`stacked`）、`pane_hidden`、`layout_output_ratio`（默认 0.28，归一化 0.12–0.6）、`layout_pane_ratios`（归一化、无效值修正）、`window_width`/`window_height`（默认 0→1320×880，裁剪 1000–8000 / 640–8000）；`reset_layout_defaults`、`pane_is_hidden/toggle_pane_hidden`、`output_ratio`、`pane_ratio`、`window_size`；布局往返/归一化单测。
  - `rdiff/src/ui/paint.rs`：使用 GPUI `TextSystem::line_wrapper` + `LineFragment`/`wrap_line` 计算折行段（`wrap_count`/`wrapped_segments`）；输入/输出画布改为 `canvas(prepaint, paint)`：prepaint 在拿到实际 `bounds` 后更新共享 wrap store、合并 `RowMetrics` 并在高度变化时 `window.refresh()` 触发同步帧；按可变行高绘制折行段（高亮区间按字符偏移映射到段）、摘要列/行号槽（行号可关）、选区/光标（按折行段定位，`wrapped_col_for_point`/`ShapedLine::split_at`）；输入与输出画布内绘制可拖动垂直/水平滚动条（`vertical_scrollbar`/`horizontal_scrollbar` 几何与命中共用），换行开启时隐藏水平滚动条并忽略水平偏移。
  - `rdiff/src/ui/app.rs`：像素滚动 `input_scroll_y`/`output_scroll_y` + `RowMetrics` 统一滚动/命中/概览/导航；`scroll_to_row`/`scroll_output_to_row` 以 `scroll_to_show` 计算；滚轮/Shift+滚轮按像素滚动；自管布局：输入区/输出区 `flex_grow` 比例（`render_workspace`），相邻可见输入窗格间 5px 分隔条（并排拖宽/上下拖高），垂直分隔条拖动输出比例，高亮拖动使用 `on_root_mouse_move`/`on_root_mouse_up` 并在释放时保存设置；滚动条拖动状态机（起点命中 thumb/轨道，按轨道位置换算 scroll）；选项弹层新增「布局与显示」：自动换行、显示行号、并排/上下、A/B/C 窗格显隐、恢复默认布局；`toggle_word_wrap` 保留顶部行索引重算滚动，其余开关写设置并失效缓存；`should_close` 记录 `window.viewport_size()`，`ui/mod.rs` 启动按 `Settings::window_size()` 居中恢复。
  - 导航：新增动作 `CurrentDelta`/`FirstDelta`/`LastDelta` 及绑定 `Ctrl+Space`/`Ctrl+Home`/`Ctrl+End`，命令栏新增「当前差异」「首个差异」「末个差异」按钮；root `on_key_down` 实现输入区键盘导航（↑/↓/PgUp/PgDn/Home/End 移动当前行并同步滚动，输出编辑器聚焦时不拦截）；状态栏追加 `↑↓/PgUp/PgDn 导航` 提示；README 快捷键表更新。
- 验证：
  - `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿：75 rdiff（含 5 row_metrics 单测 + 4 项 S5 无头 GPUI 测试）+ 6 CLI + 59 core。
  - 无头 GPUI 测试：选项开启换行后 A/B 长行多段、短行 1 段、合并行高取各侧最大段数；输出区折行（解决冲突为 B 后长行多段）；按第二折行段 y 点击仍选逻辑行 0、按累计行高点击选行 1；`scroll_to_row` 末行居中/可见；关闭换行恢复 22px 均一行高并保留顶部行索引。垂直分隔条拖动增大输出占比并写盘 `layout_output_ratio`；窗格分隔条拖动使 A 宽于 B 并写盘 `layout_pane_ratios`；隐藏 B 窗格输出不变、切上下后可见窗格同 x 纵排；行号关闭/并排切换/恢复默认布局（比例、方向、窗口尺寸归零默认）。输入垂直/水平滚动条、输出垂直/水平滚动条拖动分别改变 `input_scroll_y`/`h_offset`/`output_scroll_y`/`output_h_offset`。`Ctrl+End/Ctrl+Home/Ctrl+Space` 与按钮首/末/当前差异跳转；窗格 `↓/End/Home/PgDn/PgUp` 导航。
  - 10k 对齐行性能探针（临时 ignored 测试，测后已删除）：3 文件各 10,001 行（每 10 行改 1 行）；compute+align 861 ms；关闭换行首帧 4.6 ms、次帧 4.9 ms；开启换行首帧（计算 3 侧 10k 行折行段数）824 ms、次帧 7.5 ms、第三帧 7.9 ms；换行开启滚动到末行帧 7.5 ms；折行缓存/RowMetrics 约 156 KiB（10k 行：3 侧 counts 60 KB + RowMetrics ~100 KB）。记录为观测值，不设硬阈值。
  - 环境限制：19:10 工作站仍锁定（`LogonUI.exe` 运行），S5 真实窗口截图/实时拖动观感未重拍；由无头 GPUI 鼠标/滚轮/键盘事件、设置写盘断言与探针数据替代。

### S6 完成（G8–G12 查找、Diff 段落、备份、自动复制、打印导出、统计/Overview）

- 实现：
  - `crates/rdiff/src/search.rs`（新）：`find_ranges`（字符索引、非重叠、区分大小写/Unicode 小写折叠）、`find_all`（遍历 A/B/C 与 `OutputModel`，跳过未解决冲突占位，按对齐行/侧排序，输出行命中归属其组起始对齐行）、`collect_highlights`（输入/输出逐行高亮范围表）。
  - `crates/rdiff/src/export.rs`（新）：`escape_html`、`render_html`（自包含 HTML 表格：两栏/三栏 diff、合并附输出列与 A/B/C/m/? 标记；行级 changed/conflict/ws、细粒度 `.fine`、缺失占位与 HTML 转义）、`write_html_report`（临时文件）、`open_in_browser`（Windows `cmd /C start`、macOS `open`、其他 `xdg-open`）。
  - `crates/rdiff/src/stats.rs`（新）：`compute_stats` 汇总每输入行数/字节/编码/行尾、两两文本行或原始字节相等性、二进制全等、对齐差异行数、冲突组/已解决/未解决/空白冲突。
  - `rdiff-core/src/merge.rs`：新增 `split_at_row_bounds`（在选区首行前与末行后切开所在组，保留各组已有输出行/选择/编辑/删除；未解决冲突按子区间各生成占位）与 `join_groups`（把选区触及的多个组合并为一个未解决冲突占位组，单组返回 false）；`reset_auto` 清除手工分组；编辑/删除后拆分不再从自动结果重建，避免丢失手动内容。
  - `crates/rdiff/src/engine.rs`：`write_output` 在 `create_backup_files` 开启且目标已存在时先备份 `<输出>.orig`（覆盖已有备份；失败中止写目标）；新增 `backup_existing_output`；`--auto` 文本与二进制相等复制均遵循同一备份规则；`--auto` 行尾冲突仍直接按默认行尾写出。
  - `crates/rdiff/src/settings.rs`：新增 `create_backup_files`（默认 true）与 `auto_copy_selection`（默认 false）；旧设置缺省由 `#[serde(default)]` 补齐。
  - `crates/rdiff/src/view_model.rs` / `ui/paint.rs`：`OverviewMode::{Normal,Ab,Ac,Bc}` 与 `overview_marks_for` 成对差异/冲突 marks；输入与输出绘制 `find_matches` 字符范围高亮（`CharHighlights` + `paint_char_highlights` 支持折行段字符基准）；概览条改用 `RowMetrics::row_top/total_height/row_at_y` 与 `scroll_y`/视口高度，自动换行下刻度、视口与点击映射与输入几何一致。
  - `crates/rdiff/src/ui/app.rs`：查找栏（`Ctrl+F`、`F3`/`Shift+F3`、按钮、`Aa`、命中计数、循环、关闭清除高亮）；`InputState` 以 `cx.observe` 同步文本变化（覆盖 IME 组合与 `set_value`，并保留 `PressEnter` 订阅），避免只依赖 `InputEvent::Change`；合并栏「拆分差异」「合并差异」经统一 `PendingAction` 确认并标记未保存；选项弹层新增概览模式与「保存与剪贴板」开关（`.orig` 备份、自动复制）；状态栏新增「导出 HTML」「统计」按钮与 `Modal::Stats` 文本/二进制统计弹层；自动复制输入选区（多侧带 `A:`/`B:`/`C:` 标签、空行分隔）与输出选区纯文本，按上次选区去重；`Ctrl+P` 绑定 `PrintHtml`；确认弹层文案改为「可能改变或重置」以覆盖保留内容的拆分操作。
- 验证：
  - `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿：90 rdiff（含 search 2、export 3、stats 2、view_model overview、无头 GPUI 5 项 S6 测试）+ 6 CLI + 60 core。
  - core 测试：`split_and_join_merge_groups` 覆盖 delta 三段拆分/未解决冲突拆分/跨组 join/reset_auto/单组 no-op，并新增编辑、删除、稳定组编辑后拆分保持内容与 `has_manual_changes`。
  - engine 测试：新建无备份、既有目标生成/覆盖 `.orig`、备份目录占用失败中止且目标不变、`create_backup_files=false` 跳过、`--auto` 文本与二进制相等复制遵循备份规则。
  - search/export/stats/view_model 测试：大小写/非重叠/Unicode 字符范围、输入与输出命中/冲突占位跳过/无 C 侧/高亮总数、HTML 转义与 `&#39;`/两栏/三栏/缺失行/合并输出列/冲突与差异样式、临时文件写出、文本与二进制统计与成对相等、四种概览模式 marks。
  - 无头 GPUI 测试：查找条输入/导航 `F3`/`Shift+F3`/按钮循环/`Aa`/输出与输入高亮/关闭清空（更新输入与观察更新分属两次 window update 以冲刷 GPUI effects）；拆分/合并差异组、确认、未解决禁存、Alt+2 解决后保存；自动复制输入选区标签格式、重复选区不覆盖剪贴板、输出选区复制与去重；概览模式切换、`.orig` 备份保存、自动复制/备份开关持久化、统计弹层（文本与二进制）；自动换行下概览条点击按 `RowMetrics` 命中 row 1；状态栏「导出 HTML」按钮渲染存在。
  - 环境限制：19:45 工作站仍锁定（`LogonUI.exe` 运行），S6 真实窗口截图/实时点击观感未重拍；`Ctrl+P`/按钮的真实浏览器打开与物理打印未在桌面会话验证，由 `export` 单测（HTML 生成/转义/写出）与无头按钮渲染断言替代。

### S7 完成（G13/G14 设置面板、定制、语言与 CLI 配置覆盖）

- 路线调整：计划拟议 gpui-component `dialog/setting/switch/select/color_picker`；实际沿用项目自建 `Modal` 风格与现有 Button/Input，自定义颜色用 hex 文本输入 + 色块（覆盖即写设置），快捷键捕获用应用级 `intercept_keystrokes`（动作分发前截获，Esc 取消）；用户可见能力与验收不变。
- 实现：
  - `crates/rdiff/Cargo.toml` / `main.rs`：引入 `rust-i18n`（`i18n!("locales", fallback = "zh-CN")`）；`locales/zh-CN.yml` 声明中文回退，`locales/en.yml` 覆盖 `src/ui/app.rs` 与 `src/export.rs` 全部界面字面量（含带参数模板与冲突占位等动态文案）。
  - `crates/rdiff/src/settings.rs`：新增 `font_family`、`font_size`（8–18，默认 13）、`tab_size`（1–16，默认 4）、`replace_tabs`（默认 true）、`auto_indentation`（默认 true）、`language`（`zh-CN`/`en`）、`shortcuts: BTreeMap<String,String>`、`custom_colors: BTreeMap<String,String>`、`ignorable_cmdline_options`（默认 `-u;-query;-html;-abort`）；访问器 `font_family()/font_size()/custom_color()/ignorable_options()`、`set_font_size` 裁剪、`reset_defaults` 保留最近列表与 `path_override`；旧 JSON 缺字段由 `#[serde(default)]` 补齐。
  - `crates/rdiff/src/config.rs`（新）：KDiff3 风格键表与 `--confighelp` 输出（键/当前值/说明）；`apply_assignment` 解析 `Key=Value`，布尔接受 true/false/1/0/yes/no/on/off，Theme/空白默认/数值/语言/快捷键/颜色均有校验，未知键/非法值返回 `无效配置: 键 (值): 原因`；`--cs` 可重复，优先级 默认 < 设置/`--config` 文件 < `--cs`；`Settings::load_from_path` 读取 `--config` 指定 JSON 并绑定 `path_override`。
  - `crates/rdiff/src/cli.rs` / `main.rs`：预扫描 `--config <file>` 并读取设置，再以 `settings.ignorable_options()` 和 `config::apply_assignment` 处理 `--cs`/`--confighelp`/白名单未知选项；未知键/非法值/文件错误退出 2；`--confighelp` 打印后退出 0；`--help` 增加三个新选项说明。
  - `crates/rdiff/src/shortcuts.rs`（新）：`SHORTCUTS` 表（动作 id、默认键、英文/中文标签，覆盖打开/保存/导航/采用/编辑/复制/自动解决/取消/差异跳转/查找/导出/设置）；`shortcut_specs(settings)` 纯函数生成 `KeyBinding` 规格（非法/空键回退默认，幂等 `no`）；`shortcut_label` 显示格式化。
  - `crates/rdiff/src/ui/app.rs`：启动时在 `Rdiff` 上下文调用 `cx.bind_keys(shortcut_specs(&settings))`（不调用 `clear_key_bindings`）；`OutputEditor` 固定绑定新增 `OutputTab` 覆盖 Root 的 Tab 焦点导航；`Modal::Settings` 五页签「外观/编辑/差异与合并/快捷键/最近与重置」：
    - 外观：主题三态、语言下拉（中文/English 立即重绘并更新 Input 占位符、重命名内存输入「剪贴板文本」、重建本地化 `OutputModel`）、字体族输入、字号输入（8–18）、7 个自定义颜色行（hex 输入 + 色块 + 默认）；输入有效即时应用并写盘。
    - 编辑：换行/行号/空白字符/空白差异/并排-上下/A-B-C 显隐/Tab 宽度/Tab 空格/自动缩进/自动复制/.orig 备份。
    - 差异与合并：忽略大小写/数字/注释（切走时统一确认重算）、自动前进与 ±50ms 延迟、两文件/三路空白默认来源、正则表达式与合并开始自动运行开关。
    - 快捷键：逐动作显示当前键与标签，点击按钮进入捕获，按下新组合保存并写盘（重复/空组合拒绝），Esc/按钮恢复默认；提示重启生效。
    - 最近与重置：最近输入/输出列表与分别清除/全部清除；恢复默认设置（保留最近与路径）；重置窗口与分栏；关闭设置后同步焦点/布局并触发重绘。
  - `crates/rdiff/src/editor.rs`：Tab 键经 `OutputTab` 事件处理（`replace_tabs` 时插入到下一 `tab_size` 停靠点的空格，否则插入 `\t`）；Enter 在 `auto_indentation` 开启时复制当前行前导空白；设置经 `OutputPaint` 传入。
  - `crates/rdiff/src/ui/paint.rs`：`InputPaint`/`OutputPaint` 增加 `font_family`/`font_size`，`shape_line`、`wrap_count`/`wrapped_segments`、`char_width`、前缀宽度、`col_for_x` 等全部按配置字号计算；`wrap_key` 加入 `font_key`（family+size）；`parse_hex_color` 解析 `#RRGGBB`/`#RRGGBBAA`；`palette(cx, &custom_colors)` 应用 `side_a/b/c`、`diff_bg`（覆盖 a/b/c 行背景）、`conflict_bg`、`current_bg`、`ws_delta_bg` 覆盖并用于亮/暗主题；输入/输出视图与统计/设置面板统一调用。
  - `crates/rdiff/src/view_model.rs`：`OutputModel::build(session, locale)` 冲突占位使用 `translate`（中文/English）；`crates/rdiff/src/row_metrics.rs` wrap 缓存键类型带入字体键；`crates/rdiff/src/export.rs` HTML 标记与标题按 locale 输出（默认中文，保持既有测试）。
  - `README.md` / `docs/architecture.md`：新增设置面板、配置覆盖章节/键表、JSON 字段、快捷键、语言与限制说明；架构补充 config/shortcuts/locales、渲染字体键/颜色覆盖、CLI 优先级、测试清单。
- 验证：
  - `cargo fmt`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿：104 rdiff（含设置/配置/快捷键/paint/词典/无头 GPUI S7 测试）+ 8 CLI + 60 core（S7 后新增 1 项 `--config`/`--cs` 子进程集成测试）。
  - 单测：settings 全字段默认/规范化/非法颜色忽略/阈值裁剪/保存-重载往返/`reset_defaults` 保留最近与路径；`config` 全部键映射/布尔解析/错误信息/`confighelp` 文本；`shortcuts` 规格生成/非法键回退/label；`paint` 颜色解析与 Palette 覆盖（亮/暗）；`locale_dictionary_covers_ui_literals_and_english_has_no_chinese` 校验 app.rs/export.rs 全部字符串字面量均有英文且无中文残留；export 英文 locale；output model 中英文冲突占位。
  - CLI 子进程：`--cs WhiteSpace3FileMergeDefault=C --auto` 自动解决并写出；`--config` 与 `--cs` 优先级；未知键/非法值退出 2；`--confighelp` 输出键与当前值退出 0；默认 ignorable 忽略 `-u`/`-query`，自定义 `ignorable_cmdline_options` 后未列入的 `-u` 退出 2。
  - 无头 GPUI 交互：字体族/字号/颜色立即更新 paint 与设置；语言切 English 后命令栏/弹层/设置文案变英文且临时设置 `language=en`；恢复默认保留最近与路径；设置页内清空最近；重置窗口与分栏；快捷键捕获 `Ctrl+Alt+K` 保存为 `ctrl-alt-k` 并出现在重启绑定规格，再恢复默认；Tab 键按 `tab_size=2` 插入空格且 `replace_tabs=false` 插入制表符；Enter 自动缩进复制前导空白；设置页切换忽略大小写写盘并标记设置页 `S7 ignore-case 切回根` 生效。
  - 环境限制：21:14 工作站仍锁定（`LogonUI.exe` 运行），S7 真实窗口截图/桌面键盘捕获与重启后真实快捷键触感未重拍；由无头 GPUI 事件/设置文件断言、启动 `shortcut_specs` 断言与词典覆盖测试替代；`--help`/底层 I/O 与正则错误文案仍中文（已写入 README 限制）。
