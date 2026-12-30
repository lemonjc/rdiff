# 差异块导航：连续差异行按块处理

## 当前状态与下一步

- **状态**：已完成（提交 `4368998`）。阶段 1–3 与 R1–R5 全部完成，源码、文档与验证证据已提交。
- **目标**：把「上一个/下一个差异」「首个/当前/末个差异」和差异计数下拉从按对齐行逐行计算，改为按连续差异块（hunk）计算；连续变化的行作为一个差异块，同时保留普通方向键/翻页按行移动。
- **结论**：当前逐行行为**不是刻意设计的语义契约**，而是导航实现直接扫描了 `InputModel.changed` 行标志。核心合并模型已经按块构建 `MergeGroup`，但输入导航没有使用这个块模型；这与 KDiff3 和常见 diff 工具的行为不一致。
- **首个可用入口**：打开任意有两行以上连续差异的文件（例如修改连续的 3 行），命令栏 `1/2` 差异计数、上一/下一差异按钮与 `F8`/`Shift+F8`、`Ctrl+Home`/`Ctrl+End`/`Ctrl+Space` 均按一个差异块跳转。
- **下一步**：无；后续如需改变差异块定义（例如按分辨率/词级拆分），另开任务。

## 调研结论（回答设计疑问）

### rdiff 当前行为

- `crates/rdiff/src/ui/app.rs:2308` 的 `nav_delta` 从当前行按方向逐行扫描，命中 `model.changed[row]` 就停下，所以连续修改的 3 行会被当成 3 个差异。
- `crates/rdiff/src/ui/app.rs:5095` 的差异下拉 `current/total` 同样统计 `changed || conflict` 的行数；`jump_first_delta` / `jump_last_delta` / `jump_current_delta` 也按行定位。
- 但 `crates/rdiff-core/src/merge.rs:360` 的 `rebuild_auto` 已用 `same_group`（`merge.rs:863`）把连续行组合成 `MergeGroup`（稳定段、自动 delta、冲突块）；`crates/rdiff/src/view_model.rs:60` 的 `InputModel` 只在合并模式暴露 `groups`。也就是说，合并分组已经是块级，差异导航却是行级，两者不一致。
- `crates/rdiff-core/src/merge.rs` 的 `split_at_row_bounds` / `join_groups` 还能手动调整合并分组，块级导航应尊重这种 Split/Join 结果。

### KDiff3 的做法

- KDiff3 的差异导航（`slotGoNextDelta` / `slotGoPrevDelta`，`kdiff3/src-QT4/mergeresultwindow.cpp:635` 的 `go(eDir, eDelta)`）遍历的是 `MergeLineList`，不是原始对齐行。
- `merge()` 构造 `MergeLineList` 时（`mergeresultwindow.cpp:366` 附近）用 `sameKindCheck()`（`:306`）把连续同类型行合并进同一个 `MergeLine`，并维护 `srcRangeLength`；每个 `MergeLine` 的 `bDelta` 表示一个差异段。
- 因此 KDiff3 的一处连续差异（多行替换/多行增删）是一个导航单位；首/末差异跳到对应 `MergeLine`，Split/Join 改变 `MergeLine` 分组后导航也随之变化。

### 常见差异工具的做法

- Git diff 的 hunk 会把相邻的修改行归并为同一 hunk；`git diff` 的 hunk 是连续行块。
- VS Code diff editor 的 “Go to Next/Previous Change” 使用 block 级 change range；Meld/Beyond Compare 的下一差异同样按连续差异段跳转。
- 结论：连续差异行合并为块是主流语义；逐行跳转只在用户主动选择“按行移动”时出现。

## 已确认决策与边界

