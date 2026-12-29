# 差异窗格文本选择与复制

## 当前状态与下一步

- 阶段：**已完成**（2026-12-30，用户授权实施）。R1–R4 无头测试、全量检查与真实窗口拖选/复制验证均通过，详见「结果记录」。
- 交付入口：`rdiff A B` / `rdiff A B C` / 合并模式的输入窗格；`target/debug/rdiff.exe` 已更新为包含本功能的构建。
- 下一步允许动作：无待实施项；等待用户验收（如需提交再执行）。

## 需求与边界

| 请求 | 结论 |
| --- | --- |
| R1 · 差异窗格选中文本 | 在任一可见输入窗格中按住左键拖动，可按字符选择同一窗格内的一段文本；支持跨行、自动换行、横向滚动与 UTF-8 多字节字符。选中区域有清晰高亮（仅覆盖选中字符，空行显示插入点/空选区标记）。 |
| R2 · 复制选中文本 | 输入窗格聚焦时按 `Ctrl+C` 把选中文本作为**纯文本**写入剪贴板：不添加 `A:`/`B:` 角色标签，多行以 `\n` 连接，保留原始空白与字符。复制成功有 toast；无文本选区时提供可用回退（见 D4）。 |
| R3 · 保留既有交互 | 单击 / `Shift`+单击继续选中整行 / 扩展行范围，用于 Split/Join Diff、手动对齐、合并组同步；`auto_copy_selection` 的行选区自动复制格式与触发条件不变；输出编辑器的选择/复制/剪切/粘贴/撤销/重做保持原样。 |
| R4 · 文档与验证 | `en.yml`/`zh-CN.yml` 补齐新增界面文案（满足 app.rs 词典测试）；README 补充输入窗格拖选与 `Ctrl+C` 说明；无头 GPUI 测试与真实窗口验证均通过。 |

非目标：跨窗格同时选择、富文本/HTML 剪贴板、双/三击选词选行、右键菜单、把输入窗格改成可编辑文本；不改变输入/输出模型、diff/merge 算法或设置 schema。

## 已确认与拟议决策

| 决策 | 结论 | 来源 |
| --- | --- | --- |
| D1 范围 | 仅输入差异窗格（A/B/C）的文本选择与复制；输出编辑器既有能力不动 | 用户请求（2026-12-30） |
| D2 选择模型 | **拟议**：新增独立字符级选区 `text_selection`（含 `side`、`anchor`、`focus`，位置为对齐行 + 字符列），与现有行选区 `selection`/`selection_anchor` 并存；不把行选区改成字符选区，避免 Split/Join Diff、手动对齐与 auto-copy 语义变化 | 代码现状：`selection`（`app.rs`）被行级操作与测试依赖；`paint_input` 以整行背景渲染行选区 |
| D3 鼠标语义 | **拟议**：单击 / `Shift`+单击仍执行行选择并清除文本选区；按住拖动超过起始点后进入文本选区并清除行选区；松开结束拖拽。拖拽期间指针离开窗格仍按同一窗格坐标扩展/裁剪到边界。 | 保留 README 已记录的「单击/Shift+单击选行」；拖拽原本无行为，可安全映射为文本选择 |
| D4 复制行为 | **拟议**：根视图/输入窗格上下文新增固定 `ctrl-c` 动作（与输出编辑器 `OutputCopy` 同模式、上下文隔离）。有文本选区时复制该选区纯文本；否则复制当前行选区在活动窗格的文本（不再带 `A:` 标签），仍无选区时复制活动窗格当前行。复制后 toast「已复制选中文本」或等价文案。 | 输出编辑器 `output_copy` 有「无选区复制当前行」先例；避免用户单击选中行后按 `Ctrl+C` 无反应 |
| D5 选区几何与绘制 | **拟议**：复用 `paint::col_for_x` / `wrapped_col_for_point` / `input_text_offset` / `input_wrap_width` 与 `RowMetrics`，新增输入侧 `input_pos_for_point`；高亮复用 `palette.editor_selection`（输出编辑器同色），按折行段绘制；字符列统一使用字符偏移以匹配 `highlight_ranges`/`paint_char_highlights`，点位转换时保证 UTF-8 字符边界安全 | 现有 `output_pos_for_point` + 输出选区绘制可直接对照 |
| D6 实施路线 | **拟议**：阶段内函数划分与缓存策略可调整；用户可见验收（R1–R4）不变，偏离记录到 `findings.md` 或 `progress.md` | 本计划 |

