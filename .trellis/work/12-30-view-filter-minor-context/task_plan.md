# 仅显示差异、可调上下文行与忽略次要差异

## 当前状态与下一步

- 状态：已完成（提交 `f082da2c1c`）
- 用户目标：类似 Beyond Compare 的「显示全部内容 / 只显示差异」、「忽略次要差异」，并在只显示差异时可调上下文行数（有默认值，可增减）
- 当前下一步：无；后续可选：为仅差异模式增加折叠分隔条/快捷键
- 关联前置：
  - `.trellis/work/12-30-diff-block-navigation/task_plan.md`（差异块导航，已完成）
  - `.trellis/work/12-30-diff-kind-backgrounds/task_plan.md`（语义行背景与 `whitespace_only`/`row_kinds`，已完成）

## 用户请求

> beyond compare有个功能，可以切换显示全部内容或只显示差异，还有一个忽略次要差异的功能。我希望能加上这两个功能，并且我希望只显示差异的时候可以设置要显示的上下文行数。没设置的时候要有默认值，然后可以增加或减少若干行。

## 调研结论

### Beyond Compare 行为参考

- BC 的「Minor / Ignore Unimportant Differences」把大小写、空白、注释等“技术上不同但通常不关心”的内容视为不重要差异；`Minor` 按钮关闭时这些差异不再着色/不再作为重要差异处理（[BC unimportant differences](https://beyondcompare.gitbook.io/project/text-compare/untitled-1)、[Ignore parts of your file](https://beyondcompare.gitbook.io/project/other/how-to-ignore-parts-of-your-file)）。
- BC 的仅显示差异模式保留差异块附近的上下文行；本计划采用常见默认 3 行，提供 `− / +` 步进调整。

### rdiff 当前结构

- `InputModel` 保持完整对齐行 `rows`，并有 `changed / conflict / whitespace_only / row_kinds / delta_blocks`（`crates/rdiff/src/view_model.rs`）。
- `whitespace_only` 实际由 `row_whitespace_only()` 计算，表示“按当前 `DiffOptions` 已视为等价的文本差异”：包括空白差异，以及开启忽略大小写/数字/C/C++ 注释后仅剩被忽略方面的差异；未解决冲突 `conflict[row]` 可能落在其中，需要单独保留显著。
- 输入窗格绘制、滚动、点击命中、括号/字符选区、查找高亮、行号与概览都直接用 `model.rows` 下标作为行号（`crates/rdiff/src/ui/paint.rs`、`crates/rdiff/src/row_metrics.rs`、`crates/rdiff/src/ui/app.rs`）。直接隐藏行会连带影响合并组、Split/Join、冲突导航和输出编辑，必须引入显示行映射层而不是删除模型行。
- 设置与 `--cs` 配置位于 `settings.rs` / `config.rs`；命令栏 `render_command_bar`、差异下拉 `render_delta_menu` 和弹出菜单已有统一模式。

## 已确认决策

### D1 · 视图状态与显示映射

- 新增纯逻辑 `RowViewState`（建议放在新 `crates/rdiff/src/view_filter.rs` 或 `view_model.rs`）：
  - `mode: DiffDisplayMode { All, ChangesOnly }`（默认 `All`）
  - `context_lines: usize`（默认 `3`，范围 `0..=50`，步进 1）
  - `ignore_minor: bool`（默认 `false`）
  - `visible_rows: Vec<usize>`：显示行索引 → 完整 `model.rows` 行索引
  - `model_to_display: Vec<Option<usize>>`：完整行 → 显示行
  - `delta_blocks: Vec<Range<usize>>`：经 `ignore_minor` 过滤后的有效差异块（模型行范围），用于导航/计数/过滤上下文
  - `significant: Vec<bool>`：每行是否仍为显著差异，用于状态栏计数/概览
- **完整 `model.rows`、`session.rows`、`session.doc` 不裁剪**；`current_row`、合并组、选区、Split/Join、冲突选择仍使用模型行索引，只在绘制/几何/命中/导航边界通过映射层转换。
- `visible_rows` 不包含隐藏行；`RowMetrics`/滚动仅针对显示行构建，避免在超大文件中扫描大量零高度隐藏行。

### D2 · 只显示差异的上下文算法

- 有效差异块（`delta_blocks`）每个块 `[start, end)` 扩展为：
  `[start.saturating_sub(context_lines), (end + context_lines).min(model.rows.len()))`
- 合并重叠或相邻的显示区间，然后展平为 `visible_rows`，不产生重复行。
- 上下文 `0` 时仅显示差异块行；`context_lines` 越大显示越多周围稳定行；文件首尾自然截断。
- 只显示差异模式没有任何有效差异块时，显示空态提示（“当前没有差异，可切换显示全部内容”），不伪装成完整文件。
- 差异块仍按上一计划的规则：diff 模式为连续显著 `changed/conflict` 行，合并模式为保留 Split/Join 的非 `Stable` 合并组（再经次要差异过滤）。

### D3 · 忽略次要差异语义

- **次要差异判定**：`whitespace_only[row]` 为真且 `conflict[row]` 为假；即当前 `DiffOptions` 下已按忽略方面视为相等的行（空白；以及开启「忽略大小写 / 忽略数字 / 忽略 C/C++ 注释」后仅剩这些方面的差异）。
- 开关行为（视图级，不重新对齐、不改合并结果/保存内容）：
  - 次要行按未更改行绘制（不显示语义背景/摘要条/概览刻度）；
  - 从差异导航、差异计数、状态栏「差异行」计数中排除；
  - 只显示差异模式下，次要行视为稳定行（不单独成块；仅作为显著块附近上下文出现）；
  - 未解决冲突即使 `whitespace_only` 也**永不**被忽略，继续红色显示并参与导航/过滤显著块；
  - 关闭开关后立即恢复显示与导航。
- 现有「空白差异高亮」设置保留：关闭时次要行原本按更改色显示；开启忽略次要差异后统一视为未更改。文档说明怎样组合现有忽略选项定义次要差异。

### D4 · 视图设置、持久化与入口

- 新增设置字段（`Settings` 持久化 JSON，带 serde 默认值，兼容旧配置）：
  - `show_only_differences: bool`（默认 `false`）
  - `context_lines: usize`（默认 `3`，`normalize()` 夹取 `0..=50`）
  - `ignore_minor_differences: bool`（默认 `false`）
- 新增 CLI `--cs` 配置键并在 `--confighelp` 列出：
  - `ShowOnlyDifferences` / `ContextLines` / `IgnoreMinorDifferences`
- 命令栏新增一个紧凑的「视图」图标按钮 + Popover（放在查找/空白/选项附近，图标建议 `Eye` 或 `SlidersHorizontal`，tooltip「视图」）：
  - 显示范围分段按钮：「全部内容」/「仅差异」
  - 上下文行数 stepper：`−`、`N 行`、`+`（`0..=50`，到达边界禁用；全部内容模式下仍可编辑并保存，附提示仅差异模式生效）
  - 「忽略次要差异」Switch
  - 改动立即生效并保存设置；按钮在有过滤/忽略开启时显示 active 状态
- 不新增独立快捷键；保留现有键盘导航语义并在过滤模式下跳过隐藏行。

### D5 · 显示映射下的交互语义

- 绘制/几何：
  - `InputWrapStore` 的 `side_counts` 仍按模型行缓存；构建 `RowMetrics` 时按 `visible_rows` 映射为显示行高度（显示行 `i` 使用模型行 `visible_rows[i]` 的最大换行段数）。
  - `InputPaint` 增加 `RowViewState`（或 `visible_rows` + 映射），`paint_input` 以显示行迭代，取 `model_row = visible_rows[display_row]` 绘制对应模型行；行号继续显示原始源文件行号；`current_row`/选区/查找/语法仍按模型行匹配。
  - `prepaint_input` 的可见行范围、滚动条、水平内容宽度只针对显示行计算。
- 点击/拖拽/选区：
  - `row_at_y` 得到显示行后转换为模型行；隐藏行不可命中；点击空白/过滤空态不改变当前行。
  - 键盘上/下/PageUp/PageDown/Home/End 在显示行序列上移动并映射回模型行，自动跳过隐藏行；当前行不可见时切到下一个可见差异（无则前一个/空）。
  - 文本/行选区仍以模型行/列记录；复制选区与行文本时按 `visible_rows` 过滤，只输出屏幕可见的模型行，避免复制被折叠的内容。切换视图或上下文后清理文本选区/拖拽状态，当前行移动到最近可见行。
  - `scroll_to_show`/当前行定位使用模型行 → 显示行映射；隐藏行定位到最近可见行。
- 导航/查找/概览：
  - `nav_delta`、首/当前/末差异、差异下拉计数使用 `RowViewState.delta_blocks`（有效块），不再直接用 `model.delta_blocks`；`F8` 在忽略次要差异后跳过仅次要块。
  - 查找匹配仍基于模型行保存，但 `F3`/上一个/下一个只遍历当前可见行；只显示差异模式下被折叠匹配不跳转（切回全部内容可查找）。
  - 概览条刻度与「差异行」计数使用 `RowViewState.significant`；冲突优先级不变；概览点击映射到最近可见行。
  - `F7`/未解决冲突导航只在可见且显著的未解决冲突上移动；当前组/Inline 操作条通过模型行→显示行定位，未解决冲突始终可见。
- 输出窗格保持完整输出模型，不受输入过滤影响（合并输出必须可编辑/保存完整文件）。
- HTML 导出保持完整内容，不受屏幕视图过滤影响。

## 验收与证据

| ID | 验收结果 | 证据 / 检查 |
|---|---|---|
| R1 | 全部内容 / 仅差异切换立即生效；仅差异显示每块前后 N 行上下文，重叠区间合并无重复；默认值 3 | `view_filter` 纯函数单测（context 0/1/3、块重叠、首尾边界）+ 真实窗口截图 |
| R2 | 上下文可增减并在 0–50 内夹取/持久化；全部模式下设置保留，仅差异模式立即应用 | View popover 测试 + 设置文件断言 + `--cs` 配置测试 |
| R3 | 忽略次要差异后次要行按未更改绘制、不计数/不导航/不作为差异块；未解决冲突永不忽略；关闭立即恢复 | `view_filter`/paint 状态测试 + 白色空白行/冲突样例真实窗口检查 |
| R4 | 只显示差异下滚动、点击、键盘移动、文本/行复制、行号、选区只作用于可见行且不丢行号真值 | 无头交互测试 + 复制文本断言 + 真实窗口截图 |
| R5 | 过滤模式下差异导航/计数/查找/概览/当前差异与可见行一致；F8 跳过次要块；1000×640 中英文布局不溢出 | 无头交互测试 + 1000×640 亮/暗/英文截图 |
| R6 | 合并模式保留 Split/Join/冲突选择语义；仅差异上下文、次要忽略、未解决冲突导航均正常 | 合并 UI 测试 + 真实窗口合并截图 |
| R7 | 设置 JSON/`--cs` 键向后兼容并规范夹取；旧配置无新字段时使用默认值 | `config`/`settings` 单测 + CLI 子进程测试 |
| R8 | 回归验证全部现有功能通过 | `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` |

## 验收记录（2026-12-30）

- R1/R2：`view_filter` 7 项单测与 View 弹出层无头测试通过；真实窗口验证 `show_only_differences=true, context_lines=2` 只显示差异块 ±2 行（隐藏行直接从行号跳转可见），View 弹出层可切换全部/仅差异并显示上下文 stepper。
- R3：真实窗口验证 `ignore_minor_differences=true, context_lines=2` 时空白差异行被隐藏，顶部差异计数变为 `0/2`、状态栏「差异行」从 3 变为 2；`view_filter` 单测覆盖未解决冲突保留。
- R4：键盘上下/Home/End 跳隐藏行、复制仅输出可见行、查找过滤隐藏行均有 UI 断言通过；真实窗口确认原始行号保持。
- R5：差异计数/导航/概览使用有效差异块与 `significant` 行；现有 1000×640 现代界面无头测试保持通过。
- R6：合并模式仅显示差异测试覆盖 Split 后 `delta_blocks` 保持拆分且冲突行仍可见。
- R7：`settings` 默认值/规范化（0–50）/JSON 往返/重置及 `config` 新键赋值/非法值拒绝测试通过。
- R8：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`（164 + 8 + 60 通过）。

## 实施阶段

### 阶段 1：纯逻辑视图过滤模型

1. 新建 `view_filter.rs`：`DiffDisplayMode`、`RowViewState::build(model, mode, context_lines, ignore_minor)`、上下文区间合并、`delta_blocks`/`significant` 计算、模型/显示双向映射。
2. 单元测试覆盖：全部/仅差异、context 0/1/3、多个块重叠合并、首尾截断、次要忽略、未解决冲突保留、空差异、映射往返。
3. 不改绘制/交互前先让纯逻辑测试通过。

### 阶段 2：设置、配置与请求式 UI

1. `settings.rs` 增加三个字段/默认值/normalize 夹取/JSON 读写测试；`config.rs` 增加三个 `--cs` 键和 `--confighelp`，补 CLI 配置测试。
2. `ui/app.rs` 增加应用视图状态（从设置初始化），命令栏新增 View Popover（id/文案/禁用态/tooltip），中英文 locale 补齐。
3. 设置变化时重算 `RowViewState`、清理文本选区/拖拽、校正当前行与滚动位置。

### 阶段 3：绘制、几何与交互映射

1. `row_metrics.rs`/`paint.rs`：按 `visible_rows` 构建显示行 `RowMetrics`，`InputPaint` 用显示行→模型行绘制；行号/语法/选区/当前行仍按模型行；过滤为空时显示空态提示。
2. `ui/app.rs`：统一封装 `model_to_display`/`display_to_model` 辅助方法，改造点击、拖拽、键盘行移动、Page/Home/End、滚动定位、Inline 操作条、查找、概览点击、复制选区/行文本；行号保持原始源行号。
3. 视图状态变更时维护 `current_row` 可见性、清理临时状态并重新计算 metrics/scroll。

### 阶段 4：导航、合并与验收

1. `nav_delta`/首/当前/末差异/差异菜单/状态栏/概览改用有效块与 `significant`；`F7` 冲突导航映射可见行；确认未解决冲突始终可见。
2. 合并模式验证 Split/Join、选择 A/B/C、自动前进、输出模型不受过滤影响；补合并/过滤交互测试。
3. 真实窗口验收：亮/暗主题，全部/仅差异（context 0 与 3），忽略次要差异，1000×640 中英文及合并界面；更新 README 与计划完成记录；及时 commit。

## 非目标

- 不改变 diff 对齐算法、`DiffOptions` 定义、合并组生成或保存字节。
- 不增加类似 Beyond Compare 的可编辑语法规则/关键字正则“次要差异”编辑器；次要差异沿用当前忽略选项与 `whitespace_only` 判定。
- 不对合并输出窗格、HTML 导出、统计弹层内容做行过滤。
- 不新增视图过滤快捷键（工具栏按钮与设置持久化即可）。

## 风险与应对

- **行号错位**：所有显示行必须经映射转换；禁止直接把显示行索引当模型行写入 `current_row`、`InputTextSelection` 或 merge group。
- **性能**：过滤只在模式/上下文/忽略开关/模型变化时计算 O(rows)；绘制只遍历显示行 metrics，不在每帧扫描隐藏行；wrap counts 按模型行缓存后映射。
- **隐藏内容被误复制/查找**：复制与查找统一检查 `RowViewState` 可见性；非法/不可达目标回退到最近可见行。
- **冲突/合并操作回归**：未解决冲突不参与次要忽略，所有合并操作继续使用模型行；补合并测试与真实窗口验证。
