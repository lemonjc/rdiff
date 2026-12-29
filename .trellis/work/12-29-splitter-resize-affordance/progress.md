# 进度与验证记录

## 阶段 1–2：分隔线样式、命中区与拖拽光标

- [style.rs](../../../crates/rdiff/src/ui/style.rs) 新增 `SPLITTER_HIT_SIZE = 8.0`、`SPLITTER_LINE_REST = 1.0`、`SPLITTER_LINE_ACTIVE = 3.0`、`SPLITTER_HOVER_ALPHA = 0.12`、`SPLITTER_ACTIVE_ALPHA = 0.22`。
- `render_vertical_splitter` / `render_pane_splitter`：
  - 分隔槽从 5px 扩到 8px；并排竖线 `.cursor_col_resize()`，上下横线与输入/输出横线 `.cursor_row_resize()`。
  - 分隔槽使用唯一 group 名称（`vertical-splitter-group`、`pane-splitter-{left}-{right}`）；内部线通过 `.group_hover` 在悬浮时从 1px 边框色变为 3px 主色；容器 hover 背景 `tint(primary, 0.12)`。
  - 活动态匹配 `self.split_drag` 的 `SplitKind::Vertical` / `Panes{left,right}`，线宽 3px 主色、底色 `tint(primary, 0.22)`；活动时 hover 样式不覆盖活动底色。
- 拖拽光标：`drag_resize_cursor()` 按 `SplitKind`/方向返回 `ResizeColumn` 或 `ResizeRow`；根视图绘制阶段添加零命中 paint-only canvas 调用 `window.set_window_cursor_style(cursor)`，拖拽中优先于编辑器文本光标。
- `on_root_mouse_up` 结束 `split_drag` 时补 `cx.notify()`，立即清除活动高亮/窗口级光标。

## 阶段 3：自动化与真实窗口验证

- 更新 `splitters_pane_toggles_orientation_and_layout_persist`：横线/竖线拖动起点从 +2px 改为 +6px，确认 8px 命中区边缘可拖；原有比例/持久化检查保持。
- 新增 `splitter_drag_starts_near_edge_tracks_active_kind_and_clears`：
  - 并排 pane splitter +6px 起拖，中途断言 `SplitKind::Panes{0,1}`、`ResizeColumn`、比例变化；松开清空并 `drag_resize_cursor() == None`。
  - 切换 `Stacked` 后横线 +6px 起拖，断言 `ResizeRow`、比例变化、松开清理。
  - 合并 `vertical-splitter` +6px 起拖，断言 `SplitKind::Vertical`、`ResizeRow`、松开清理。
- 真实窗口（Windows，桌面可用，临时 `--config` 隔离用户设置）：
  - 并排竖线悬浮：`GetCursorInfo` `hCursor = 0x10011`（`IDC_SIZEWE`）；截图像素确认 8px 槽底色 `(39,39,39)`（原 `(10,10,10)`）、中心线主色 `(250,250,250)`。
  - 合并输入/输出横线悬浮：`hCursor = 0x10013`（`IDC_SIZENS`）；像素确认高亮轨道与 3px 主色线。
  - 上下布局横线悬浮：`hCursor = 0x10013`；像素确认高亮区间。
  - 拖拽离开命中槽：将合并横线向上拖到工具栏（指针远离被比例夹住的分隔线），按住时仍 `row=True`，活动线保持主色；松开后同一位置恢复箭头 `row=False`。
- 最终检查：
  - `cargo fmt --check` 通过
  - `cargo clippy --workspace --all-targets -- -D warnings` 通过
  - `cargo test --workspace`：rdiff 110 passed、CLI 8 passed、rdiff-core 60 passed
- 未验证：Linux/macOS 真实窗口光标；由 GPUI 跨平台 `CursorStyle` API 承担。
