# 合并冲突快捷交互：行内采用 A/B/C 与可见未解决冲突导航

## 当前状态与下一步

- 阶段：**已完成**（2026-12-30，用户授权实施后续修订）。R1–R4 均已实现并验证，详见「结果记录」与「后续修订」。
- 目标：解决冲突时无需每次移动到顶部工具栏——在当前冲突附近直接点选 A/B/C；同时为「上一个/下一个未解决冲突」提供清晰可见的鼠标按钮，不再只能依赖 `Shift+F7`/`F7`。操作条出现在最近点击位置附近且不覆盖当前冲突块行。
- 首个交付入口：合并窗口（`rdiff --merge ...` 或 `rdiff a b c -o out`）的输入/输出窗格与合并上下文条；现有快捷键与工具栏行为保持兼容。
- 下一步允许动作：无待实施项；等待用户验收（如需提交再执行）。

## 需求与验收

| 编号 | 结论 |
| --- | --- |
| R1 · 行内采用 A/B/C | 合并模式下，当前可选合并组在**当前操作表面**（输入窗格聚焦时：活动输入窗格；输出编辑器聚焦时：输出窗格）显示紧凑的「冲突操作条」，直接点 `A` / `B` / `C` 即可对当前组采用对应侧（再次点击可取消/按顺序拼接，语义与现有 `采用` 按钮和 `Alt+1/2/3` 完全一致）。两文件合并只显示 A/B；当前组为稳定组、非合并模式或弹层打开时不显示；点击操作条不得触发行选择或文本拖选。**定位按后续修订 D7：贴近鼠标且不遮挡当前冲突块内容。** |
| R2 · 未解决冲突导航 | 在合并上下文条与输出窗格的「未解决冲突」计数旁增加可见的上一个/下一个未解决冲突图标按钮（tooltip 显示 `Shift+F7` / `F7`）；行内操作条同样带上一/下一按钮。点击与 `nav_group(-1/1, true)` 语义一致：跳过已解决/非冲突组，无更多未解决冲突时给出原有提示/保持禁用；不再只能通过快捷键触发。 |
| R3 · 兼容、可发现性与验证 | 保留原有合并条工具栏、`F6`/`Shift+F6`、`F7`/`Shift+F7`、`Alt+1/2/3`、自动前进、全局选择、拆分/合并差异、保存门禁与现有测试。新按钮带 tooltip/可访问标签与稳定的唯一 `id`；小窗口 1000×640、亮/暗主题、中文/English、并排/上下窗格均可见/可用。README、词典与无头测试同步；真实窗口点击验证通过。 |
| R4 · 操作条贴近鼠标且不遮挡当前块 | 在宽屏/宽窗格中点击冲突行时，行内操作条水平方向贴近点击位置（优先紧邻鼠标左侧或右侧并保持在窗格内），不再固定吸附行最右侧；垂直方向放在当前冲突组完整行范围的上方或下方，**不覆盖当前冲突组的任何可见行**；行完全在视口外或因上下空间不足无法不遮挡放置时隐藏行内条（合并条/输出头/快捷键入口仍可用）。键盘/工具栏导航到其他冲突时使用最近内容点击锚点或组首行左侧回退位置，仍不遮块、不再默认远右。 |

## 已确认与拟议决策

