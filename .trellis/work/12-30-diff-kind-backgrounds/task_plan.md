# 差异块语义背景色与视觉区分

## 当前状态与下一步

- 状态：已完成（提交 `f1e8fa3c79`）
- 用户目标：差异块用明显但自然的背景色区分新增、减少、更改、移动、空白差异
- 当前下一步：无；后续可选扩展：概览条语义色、更宽松的移动检测
- 关联但独立的前置计划：`.trellis/work/12-30-diff-block-navigation/task_plan.md`（已完成差异块导航；本计划只扩展视觉分类，不改变导航分组算法）

## 用户请求

> 我希望差异块能有区分明显的背景色能让我知道是新增？减少？更改？移动？空白？并且我希望颜色和UI界面其他颜色融合的比较自然

## 调研结论

### 当前实现

- `InputModel` 目前只有 `changed / conflict / whitespace_only` 三个行标志（`crates/rdiff/src/view_model.rs:60`、`:95`），没有新增、减少、更改、移动等行级语义。
- 输入窗格背景色目前是：
  - 未解决冲突：`conflict_bg`（危险色系）
  - 仅空白差异且开启空白高亮：`ws_delta_bg`
  - 其他 changed：按窗格 `side_bg` 使用 A 灰 / B 蓝 / C 绿
  - 这与“差异类型”无关，连续多行虽然已是一个导航块，但背景仍只靠窗格颜色区分。
- 现有自定义颜色覆盖在 `paint.rs:167-220`：`diff_bg` 会把 A/B/C 背景统一覆盖，`conflict_bg`、`ws_delta_bg` 单独覆盖；需要保留兼容语义。
- 输出编辑器与输入窗格共享同一套 `Palette`，但输出行当前只用 `conflict_bg / edited_bg / selection_bg / current_bg`（`paint.rs:1470-1535`）。
- HTML 导出目前只有 `changed / conflict / ws` 三个行类（`crates/rdiff/src/export.rs:200-214`、`:268-276`），需要与新语义色一致。
- 语法高亮已在 `SyntaxPalette` 中采用“亮/暗独立、语义角色配色、无自定义设置项”的方案（`paint.rs:55-125`），本计划沿用同一视觉架构。

## 已确认决策

1. **分类粒度**：按对齐行（aligned row）计算语义类型，颜色铺满整行；同一差异块内可以出现不同颜色的行（例如替换块中减少行红色、增加行绿色）。块的导航/计数继续使用上一计划的 `delta_blocks`，不改变块边界。
2. **五种语义色**：
   - 新增：绿色系
   - 减少：红色系
   - 更改：蓝色/天蓝色系
   - 移动：紫色系
   - 空白差异：琥珀/中性黄色系
   - 未解决冲突继续保持危险红色优先；解析后的冲突组再按语义类型着色。
3. **亮/暗主题匹配**：不改用外部主题；新增 `DiffKindPalette`，参考 `SyntaxPalette::for_mode(dark)` 提供两套低饱和、低透明度背景色和实色强调色。背景色以 `theme.background` 为基底，透明度约 0.14–0.20，保证文字和现有语法高亮可读；边框/摘要条用实色。
4. **高亮分层**：保持现有优先级，但改为叠加而不是互相覆盖：
   - 稳定行 → 语义背景（默认主题背景）
   - 差异行 → 对应语义背景
   - 空侧占位行 → 保留中性 `filler_bg` 叠加在语义背景上（不抹掉整行色彩）
   - 未解决冲突 → `conflict_bg` + 危险色摘要条
   - 选区/当前行 → 在语义背景上叠加半透明 `selection_bg`/`current_bg`，不替换语义色
   - 细粒度字符差异 → 继续叠加在文字范围的 `fine_bg`
5. **移动识别**：保守的整块精确匹配，不做模糊匹配：
   - 只对纯新增/减少的连续块尝试配对。
   - 比较块的完整行序列（逐行原文相等，不做空白归一化）；源块与目标块都标记为 `Moved`。
   - 两路 diff 比较 A 的纯减少块与 B 的纯新增块；三路按 A↔B、A↔C 两个分支分别配对。
   - 含修改行、空白归一化后才相等的块不判为移动；重复块按顺序确定性配对。