| 编号 | 决策 | 说明 |
| --- | --- | --- |
| D1 | 导航单位是差异块 | 差异块由连续包含变化/冲突的对齐行组成；块内行不重复作为多个差异跳转。 |
| D2 | 合并模式尊重现有分组 | 合并模式下以 `InputModel.groups` 中 `GroupKind != Stable` 的 `MergeGroup` 为块，保留 Split/Join 对导航单位的影响；普通 diff 模式（无 merge groups）按 `changed || conflict` 计算连续块。 |
| D3 | 跳转位置 | 下一个/上一个差异跳到相邻块的起始行；首个/末个差异跳到首/末块起始行；当前差异若光标已在块内则回到该块起始行，否则跳到下一个块起始行。 |
| D4 | 差异计数含义 | 差异下拉的 `当前/总数` 改为块计数；当前值按 `block.start <= current_row` 计数。状态栏「差异行」仍明确是行数，不改为块数。 |
| D5 | 保留逐行导航 | 方向键、PageUp/PageDown、Home/End 仍是普通行移动；不改动冲突导航（未解决冲突已有块/组语义）和概览条逐行刻度。 |
| D6 | 不改变数据模型算法 | 不改变 diff/align/merge 决策和 `same_group` 规则；只新增投影出的 `delta_blocks` 并接入导航/菜单。 |

## 项目证据

- [crates/rdiff/src/view_model.rs](../../../crates/rdiff/src/view_model.rs)：`InputModel` 当前保存 `changed`、`conflict`、`row_group`、`groups`，没有预先计算差异块；适合在 `InputModel::build` 中追加 `delta_blocks: Vec<Range<usize>>`，供 UI 帧只读复用，避免每帧扫描。
- [crates/rdiff/src/ui/app.rs](../../../crates/rdiff/src/ui/app.rs)：`nav_delta`（约 2308）、`jump_first_delta` / `jump_last_delta` / `jump_current_delta`（约 3180）、`render_delta_menu`（约 5095）是全部需要接入块逻辑的入口；`next-delta-btn`、`prev-delta-btn`、`delta-menu-btn` 和快捷键最终都调用这些函数。
- [crates/rdiff-core/src/merge.rs](../../../crates/rdiff-core/src/merge.rs)：`rebuild_auto` / `same_group` / `split_at_row_bounds` / `join_groups` 已是块级语义，直接复用 `doc.groups`，不重复造规则。
- [docs/architecture.md](../../../docs/architecture.md)：第 75 行的导航描述当前只写了“当前/下一个差异”，实施后补上“连续差异块”的契约说明。
- 现有测试 `navigation_actions_and_pane_keyboard` 只有互不相邻的单行差异（行 1、3、5），没有覆盖连续行；新增测试必须覆盖连续块与当前行位于块内的边界。

## 结果与验收