| 决策 | 结论 | 来源 |
| --- | --- | --- |
| D1 用户痛点 | 采用 A/B/C 只在顶部工具栏/快捷键；上/下一个未解决冲突只有快捷键，鼠标操作需要长距离移动。 | 用户请求（2026-12-30） |
| D2 行内操作条（初始版本，已由 D7 修订定位） | 复用现有 GPUI 元素/按钮，不做 canvas 自绘按钮：初始版本覆盖在当前组首行右上侧的紧凑卡片；位置由 `RowMetrics.row_top - scroll_y` 计算，行完全不在视口或组不可选时隐藏。优先聚焦感知：输出编辑器聚焦时显示在输出窗格，否则显示在活动输入窗格（隐藏/不可见时退化为第一个可见输入窗格），避免同一时刻出现重复按钮与 ID。**后续位置改为 D7：不再固定右上侧。** | 现有 `render_input_pane`/`render_output_area` 的内容容器均为 `.relative()`，内部可在 canvas 后叠加绝对定位元素；按钮可复用 `style::choice_button`/`icon_button` 与 lucide 图标 |
| D3 按钮语义（拟议） | 新增 `choose_group(group, side)`（由 `choose_current` 泛化），直接对传入组合并选择，复用当前手动标记、重算、输出编辑器重置与 auto-advance 逻辑；行内条始终绑定当前组，但点击不依赖全局状态以外的隐式当前组。 | 现有 `choose_current` 的 `doc.choose(group, side)` + `sync_models`/`reset_editor_for_doc` 流程 |
| D4 导航按钮位置（拟议） | 合并上下文条统计 pill 旁、输出头部冲突计数 pill 旁、行内操作条内各放一组 `上一/下一未解决冲突`；ID 按位置区分（如 `merge-prev-unsolved-btn`、`output-prev-unsolved-btn`、`inline-prev-unsolved-btn`），避免重复 ID。状态栏不重复添加，避免窄窗口拥挤。 | `render_merge_bar` 已有未解决 pill 与 `flex_wrap`；输出头已有 `未解决 N · 已解决 M` pill；状态栏空间有限 |
| D5 外观与文案（拟议） | 行内条使用主题 token（`popover`/`muted`/`border`/角色色、`tint`）与圆角/轻阴影，不写死颜色；未解决冲突使用 danger 强调，普通差异组使用中性强调。按钮文案尽量复用现有 `采用 A`/`上一个未解决冲突`/`下一个未解决冲突` 词典键，新字面量同步 `en.yml`。 | 现代中性工作台与自定义颜色约定；`locale_dictionary_covers_ui_literals_and_english_has_no_chinese` 测试 |
| D6 失败/回退路线 | 若行内绝对定位按钮在输入/输出内容容器中与滚动、拖选或点击命中冲突，优先改为固定停靠在当前表面顶部/底部的紧凑操作条（保留相同按钮与 ID/语义）；不得退回到仅快捷键方案。 | 既有文本拖选在根 `on_mouse_move` 与输入 `on_mouse_down` 上处理，需避免事件冒泡 |
| D7 操作条定位修订（2026-12-30） | 记录最近一次输入/输出内容区点击位置（窗口坐标 + 所在表面），仅内容点击更新；点击操作条自身/工具栏/快捷键不更新锚点。水平：以点击 x 为锚点，操作条紧邻指针左/右侧（约 12px 间隙），按实际/有界条宽夹在窗格左右边距内，不因行宽大而被推到最右。垂直：用 `RowMetrics` + 滚动计算当前组首行 top 与末行 bottom，优先放在离点击 y/块边界最近且能容纳条高度的一侧（块上方或下方，留约 4–8px 间隙），与当前组行范围不相交；当前组滚出视口或上下都放不下时隐藏，不在块上覆盖显示。无同表面锚点时回退到组首行文字起点附近（约左侧 `input_text_offset`/输出文本起点 + 24px），不再固定右上角。保留聚焦感知单实例与现有按钮 ID/语义。 | 用户反馈（2026-12-30）：固定在行最右侧在宽屏时离鼠标过远，且要求不遮挡当前块内容；现有 `render_input_pane`/`render_output_area` 已在内容容器内叠加绝对定位操作条，`on_input_click`/`on_output_click` 可取得点击位置 |

## 现状与依据