6. **空白差异**：仅在既有“高亮空白差异”设置开启时显示专用空白色；关闭时按更改色显示，保留现有设置语义。
7. **兼容现有自定义颜色**：
   - 不新增设置项；默认使用语义色。
   - `diff_bg` 若被用户设置，仍作为统一覆盖色作用于所有 changed 行（旧配置行为不破坏）。
   - `conflict_bg`、`ws_delta_bg` 继续覆盖对应语义。
   - `side_a/side_b/side_c` 继续用于窗格标识/头部/概览等，不再作为默认 changed 行背景。
8. **可识别性**：差异下拉菜单中加入紧凑颜色图例（新增/减少/更改/移动/空白），中英文 locale 同步；摘要列继续保留标记，颜色与图例一致。

## 关键设计与实现位置

### 数据模型：`crates/rdiff/src/view_model.rs`

- 新增：
  ```rust
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub enum RowDiffKind {
      Unchanged,
      Added,
      Removed,
      Modified,
      Moved,
      Whitespace,
  }
  ```
- `InputModel` 增加 `pub row_kinds: Vec<RowDiffKind>`，与 `rows` 等长。
- 提取纯函数 `classify_row_kinds(rows, three_way, whitespace_only, line_texts)`：
  - 先根据行槽位与 fine diff 判定基础类型：
    - 两侧/相关窗格都存在且仅空白差异 → `Whitespace`
    - 基准/对端缺失且本侧有行 → `Added` / `Removed`
    - 存在内容差异 → `Modified`
  - 再对纯新增/减少的连续块做移动配对，命中后改为 `Moved`。
- `InputModel::build` 增加可选行文本参数（`Option<&[Vec<String>; 3]>`），用于移动检测；无法提供文本的统计/纯测试调用可传 `None`（退化为不做移动识别）。UI 初始化/刷新与 HTML 导出传入 `session` 的实际行文本。
- 保留 `changed / conflict / whitespace_only / delta_blocks` 的现有含义，避免影响导航、统计、自动解决。

### UI 配色：`crates/rdiff/src/ui/paint.rs`

- 新增 `DiffKindPalette`（与 `SyntaxPalette` 并列）：
  - `added_bg / added_accent`
  - `removed_bg / removed_accent`
  - `modified_bg / modified_accent`
  - `moved_bg / moved_accent`
  - `whitespace_bg / whitespace_accent`
  - 亮/暗分别调色，全部低透明度叠在主题背景上。
- `Palette` 增加 `diff_kinds: DiffKindPalette` 与 `uniform_diff_bg: Option<Hsla>`。
- `apply_color_overrides` 保持：
  - `diff_bg` → `uniform_diff_bg = Some(color)`
  - `ws_delta_bg` → 覆盖 `whitespace_bg` 及对应强调色
  - `conflict_bg` 保持原覆盖。
- 输入行绘制（`paint.rs:834` 附近）：
  - 根据 `model.row_kinds[row]` 选择背景与摘要条颜色/形状；
  - `filler_bg` 作为叠加层，不覆盖语义底色；
  - 选区/当前行用二次 quad 叠加；
  - 冲突优先于语义色；
  - 空白高亮关闭时 `Whitespace` 按 `Modified` 绘制。
- 输出行（`paint.rs:1494` 附近）保持现有冲突/编辑语义；若行来自差异组且非冲突/未编辑，可用对应语义色，避免与输入窗格视觉割裂（若实现成本高，保持输出仅现有语义，不阻塞主目标）。

### HTML 导出：`crates/rdiff/src/export.rs`

- 行 class 改为 `added / removed / modified / moved / whitespace`（保留 `conflict` 优先）。
- CSS 增加对应的浅色背景类，使用与窗口亮色主题一致的色系；`changed` 可作为兼容类保留或移除并更新测试。
- 导出仍保持纯文本对比可读性，细粒度 `.fine` 与语法 `.syn` 叠加不变。

### 图例与文案

- `crates/rdiff/src/locales/zh-CN.yml`、`en.yml`：
  - 新增 `新增` / `减少` / `更改` / `移动` / `空白差异`（或统一叫 `空白`）与图例标题。
- 差异下拉（`ui/app.rs` 的 `render_delta_menu`）底部加入 5 色小圆点/色块 + 文案，使用主题文字色；面板尺寸保持紧凑，避免 1000px 窄窗口溢出。
- README 的差异查看说明补充语义色说明；不新增配置项。

## 验收与证据