## 现状与依据

- 输入窗格当前只有行级选择：`RdiffApp` 的 `selection: Option<(usize, usize)>`、`selection_anchor: Option<usize>`（[app.rs](../../../crates/rdiff/src/ui/app.rs)）；`select_row` 设置整行范围并同步合并组；`on_input_click` 仅按 y 计算行并调用 `select_row`，没有 `MouseMove` 拖选处理。
- 输入窗格绘制在 [paint.rs](../../../crates/rdiff/src/ui/paint.rs) `InputPaint`/`paint_input`：行选区目前只把整行背景设为 `palette.selection_bg`；字符级高亮已由 `paint_char_highlights` 按字符范围绘制（用于 fine diff 与查找）。折行几何由 `RowMetrics`、`wrapped_segments`、`input_wrap_width`、`wrapped_col_for_point` 提供。
- 输出编辑器已有完整字符选区可参考：`OutputEditor`/`EditorPos`（[editor.rs](../../../crates/rdiff/src/editor.rs)）、`output_pos_for_point`、`on_output_click`、`on_output_drag`、`on_output_drag_end`、`output_copy`、`render_output_pane` 中按折行段绘制 `editor_selection`；输入侧当前缺少对应状态与复制动作。
- 现有 `Ctrl+C` 仅在 `OutputEditor` 上下文绑定（`KeyBinding::new("ctrl-c", OutputCopy, Some("OutputEditor"))`）；根视图的 `on_root_key_down` 对带 `control/platform/alt` 的按键直接返回。`Rdiff` 上下文已有 `ctrl-v` 等全局绑定，`OutputEditor` 的 `ctrl-v` 与 `Rdiff` 的粘贴输入并存，可作为上下文隔离先例。
- `auto_copy_selection` 当前由 `maybe_auto_copy_input` 在行选区变化时按 `A:`/`B:`/`C:` 标签格式复制；本任务新增文本选区不得改变该行为与 `last_auto_copy_input` 去重逻辑。
- 字符串国际化测试要求 `app.rs`/`export.rs` 中界面字面量在 `crates/rdiff/locales/en.yml` 有条目且英文无中文残留；新增 toast/文案须同步中英词典。
- 现有相关测试：`auto_copy_selection_input_and_output`、`split_and_join_diff_groups_with_confirm_and_save_gate`、`navigation_actions_and_pane_keyboard`、`output_editor_selection_clipboard_select_all_and_mouse`、`diff_pane...` 几何点击/折行测试；这些测试必须继续通过。
- 既有任务计划（12-29 系列）均已完成，且未包含输入窗格字符级选择/复制目标；本计划为新任务。

## 验收与证据