- 合并条 [render_merge_bar](../../../crates/rdiff/src/ui/app.rs) 已有 `未解决/已解决/空白冲突` pill、当前组 `采用 A/B/C` 按钮、全局选择/自动解决/拆分合并/全部设为冲突/自动前进/正则；但**没有**上一个/下一个未解决冲突按钮。`render_output_area` 头部只有 `未解决 N · 已解决 M` pill，也没有导航按钮。
- 冲突选择与导航逻辑已存在：`choose_current` 对 `current_group` 调用 `doc.choose(group, side)` 并触发 `mark_unsaved`/`sync_models`/`reset_editor_for_doc` 与 auto-advance；`nav_group(direction, unsolved_only)` 从 `current_group` 顺序查找 `is_unresolved_conflict()` 并调用 `select_group`（自动滚动输入/输出并同步输出行）。目前这些只绑定在合并条按钮和快捷键 `ChooseA/B/C`、`NextUnsolved/PrevUnsolved` 上。
- 输入窗格内容区是 `.relative().flex_1()` 内放置 `paint::render_input_pane` canvas；输出窗格内容区同样在 `.relative()` 内容容器内放置 `paint::render_output_pane`；`InputModel.groups`/`OutputModel.groups` 提供组范围、类型与已选侧，`select_group`/`scroll_to_row`/`scroll_output_to_group` 已能定位当前组。输入行高统一来自 `input_metrics.metrics`（`RowMetrics`），输出来自 `output_metrics.metrics`，可据此计算覆盖条位置。
- 上一任务已为输入窗格加入字符级文本拖选：`on_input_click` / 根 `on_root_mouse_move` 在左键按下时驱动 `input_drag` 与 `text_selection`，输出编辑器也有自己的拖选状态。因此叠加按钮必须拦截/阻止事件冒泡，点击按钮后不能意外开始文本选区或改变输出光标/选区。
- 现有测试约束：`choose_button_and_keyboard_resolve_conflict`、`navigation_actions_and_pane_keyboard`、`delayed_auto_advance_jumps_after_delay_and_cancels_on_input`、`manual_changes_require_confirmation_before_global_choose`、`split_and_join_diff_groups_with_confirm_and_save_gate`、`modern_chrome_renders_at_minimum_size_light_dark_english`（1000×640 关键 id 可见 + 词典测试）；`README.md` 记录了现有合并条与快捷键表。既有 12-29/12-30 计划均已完成且无相同「冲突快捷交互」目标；本计划为新任务。

## 实施路线

### 阶段 1 · 选择与导航动作整理

- 将 `choose_current` 中「对指定组采用某侧」的核心提取为 `choose_group(group, side, cx)`（保留 `choose_current` 薄包装），确保稳定组/越界组返回既有提示；保留 manual change 标记、输出重算/编辑器重置、`auto_advance` 延迟与取消语义。
- 新增小型辅助（放置在 [app.rs](../../../crates/rdiff/src/ui/app.rs) 合适位置）：当前组首个可见输入/输出行坐标、当前组是否可选（`kind != GroupKind::Stable`）、未解决冲突数量与按钮可用性；不改动 `rdiff-core` 选择算法或保存门禁。
- 明确并处理点击事件传播：操作条容器与按钮拦截左键按下，避免落入输入文本拖选/行点击；输出侧避免触发编辑器选区/光标移动或 `dragging`。

### 阶段 2 · 行内冲突操作条

- 在输入窗格内容容器（`render_input_pane`）与输出窗格内容容器（`render_output_area`）的 canvas 后叠加紧凑操作条：
  - 仅合并模式、当前组存在且非 `Stable`、未打开模态弹层时显示；
  - 行内条包含：`上一未解决冲突`/`下一未解决冲突` 图标按钮 + `采用 A/B/C` 紧凑按钮（角色色点/选中态；两文件合并隐藏 C；tooltip 复用 `Alt+1/2/3`、`Shift+F7`/`F7` 提示）；
  - 聚焦感知：根焦点显示在活动输入窗格（活动窗格隐藏时取首个可见输入窗格），输出编辑器焦点显示在输出窗格首位行/冲突占位行旁；当前组完全滚出视口时隐藏，滚动/导航/选择后随帧更新；
  - 使用稳定唯一 IDs（如 `inline-prev-unsolved-btn`、`inline-next-unsolved-btn`、`inline-choose-A-btn`/`B`/`C`），按钮点击分别为 `nav_group(-1/1, true)`、`choose_group(current_group, Side::A/B/C)`，并 `cx.notify()`。
- 视觉：主题 token 圆角卡片 + 轻边框/阴影，不遮挡行号/摘要列与冲突标记；在 1000×640、三栏并排/上下、亮/暗与自定义角色色下不溢出、不遮挡主要内容。

### 阶段 3 · 可见未解决冲突导航按钮