| ID | 验收结果 | 证据 / 检查 |
|---|---|---|
| R1 | 两路 diff 能区分新增、减少、更改、空白差异，行背景和摘要条颜色正确 | `view_model` 分类单测 + 真实窗口浅/暗截图 |
| R2 | 移动块被准确识别为 `Moved`，原位置和目标位置同色；普通修改/空白不被误判为移动 | `view_model` 移动单测（含重复块/不完整匹配反例）；HTML 导出检查 |
| R3 | 三路合并中新增/减少/更改按行正确着色；未解决冲突仍优先显示冲突色，解析后恢复正常语义色 | UI 合并截图 + 分类单测 + 冲突/已解决状态断言 |
| R4 | 选区、当前行、空侧占位、细粒度字符差异不会覆盖掉语义背景；亮/暗主题下文字对比度可读 | 真实窗口截图 + paint/palette 测试；检查 `filler` 与 current 叠加顺序 |
| R5 | 颜色与现有中性 UI 和语法高亮协调，图例可帮助识别；1000×640 英文布局不溢出 | 真实窗口浅/暗、1000×640 截图；delta menu 图例测试 |
| R6 | 现有 `diff_bg`、`conflict_bg`、`ws_delta_bg` 自定义行为不回归；空白高亮开关语义保持 | 现有 paint 自定义颜色测试更新/新增；设置行为手动/单测 |
| R7 | HTML 导出包含语义色类且冲突/细粒度/语法组合正常 | export 单测 + 生成 HTML 检查 |

## 验收记录（2026-12-30）

- R1/R2/R3/R4：真实窗口已验证暗色/亮色主题；新增样例行显示减少红、更改蓝、空白琥珀、移动紫，合并冲突保持危险红优先；`view_model` 3 项分类/移动单测通过。
- R5：差异下拉显示五色图例（新增/减少/更改/移动/空白差异）；中英文 locale 已补齐；窗口截图检查与现有中性界面协调。
- R6：`diff_bg` 统一覆盖、`conflict_bg`、`ws_delta_bg` 覆盖测试已更新并通过；空白高亮关闭时按更改色显示。
- R7：`export` 新增语义行类测试并通过。
- 命令：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`（152 + 8 + 60 通过）。

验证命令：
- `cargo fmt --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- 触及真实窗口时补浅色/暗色及 1000×640 截图检查

## 实施阶段

### 阶段 1：分类模型与移动检测

1. 在 `view_model.rs` 增加 `RowDiffKind`、行分类函数和 `InputModel::row_kinds`。
2. 接入行文本参数，更新 app/export/stats/tests 的 `InputModel::build` 调用。
3. 实现保守移动配对，覆盖两路与三路分支；补单测：
   - 新增/减少/更改/空白基本判定
   - 连续块的移动源/目标匹配
   - 修改后的相似块不匹配
   - 空白归一化不触发移动
   - 三路冲突行不破坏分类

### 阶段 2：配色、绘制与图例

1. 增加 `DiffKindPalette` 与 `Palette` 字段，完成亮/暗色值；接入 `apply_color_overrides`。
2. 改造输入/输出行背景、摘要条、占位/选区/当前行叠加顺序；保证 conflict 优先。
3. 差异下拉增加五色图例并补中英文 locale。
4. 更新/新增 paint palette 测试与 app 图例测试。

### 阶段 3：导出、文档与真实窗口验收

1. `export.rs` 增加语义行类与 CSS，更新 HTML 单测。
2. README 更新差异颜色说明（用户术语、无需实现细节）。
3. 运行 `fmt / clippy / test workspace`；启动真实窗口检查两路/三路、浅色/暗色、最小宽度布局。
4. 提交代码并更新本计划完成状态、提交号与验证结果。

## 非目标

- 不改变差异对齐算法、`delta_blocks` 分组/导航、自动解决、Split/Join 语义。
- 不新增用户可配置的语义颜色选择器（沿用主题匹配方案；既有自定义颜色键保持兼容）。
- 不实现模糊移动检测或块内细粒度移动追踪。
- 不改变概览条现有两态刻度语义（若需要后续单独规划）。

## 停止条件

- 阶段 1–3 的 R1–R7 均有直接证据后完成；若真实窗口不可用，保留无头测试与导出证据并明确列出未验证项。
- 若分类移动匹配会在超大文件上引入明显计算开销，先以块哈希/单次扫描保证计算发生在 `InputModel::build` 一次，不进入每帧绘制路径。
