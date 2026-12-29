# 分隔线拖拽提示：悬浮高亮与 resize 光标

## 当前状态与下一步

阶段 1–3 已完成，R1–R4 验证通过（2026-12-29）。改动位于 [app.rs](../../../crates/rdiff/src/ui/app.rs) 的分隔线与拖拽处理、[style.rs](../../../crates/rdiff/src/ui/style.rs) 的分隔线令牌，验证记录见 [progress.md](progress.md)。无待办项。

## 用户决策（已确认）

- **D1 范围**：只改善现有三处可视化分隔线的手感与提示——并排输入窗格的竖线、上下输入窗格的横线、合并模式下输入区与输出区之间的横线。不改变拖拽算法、比例限制、持久化字段、设置项或快捷键。
- **D2 悬浮反馈**：鼠标移到分隔线附近（命中区域从当前 5px 扩大到 8px）时，线体高亮为主色、加粗并给分隔槽叠加轻微主色底，同时显示对应的 resize 光标（左右拖动用 `col-resize`，上下拖动用 `row-resize`）。
- **D3 拖拽反馈**：按下拖动后，即使指针离开 8px 分隔槽、移到编辑器内容上，仍保持 resize 光标和活动高亮；松开后恢复普通光标并清除高亮。
- **D4 视觉风格**：延续现代中性工作台。默认仍只有 1px 细线，不增加常驻把手/文字提示；悬浮时变为约 3px 主色线 + 淡主色轨道，拖拽时底色更明显。亮/暗主题与自定义主色下都使用主题 token（`primary`、`border`、`tint`），不写死颜色。

## 现有实现依据

- [app.rs](../../../crates/rdiff/src/ui/app.rs) 中 `render_vertical_splitter` 与 `render_pane_splitter` 目前都是 5px 宽的透明槽 + 1px `border` 线，只绑定 `on_mouse_down`，没有 hover 样式，也没有 `.cursor_col_resize()` / `.cursor_row_resize()`，所以光标始终是普通箭头。
- 拖拽状态 `self.split_drag` 已能区分 `SplitKind::Vertical` 与 `SplitKind::Panes { left, right }`，可直接用于活动高亮；`on_root_mouse_move` 在拖拽时更新比例并 `notify`。
- `on_root_mouse_up` 目前取走 `split_drag` 并保存设置，但没有在仅结束分隔线拖拽时 `notify`；实现时必须补上，否则活动高亮/拖拽光标可能停留到下一帧。
- GPUI（`gpui-pre`）已提供 `.cursor_col_resize()`、`.cursor_row_resize()`、`.group(...)` / `.group_hover(...)`；全局覆盖光标可在绘制阶段使用 `window.set_window_cursor_style(CursorStyle::ResizeColumn / ResizeRow)`（只在 paint 阶段有效，且优先级高于子元素 hitbox 光标）。
- 现有测试 `splitters_pane_toggles_orientation_and_layout_persist` 从窗格边缘 +2px 开始拖动并验证比例与持久化；扩大命中区后仍应通过，并可增加从 +6px 起拖的断言来区分新旧命中区。

## 验收结果

### R1 · 悬浮提示

- 并排布局下，鼠标移到任一 `pane-splitter-{l}-{r}` 的 8px 槽内（包括边缘附近）时：
  - 分隔槽出现淡主色底，1px 边框线变为约 3px 的 `primary` 线；
  - 光标变为左右 resize（Windows 下与 `IDC_SIZEWE` 一致）。
- 上下布局下，鼠标移到横向 `pane-splitter-*` 的 8px 槽内时，横线以同样方式高亮；光标变为上下 resize（`IDC_SIZENS`）。
- 合并模式下鼠标移到 `vertical-splitter`（输入/输出之间）的 8px 槽内时，横线高亮并显示上下 resize 光标。
- 鼠标移开后高亮与光标恢复；弹层覆盖时不会出现悬停状态残留。

### R2 · 拖拽状态

- 在 8px 命中区内按下左键即进入拖拽（新增从边缘 +6px 处开始的测试，覆盖扩大后的命中区）。
- 拖拽期间对应分隔线保持活动高亮（比 hover 更明显）；指针移到窗格/编辑器上方时仍保持 resize 光标，不变成文本光标或箭头。
- 松开鼠标后 `split_drag` 清空、重新绘制立即清除活动高亮，光标恢复默认/悬停状态；原有比例限制与设置持久化行为不变。

### R3 · 布局与回归