- 在合并上下文条 `未解决冲突 N` pill 旁增加 `merge-prev-unsolved-btn` / `merge-next-unsolved-btn`；在输出头部 `未解决 N · 已解决 M` pill 旁增加 `output-prev-unsolved-btn` / `output-next-unsolved-btn`。
- 复用同一按钮构建辅助：图标用 `ChevronUp`/`ChevronDown`（或 `ArrowUp`/`ArrowDown`，沿用 `style::icons` 现有风格），tooltip 含动作名与当前快捷键（`self.key_hint("prev_unsolved")` / `"next_unsolved"`），`unsolved == 0` 或非合并模式时禁用；点击调用 `nav_group(-1, true)` / `nav_group(1, true)`，保留无更多冲突 toast 与不循环语义。
- 确认合并条 `flex_wrap` 与输出头在 1000×640 下仍容纳全部原有关键 id，不产生裁切/重复元素 ID。

### 阶段 4 · 测试、文档与真实窗口验收

- 无头 GPUI 测试：
  - 行内条：两冲突合并会话中点击 `inline-choose-A/B/C-btn` 解决对应组、输出与 `unsolved/solved` 计数更新、`saved_ok` 标记未保存；两文件合并隐藏 C；稳定组/非合并/弹层时不存在；点击不改变输入文本选区或输出编辑器选区/光标。
  - 导航：点击 `merge-prev/next-unsolved-btn`、`output-prev/next-unsolved-btn`、`inline-prev/next-unsolved-btn` 能跳到下一个/上一个未解决冲突并滚动同步，跳过已解决/非冲突组；无未解决时禁用/无错；原 `F7`/`Shift+F7` 快捷键行为不变。
  - 现有 choose/auto-advance/global/split-join/最小窗口测试继续通过；扩展 `modern_chrome_renders_at_minimum_size_light_dark_english` 检查新按钮在 1000×640 亮/暗/English 可见与 tooltip。
- 同步 `crates/rdiff/locales/en.yml`（新增界面字面量必须英文无中文）、`README.md`（合并条/行内操作条/导航按钮说明，保留快捷键表并注明 tooltip）。
- 运行 `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`；真实窗口验证前 `cargo build -p rdiff` 确认 `target/debug/rdiff.exe` 为新构建（避免旧二进制），用含 2 个未解决冲突的合并窗口点击行内 A/B/C 与上一/下一按钮并截图/断言输出计数；记录结果到计划/进度。

## 结果记录