| 请求 | 工作与可验证证据 | 当前状态 |
| --- | --- | --- |
| R1 · 连续差异块导航 | 两文件 diff 中连续修改 3 行 + 另一处连续修改 2 行：下一/上一差异只在两个块起始行间跳转，不逐行停留；`F8`/`Shift+F8`、命令栏按钮、`Ctrl+Home`/`Ctrl+End`/`Ctrl+Space` 行为一致。 | 已完成；`delta_navigation_groups_contiguous_rows_into_blocks` 与真实窗口样例验证 `0/2 → 1/2（行 2）→ 2/2（行 7）` |
| R2 · 计数与菜单 | 上述文件差异下拉显示 `1/2`、`2/2` 等块计数；首个/当前/末个差异按钮分别跳到首块/当前或下一块/末块起始行；光标在块中间时「当前差异」回到当前块起始行。 | 已完成；`delta_navigation_groups_contiguous_rows_into_blocks` 覆盖计数、末尾提示、块内当前行、首/末块起始 |
| R3 · 合并模式与 Split/Join | 三路合并的连续冲突/自动 delta 按一个块导航；拆分合并组后块数增加并分别可跳转；合并组后重新按一个块处理，输出内容与已有冲突/采用行为不变。 | 已完成；`view_model::delta_blocks_follow_merge_groups_and_split_join` 与 `merge_delta_navigation_tracks_split_and_join_groups` 覆盖 |
| R4 · 边界与回归 | 光标位于块前、块中、块后、首行/末行、相邻 Split 块均不越界、不重复停留；状态栏「差异行」仍为行数；现有 `navigation_actions_and_pane_keyboard` 和全部测试通过。 | 已完成；新增与既有导航测试全部通过，真实窗口状态栏仍显示 `差异行 5` |
| R5 · 质量门禁 | `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿；补充无头 GUI 导航测试，并在真实窗口确认差异下拉计数与跳转。 | 已完成；fmt/clippy 通过，workspace 测试全部通过，真实窗口截图确认块计数与跳转 |

## 推荐实施路线

### 阶段 1 · 计算差异块投影（无 UI 行为变化）

1. 在 `crates/rdiff/src/view_model.rs` 的 `InputModel` 增加：
   - `pub delta_blocks: Vec<Range<usize>>`
   - 在 `InputModel::build` 中计算：
     - 若 `merge == true` 且 `doc` 提供非空 `groups`：收集 `groups.iter().filter(|g| g.kind != GroupKind::Stable).map(|g| g.rows.clone())`；
     - 否则扫描 `0..rows.len()`，把连续满足 `changed[row] || conflict[row]` 的行合并为 `Range`；
     - 空输入得到空 `Vec`；块按起始行升序且不重叠。
   - 提供 `pub fn delta_block_count(&self) -> usize`（或直接读字段）与可选查找辅助函数。
2. `view_model` 单测：
   - 两文件连续变化行合成一个块，间隔未变化行拆成两个块；
   - 三路合并 `delta_blocks` 与 `groups` 的非稳定组一致；
   - Split/Join 后重新 build 的块数变化；纯空白/无差异返回空。

### 阶段 2 · 接入导航、菜单与计数

1. `crates/rdiff/src/ui/app.rs`：
   - `nav_delta`：
     - `direction > 0` 选 `delta_blocks.iter().find(|b| b.start > self.current_row)`；
     - `direction < 0` 选 `delta_blocks.iter().rev().find(|b| b.end <= self.current_row)`；
     - 命中后 `select_row(block.start, false, cx)` + `scroll_to_row(block.start)`，不命中保留现有首/末提示。
   - `jump_first_delta`：`blocks.first().map(|b| b.start)`；
   - `jump_last_delta`：`blocks.last().map(|b| b.start)`；
   - `jump_current_delta`：优先查找包含当前行的块（`start <= current_row < end`）取其 `start`；否则查找 `start > current_row` 的下一块；无块时保留「当前没有差异」。
   - `render_delta_menu`：`total = model.delta_blocks.len()`，`current = blocks.iter().filter(|b| b.start <= current_row).count()`；首/当前/末按钮继续调用上述方法，按钮标签格式不变。
   - 保留 `nav_group` / 未解决冲突导航对 `OutputModel.groups` 的现有逻辑。
2. 不改变状态栏差异行计数、概览条标记、行选择/滚动与编辑器行为。

### 阶段 3 · 自动化与真实窗口验收

1. 更新/新增 `app.rs` 无头测试：
   - 两文件 diff：行 `1..=3` 和行 `6..=7` 连续变化；断言 `nav_delta(1)` 从行 0 到 1 再到 6，`nav_delta(-1)` 从 6 回 1；首/末/当前差异行为；差异菜单计数为 `1/2`、`2/2`；块内行 2 执行当前差异回到 1；未变化行执行下一差异到下一块起始。
   - 三路合并：连续冲突块只算一个块；调用 Split/Join 后块数、导航目标符合新分组；原有单行差异测试保持通过。
2. 检查所有使用 `delta-menu-btn` / `nav_delta` 的既有测试，更新仅因块语义改变而失效的断言（不重新固定旧行语义）。
3. 运行：
   - `cargo fmt --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
4. 真实窗口启动带连续差异的样例文件，确认 `F8`/按钮跳转、`当前/总数` 下拉显示为块计数；如有 UI 文案需补充，更新 `README.md` / `docs/architecture.md` 的导航语义说明。

## 非目标

- 不改 diff 对齐、细粒度字符 diff、合并决策、Split/Join 核心语义。
- 不改未解决冲突的上一/下一个导航、冲突组采用/自动前进、自动解决与全局选择。
- 不改状态栏「差异行」的行语义、概览条逐行刻度和查找匹配导航。
- 不新增“按行/按块”导航模式开关；默认即块级差异导航。