| 编号 | 工作与验收证据 | 当前状态 |
| --- | --- | --- |
| R1 · 文本选择 | 新增无头 GPUI 测试：点击输入窗格后拖拽（同一行、跨行、反向拖拽）得到预期 `text_selection` 与纯文本高亮；在 `word_wrap=true` 与水平滚动下点击/拖拽列映射正确；多字节中文/emoji 行不 panic 且列映射正确；拖过缺失行（filler）不产生越界或多余文本。真实窗口截图可见选中高亮。 | 已完成：`diff_pane_drag_selects_text_and_ctrl_c_copies_plain_text`、`input_selection_maps_wrapped_and_horizontally_scrolled_points`、`view_model::tests::input_selection_*`；真实窗口截图中 `hello world` 高亮可见 |
| R2 · 复制 | 测试通过 `window.press("ctrl-c")` 后读取剪贴板等于所选纯文本（不含 `A:` 标签、保留空白、多行 `\n`）；空选区回退复制活动窗格行选区/当前行；toast 文案出现且中英词典存在；输出编辑器聚焦时 `Ctrl+C` 仍走 `OutputCopy`。真实窗口用 PowerShell `Get-Clipboard` 核对拖选后 `Ctrl+C` 内容。 | 已完成：无头测试覆盖纯文本、多行、UTF-8、filler、回退与输出编辑器原测试；真实窗口拖选后 `Get-Clipboard` 返回 `hello world` |
| R3 · 兼容回归 | 原有行选择/Shift+点击/自动复制/Split-Join Diff/手动对齐/输出编辑器编辑测试全部通过；`cargo test --workspace`、`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过；`cargo build -p rdiff` 后真实窗口验证（避免测试用旧二进制）。 | 已完成：rdiff 115 项 + core 60 项 + CLI 测试通过；fmt/clippy 通过；验证二进制已复制到 `target/debug/rdiff.exe` |
| R4 · 文档与 i18n | `en.yml`/`zh-CN.yml` 新增条目通过词典测试；README「界面与快捷键」补充输入窗格拖选文本与 `Ctrl+C` 复制说明（含与行/`auto_copy_selection` 区别），不写实现细节。 | 已完成：`en.yml` 新增两条文案并通过词典测试；README 已补充输入窗格拖选与 `Ctrl+C` 说明 |

## 实施路线

### 阶段 1 · 选区模型与坐标/文本辅助

- 在 `app.rs` 定义输入选区状态（建议 `InputTextSelection { side: usize, anchor: InputPos, focus: InputPos }`，`InputPos { row: usize, col_chars: usize }`），以及 `input_drag` 状态；在会话新建/重算/重载/清空输入等重置路径与 `selection` 一同清空。
- 新增纯辅助函数：选区规范化（anchor/focus 排序）、按侧与行提取选区文本（仅取该侧真实行，缺失行跳过且与相邻行以一个 `\n` 连接；行首/行尾按字符列切片，UTF-8 安全）、无选区时的活动窗格行选区/当前行文本提取。
- 新增 `input_pos_for_point(side, position, window, cx)`：基于 `input_bounds`、`input_scroll_y`/`input_scroll_x`（`h_offset`）、`input_text_offset`、`input_wrap_width`、`RowMetrics::row_at_y/row_top` 与 `col_for_x`/`wrapped_col_for_point` 映射到 `(row, col_chars)`；缺失行端点按该侧最近真实行吸附或保持上次有效位置（两者择一，写入测试与说明），拖拽超出窗格时裁剪到首/末有效位置。

### 阶段 2 · 绘制选中高亮

- 扩展 `InputPaint` 传入 `text_selection: Option<InputTextSelection>`（仅当 `side` 匹配时绘制）。
- 在 `paint_input` 的无折行与折行两分支中，按行计算选区字符范围并按折行段裁剪，复用 `paint_char_highlights` 或与输出选区一致的 `prefix_width` quad 绘制 `palette.editor_selection`；空行选区绘制细插入点标记；先画行背景/差异色，再叠字符选区，保持当前行与行选区可辨识。
- 确保 `show_whitespace`、`find` 高亮、fine diff 高亮与 selection 叠加顺序不遮挡文字；`horizontal_scroll` 时选区与文本同步偏移。

### 阶段 3 · 鼠标选择与键盘复制

- `on_input_click`：保留滚动条拖拽优先；记录按下位置并保留单击/`Shift`+单击的 `select_row` 行为；同时清除旧 `text_selection` 并记录 `input_drag`（侧 + 起点位置）。
- 根视图 `on_root_mouse_move`：当左键按下且存在 `input_drag` 时，用 `input_pos_for_point` 更新 `text_selection`（首次移动时清除行选区，避免整行与字符选区双重高亮），更新 `current_row`/活动窗格并 `notify`；不与分隔线拖拽、滚动条拖拽冲突（先处理这些既有拖拽）。
- `on_root_mouse_up`：清除 `input_drag`/拖拽状态并重绘；保留既有 split/scroll/editor 拖拽收尾。
- 新增固定根上下文动作（如 `CopyInput`，`KeyBinding::new("ctrl-c", CopyInput, Some("Rdiff"))`）及处理函数：有文本选区复制纯文本；否则复制活动窗格行选区文本，再否则当前行；写入剪贴板并设置 toast；模态弹层打开时忽略。确认与 `OutputEditor` 的 `ctrl-c` 绑定互不抢占（沿用 `ctrl-v` 的上下文先例）。
- 保留 `maybe_auto_copy_input` 仅由行选区驱动；文本选区不触发 `A:/B:/C:` 自动复制。

### 阶段 4 · 测试、文档与真实窗口验收

- 新增无头 GPUI 测试覆盖 R1/R2：输入窗格拖选（含跨行/反向/折行/水平滚动/中文）、`Ctrl+C` 剪贴板纯文本、无选区回退、输出编辑器聚焦时仍复制输出选区、原有行选区与 Split/Join 行为保持。
- 更新 `locales/en.yml`、`locales/zh-CN.yml`（如「已复制选中文本」「请先选择要复制的文本」等实际采用文案）与 [README.md](../../../README.md)。
- 运行 `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`；随后 `cargo build -p rdiff` 并用新 `target/debug/rdiff.exe` 在真实窗口验证：拖选高亮、Ctrl+C 后 `Get-Clipboard` 内容正确；记录结果到 `progress.md`（含未验证平台/交互）。

## 结果记录

- **实现**：[app.rs](../../../crates/rdiff/src/ui/app.rs) 新增 `InputDrag`/`text_selection`、`input_pos_for_point`、根上下文 `CopyInput`（`ctrl-c`）、拖拽更新与收尾、复制回退；[paint.rs](../../../crates/rdiff/src/ui/paint.rs) 按折行段绘制字符选区高亮与空行标记；[view_model.rs](../../../crates/rdiff/src/view_model.rs) 新增 `InputPos`/`InputTextSelection`、`input_selection_text`/`input_rows_text` 纯逻辑与单测。
- **自动化验证**（最后编辑后）：`cargo fmt --check`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace`（rdiff 115 项 + core 60 项 + CLI 集成测试全绿），含新增：
  - `diff_pane_drag_selects_text_and_ctrl_c_copies_plain_text`（单击行/选区回退、拖选、跨行、UTF-8、反向拖拽、缺失行跳过、`Ctrl+C` 纯文本与 toast）；
  - `input_selection_maps_wrapped_and_horizontally_scrolled_points`（折行第二段映射、横向滚动偏移映射）；
  - `view_model::tests::input_selection_text_extracts_chars_across_rows_and_filler`、`input_rows_text_skips_filler_rows_without_labels`。