- **实现**：[app.rs](../../../crates/rdiff/src/ui/app.rs) 新增 `choose_group`、`render_unsolved_nav_buttons`（合并条/输出头/行内三个位置唯一 ID）、`render_inline_conflict_bar`、输入/输出内 `RowMetrics` 定位与聚焦感知单实例覆盖、事件冒泡拦截；[style.rs](../../../crates/rdiff/src/ui/style.rs) 增加未解决冲突图标 token；`en.yml` 补充「上一个/下一个未解决冲突」英文条目；`README.md` 补充行内操作条与导航按钮说明。
- **自动化验证**（最后编辑后）：`cargo fmt --check`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace`（rdiff 118 项 + CLI 8 项 + core 60 项全部通过）。新增测试：
  - `merge_inline_conflict_actions_and_visible_unsolved_nav`（行内 A/B/C 解决对应组、合并条/输出头/行内上一/下一个导航、输出聚焦切换到输出窗格行内条、event propagation 不改文本选区/行选区、无未解决时禁用、稳定组隐藏、tooltip 含快捷键）；
  - `inline_conflict_bar_hides_third_side_and_diff_mode`（两文件合并隐藏 C、diff 模式不显示）；
  - `inline_conflict_bar_top_clamps_and_hides_offscreen_groups`（折行行高、滚动与视口边界）；
  - 扩展 `modern_chrome_renders_at_minimum_size_light_dark_english` 覆盖新按钮在 1000×640、亮/暗、English 可见。
- **真实窗口验证**：`cargo build -p rdiff` 重建后运行含 2 个未解决冲突的三路合并窗口（1100×720）：
  - 截图确认合并条「未解决冲突 2」旁与输出头计数旁出现上一/下一个图标按钮，输入窗格当前冲突行旁显示行内操作条；
  - Win32 鼠标点击行内「采用 B」：未解决冲突 2→1、已解决 0→1、输出替换为 B 内容、B 按钮选中；
  - 点击行内下一个未解决冲突：当前组跳到第 2 个冲突、工具栏显示 3/3、行内条移动到第 5 行冲突旁；
  - 点击行内「采用 C」：未解决冲突 0、已解决 2、保存按钮可用、输出为 B+C 混合结果；
  - 验证进程已结束并清理临时文件；`target/debug/rdiff.exe` 为本次构建（00:28）。

## 后续修订：操作条贴近鼠标且不遮挡当前块（2026-12-30）

**用户反馈**：当前操作条固定在行最右侧，屏幕较宽时离鼠标太远，不方便操作；希望操作条离鼠标较近，同时不遮挡当前冲突块内容。

**现状依据**：[app.rs](../../../crates/rdiff/src/ui/app.rs) 当前 `render_input_pane` / `render_output_area` 把行内条以 `.absolute().top(px(top)).right(px(6/8))` 固定在最右侧；`inline_conflict_bar_top` 只按当前组首行计算 y，未避开整组行范围；`on_input_click` / `on_output_click` 已有真实点击坐标可用于锚点，但尚未记录。

**修订决策（D7 细化）**：

- **锚点**：新增最近一次内容区点击状态（窗口坐标 + 表面：输入 side 或输出）。仅在输入/输出内容区左键点击（通过滚动条命中检查后）更新；点击行内操作条自身（已有 stop_propagation）、合并条/输出头按钮或快捷键不更新锚点。切换表面（输入↔输出）时使用该表面最近锚点；无锚点或当前组通过键盘/工具栏导航改变且同表面锚点不可用时，回退到当前组首行文字起点左侧附近，不再贴右边缘。
- **水平定位**：以点击 x 为基准，将操作条紧邻指针放置（优先右侧，右侧空间不足则放左侧），保持约 12px 间隙并夹在窗格内容左右边距内；宽屏/宽窗格下不再因行宽大被推到最右。实现需按操作条有界/实际宽度避免溢出或覆盖左右滚动条区域。
- **垂直定位**：按 `RowMetrics` + 当前滚动计算当前组首行 top 与末行 bottom（折行变高生效）；在块上方或块下方选择离点击 y/块边界更近且有足够高度的一侧，与块边界留 4–8px 间隙。操作条矩形与当前组任何可见行不相交；当前组完全滚出视口时隐藏；若块上下均无可容纳空间（块占满视口），隐藏行内条且不覆盖块内容（合并条/输出头/快捷键仍可用）。
- **渲染结构**：保留现有聚焦感知单实例和全部按钮 ID/行为；输入/输出各自计算 `InlineBarPlacement { x, y, align }`（或等价）并叠加到内容容器。调整/替换现有 `inline_conflict_bar_top` 及其单测。

**修订实施路线**：

1. 在 `app.rs` 增加点击锚点状态与记录（`on_input_click` / `on_output_click` 在滚动条拖拽检查后记录；行内条按钮 stop_propagation 不改变锚点；会话/对齐重置时清理）；提取可测试的定位纯函数，输入/输出共用（传入视口尺寸、`RowMetrics`、组行范围、滚动、锚点或回退 x、条高度/宽度/边距）。
2. 输入与输出内容容器改用新的水平/垂直定位结果渲染操作条；保留现有 `conflict-inline-bar` 及按钮 ID；为条设置稳定/有界宽度以便夹紧（或按实际宽度，验收须保证不溢出）。
3. 测试与验收：
   - 定位单测：宽窗格点击左/中/右时操作条紧邻点击 x（非最右）；点击近右边时翻转到左侧且不越界；块上方/下方空间不足时正确选边；当前组折行变高、部分/完全滚出视口、块占满视口隐藏；无锚点回退左侧。
   - 无头 GPUI：在 `open_app_sized(..., 1600., 800.)` 的合并窗口点击冲突行左侧/中部，读取 `inline-choose-A-btn` 与输入/输出 `bounds`，断言操作条水平靠近点击 x、竖直区间不与当前组可见行区间相交、不越过窗格边界；点击操作条按钮不改变锚点/选区；输出聚焦与导航按钮切换组后仍遵守不遮挡规则；原行内选择与导航测试保持通过。
   - 真实窗口：重建 `target/debug/rdiff.exe`，在宽窗口（如 1500×850）合并会话点击冲突行左侧，截图确认操作条在鼠标附近且不覆盖冲突块行；点击采用与下一冲突按钮验证行为；记录截图/结果。
   - `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿；README 中行内操作条说明补充“贴近点击位置、避开当前冲突块、空间不足隐藏”。