- 三处分隔槽宽度/高度统一为 8px，默认仍只视觉呈现 1px 细线；窗格比例、输出区高度比例、隐藏窗格、切换并排/上下、恢复默认布局等既有行为不变。
- 现有分隔线拖拽测试、全部 UI 测试、`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 通过。

### R4 · 真实窗口验证

- 桌面可用时，在真实 rdiff 窗口分别验证：
  1. 并排竖线悬浮：截图可见高亮线/轨道；Win32 `GetCursorInfo` 的 `hCursor` 等于 `IDC_SIZEWE`。
  2. 合并横线悬浮：截图可见高亮；光标等于 `IDC_SIZENS`。
  3. 上下布局横线悬浮：光标等于 `IDC_SIZENS`。
  4. 按住拖动并移出分隔槽时仍保持 resize 光标；松开后恢复。
- 桌面不可用时，记录未验证项，并以无头拖拽测试 + 绘制/光标逻辑检查作为替代证据。

## 实施路线

### 阶段 1 · 统一分隔线样式与命中区

- 在 [style.rs](../../../crates/rdiff/src/ui/style.rs) 增加分隔槽尺寸常量与小型构建辅助（如 `SPLITTER_HIT_SIZE = 8.0`、分隔线 hover/active 样式参数），避免三处重复硬编码。
- 改造 `render_pane_splitter`：
  - 并排：容器宽 8px，`.cursor_col_resize()`；内部线默认宽 1px，`.group` + `.group_hover` 变为 3px `primary`；容器 hover 背景 `tint(primary, ~0.12)`。
  - 上下：容器高 8px，`.cursor_row_resize()`；内部线默认高 1px，同样按 hover 变粗/变色。
  - 用 `SplitKind::Panes { left, right }` 匹配当前 `self.split_drag` 作为活动态，活动态线宽 3px、`primary`，底色更深（约 `tint(primary, 0.22)`）。
- 改造 `render_vertical_splitter`：高 8px，`.cursor_row_resize()`；活动态匹配 `SplitKind::Vertical`；hover 与活动态视觉与横向 pane splitter 一致。
- 每个分隔线使用唯一的 group 名称（例如 `pane-splitter-{left}-{right}`）避免多个分隔线共享 group 导致高亮错位。

### 阶段 2 · 拖拽期间保持光标与清理活动态

- 在 `on_root_mouse_up` 中，`split_drag.take()` 后调用 `cx.notify()`，确保释放鼠标立即重绘并清除活动高亮。
- 拖拽期间全程保持 resize 光标：在根视图添加不影响布局/命中的绘制阶段钩子（paint-only canvas 或等价方式），当 `self.split_drag` 为 `Vertical` 时调用 `window.set_window_cursor_style(CursorStyle::ResizeRow)`，为 `Panes` 且并排时调用 `ResizeColumn`，上下时调用 `ResizeRow`；拖拽结束后停止调用让光标回落。若走绘制钩子，保持零命中区域，不拦截编辑器交互。
- 确认悬停时由分隔槽自身的 `.cursor_*_resize()` 生效；活动拖动时由窗口级光标覆盖优先于编辑器文本光标。

### 阶段 3 · 测试与真实窗口验收

- 扩展 `splitters_pane_toggles_orientation_and_layout_persist`：
  - 并排与合并横线拖拽起点改到/新增边缘 +6px 处，证明 8px 命中区生效；
  - 拖拽过程中检查 `split_drag` 为对应 `SplitKind`，松开后为 `None`；
  - 验证切换 `SplitOrientation::Stacked` 后横向 pane splitter 仍可拖动并更新比例。
- 保持原有测试通过；新增针对 `render_*_splitter` 的 ID 存在/尺寸若测试 API 可读则断言 8px，否则以真实窗口命中测试覆盖。
- 按 R4 做真实窗口截图与 `GetCursorInfo` 验证；记录实际结果与未验证项。
- 更新 [progress.md](progress.md) 与 [README.md](../../../README.md)（如界面交互说明提到可拖拽分隔线，补充悬浮高亮/resize 光标描述；不记录实现细节）。

## 风险与检查点

- **分组 hover 误亮**：group 名称必须唯一；验证并排 3 栏时拖动/悬浮不同分隔线不会同时高亮。
- **活动光标泄漏**：`set_window_cursor_style` 每次绘制生效；若鼠标松开后不重绘会残留，阶段 2 的 `cx.notify()` 与真实窗口松开验证必须覆盖。
- **活动高亮与 hover 样式叠加顺序**：拖拽中指针通常仍在分隔槽上，活动背景必须覆盖 hover 背景；实现后检查拖拽时视觉强于悬浮。
- **8px 分隔槽尺寸变化**：会分别占用 3px 额外空间；不改变比例字段与最小宽度限制，需跑既有 drag/orientation 测试。
- **停止条件**：R1–R3 自动化通过且真实窗口验证完成（或记录桌面限制）即完成；若悬停高亮或拖拽光标在真实窗口无效，不关闭任务，继续修正命中/绘制路径。

## 结果记录

- **阶段 1–2**：三处分隔线统一为 8px 命中槽；默认 1px 线，悬浮变 3px 主色线并叠加 12% 主色轨道，活动拖拽为 22% 轨道；左右/上下 resize 光标；绘制阶段 canvas 在拖拽期间设置 `set_window_cursor_style`，`on_root_mouse_up` 补 `cx.notify()`。
- **R1 悬浮**：真实窗口按像素核对：并排 `pane-splitter-0-1` 悬浮区域 16px 物理宽（8px 逻辑），底色由 `(10,10,10)` 变为 `(39,39,39)`、中心线为 `(250,250,250)` 主色；`GetCursorInfo` 匹配 `IDC_SIZEWE`（`col=True`）。合并 `vertical-splitter` 悬浮 `row=True`（`IDC_SIZENS`），底色/线高亮一致。上下布局横向 `pane-splitter-0-1` 悬浮 `row=True` 且高亮。
- **R2 拖拽**：真实窗口按下合并横线拖到分隔槽之外（指针位于工具栏、分隔线被比例限制夹住）时仍保持 `row=True`，活动线保持 3px 主色（截图白线 6px 物理）；松开后同一指针位置恢复箭头（`row=False`），`split_drag=None`。无头测试断言三种分隔线的 `SplitKind`、`drag_resize_cursor()` 与松开清理。
- **R3 回归**：原 `+2px` 拖拽起点改为 `+6px` 覆盖扩大后的 8px 命中区；新增 `splitter_drag_starts_near_edge_tracks_active_kind_and_clears` 覆盖并排竖线、上下横线、合并横线与活动光标。`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`（110 + 8 + 60）全部通过。
- **R4 真实窗口**：Windows 桌面可用，完成并排竖线、合并横线、上下横线的悬浮高亮截图与 `GetCursorInfo` 光标核对，以及拖拽离开命中区/松开恢复验证。Linux/macOS 的真实窗口光标未实测（由 GPUI 跨平台 API 承担）。