- **真实窗口**：重新构建后在两文件 diff 窗口用 Win32 鼠标拖选 A 窗格第一行并发送 `Ctrl+C`；`PrintWindow` 截图确认 `hello world` 文本出现选区高亮，`Get-Clipboard -Raw` 返回 `hello world`。
- **遗留说明**：验证时检测到用户正在运行旧的 `target/debug/rdiff.exe`（PID 15552），未终止该进程；已替换磁盘上的 `target/debug/rdiff.exe` 为新构建，重新启动即可生效。

## 风险与检查点

- **UTF-8 列换算**：点位函数返回字节偏移，而绘制/高亮按字符偏移；必须用字符边界转换并测试中文/emoji，禁止按字节切片导致 panic。
- **折行/多侧行高不一致**：输入行高取可见侧最大折行数，折行列映射使用本侧分段并把超出行段的范围夹到末段；需用一侧长行另一侧短行的测试核对。
- **filler 行与选择边界**：跨缺失行选择时只提取该侧真实行，不能插入多余空行或越界；点击/拖到缺失行的行为必须有明确测试。
- **行选区与文本选区冲突**：拖拽开始后必须清除行选区/同步去重，单击恢复行选区；确认 Split/Join Diff 与手动对齐仍能通过单击/Shift+单击设置 `selection`。
- **快捷键上下文**：`Rdiff` 的 `Ctrl+C` 与 `OutputEditor` 的 `Ctrl+C` 必须上下文隔离；已输出编辑器测试与新增输入复制测试都要跑。
- **旧二进制陷阱**：真实窗口验证前必须 `cargo build -p rdiff` 并确认 `target/debug/rdiff.exe` 时间戳更新（上次修复曾因只跑测试未重建导致验证旧二进制）。
- **停止条件**：R1–R4 无头测试、全量检查与真实窗口复制验证通过即完成；若拖选/复制在真实窗口无效，保留测试证据继续修正，不关闭任务。