**修订结果（2026-12-30）**：

- **实现**：[app.rs](../../../crates/rdiff/src/ui/app.rs) 新增 `InlineSurface`/`InlinePointerAnchor`（`on_input_click`/`on_output_click` 记录点击锚点，`pick_initial_selection`/手动对齐/重排清空）、`InlineBarPlacement` 与 `inline_conflict_bar_placement` 纯函数：水平紧邻点击 x（右优先、溢出翻左、窄窗格夹在边距内），垂直按 `RowMetrics` 置于当前组上方或下方最近可用侧、与组行范围不相交；无空间/滚出视口返回 `None`。输入/输出叠加层改为按 `(x, y)` 定位并给操作条固定紧凑宽度，按钮 `flex_1` 填满宽度。无锚点回退到文字起点左侧附近。
- **自动化验证**：`cargo fmt --check`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace`（rdiff 119 项 + CLI 8 项 + core 60 项全通过）。新增/更新：
  - `inline_conflict_bar_placement_tracks_pointer_and_avoids_group`（点击左/右、上方/下方选择、窄窗格夹紧、无锚点回退、滚出/满视口隐藏）；
  - `inline_conflict_bar_tracks_pointer_and_avoids_current_group`（1600×800 宽窗口真实点击坐标：操作条紧邻点击、翻转左侧、不与当前组行区间相交、按钮不越出固定宽度、点击按钮不改变锚点、输出窗格点击锚点与避块）；
  - 既有行内选择/导航/最小窗口/词典测试继续通过。
- **真实窗口验证**：重建 `target/debug/rdiff.exe` 后运行 1500×800 合并窗口：点击第 2 行冲突左侧后，行内操作条出现在点击点右下方（紧邻鼠标）、位于第 2–3 行冲突块下方不遮挡当前组；点击操作条「采用 B」后未解决 1/已解决 1、输出替换为 B，操作条保持在点击附近；临时进程与文件已清理。`target/debug/rdiff.exe` 为本次构建（00:39）。

## 风险与检查点

- **事件冒泡与文本拖选**：行内按钮在输入/输出内容容器内，点击按钮若冒泡到 `on_input_click` 或输出 `on_mouse_down`，会改变行选择/文本选区或输出光标；必须拦截并加入回归断言。
- **坐标与滚动/折行**：行内条位置依赖 `RowMetrics`（变高折行）与滚动偏移、窗格高度/隐藏/并排上下；当前组首行滚出视口时不能悬浮在错误位置；需覆盖折行、上下布局与滚动。
- **重复 ID**：同一操作条在多个窗格同时渲染会造成 ID 冲突和测试歧义；采用聚焦感知单实例或前缀区分，并验证每帧仅预期 ID 存在。
- **遮挡与最小尺寸**：行内条可能盖住文字；限制为当前组紧凑按钮、右上角放置，验证 1000×640 三栏仍可读且主要按钮不被裁切。
- **自动前进/选择态**：`auto_advance` 延迟应在手动选择/导航时按既有规则取消或推进；不得因为行内按钮触发重复重算或跳过组。
- **弹层与焦点**：Options/Settings/GlobalMenu/Confirm 打开时按钮不可见/不可点；输出编辑器聚焦与根焦点切换时操作条正确切换表面。
- **旧二进制陷阱**：真实窗口验证前确认新构建时间戳；若旧进程占用 `target/debug/rdiff.exe`，记录并采用隔离构建路径验证。
- **停止条件**：R1–R3 的无头测试、全量检查与真实窗口验证全部通过后完成；若行内覆盖条不可行，按 D6 回退为停靠条并保留验收语义，不降级为仅快捷键。
