# 差异显示可解释性与关联增强（第一轮）

- 状态：已完成（实现提交 `efb6a6dea7`）
- 日期：2026-12-30
- 用户请求：“规划并执行”（承接差异显示工具调研后的 P0/P1 改进建议）

## 来源

- 调研结论：`.trellis/work/12-30-fine-diff-visibility/task_plan.md`、`docs/features.md`
- 现有实现：
  - `crates/rdiff/src/ui/app.rs`：差异下拉图例、概览、状态栏、输入窗格参数
  - `crates/rdiff/src/ui/paint.rs`：行背景、行内高亮/标记、概览绘制
  - `crates/rdiff/src/view_model.rs`：`InputModel`、`RowDiffKind`、移动块识别
  - `crates/rdiff-core/src/merge.rs`：`classify_row` / `MergeClass` 三路行分类

## 本轮范围

1. **P0：差异图例与说明**
   - 差异下拉图例补充未解决冲突、行内强高亮/下划线、纯插入/删除竖向标记、冲突优先级说明。
   - 差异按钮 tooltip 说明可查看颜色与标记图例。
   - `docs/features.md` 增加“颜色、下划线和标记代表什么（与哪一侧/哪个基准比较）”说明。

2. **P1：三路分支来源标识**
   - `InputModel` 增加每行分支来源：`B`、`C`、`B=C`、`B≠C`（基于 `classify_row` / `MergeClass`）。
   - 三路模式下状态栏显示当前行分支来源 pill；未解决冲突使用危险色。两路模式不显示。

3. **P1：移动块配对高亮与概览连线**
   - `InputModel` 增加 `moved_partner`：移动源行与目标行一一对应（当前精确块匹配）。
   - 选中/光标位于移动行时，对应侧移动行叠加紫色高亮与上下边线（仅当对侧行可见）。
   - 概览条在普通模式下用淡紫色竖线连接可见的移动源/目标位置。
   - 状态栏显示移动配对行号提示。

## 明确不在本轮（后续单独规划）

- 逐 hunk 展开/折叠分隔行（需要合成行模型，影响全部几何和交互）。
- 行内粒度切换（词/字符/关闭）与修改块智能拆分/行配对规则。
- 语义色/行内色/概览色可定制。
- Beyond Compare 式“次要差异蓝色分层显示”模式。

## 验收

- R1：差异下拉展示五类行色 + 冲突 + 行内/竖线图例；中英文词典覆盖；tooltip 更新；文档说明完整列出各颜色与比较基准。
- R2：三路行状态栏显示正确分支 pill；两路不出现；冲突优先为红；Split/Join 不改变分支来源计算。
- R3：移动源/目标行一旦选中，另一侧可见配对行高亮；概览有连接线；过滤隐藏行时不画错误位置。
- R4：新增/更新单测与 UI 测试；1000×640 英文布局无遮挡；真实窗口暗/亮截图验证；`cargo fmt --check`、clippy `-D warnings`、`cargo test --workspace` 通过。

## 验收记录

- R1：差异下拉新增未解决冲突 chip、行内强背景+下划线样品、纯插入/删除竖线样品、冲突优先级与移动配对说明；中英文词典覆盖；tooltip 文案更新；`docs/features.md` 新增比较基准与颜色/标记说明。
- R2：`InputModel::row_branches` 按 `MergeClass` 映射 `B` / `C` / `BothEqual` / `BothConflict`；状态栏三路显示 `变更来源 B（Local）` 等 pill，两路不显示；单测覆盖 B、C、B=C、B≠C。
- R3：`InputModel::moved_partner` 记录源/目标行配对；`moved_partner_row_for_current` 仅在对侧行可见时生效；输入窗格绘制紫色高亮和上下 2px 边线；概览条按可见 display row 绘制紫色连线；真实窗口暗/亮截图确认移动配对与状态栏行号；`status-moved-pair`/`status-branch-pill` 通过 UI 渲染测试（真实窗口默认首行场景验证了 pill 展示）。
- R4：`cargo fmt --check` 通过；`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；`cargo test --workspace --offline` 上轮统计 rdiff 178 + CLI 8 + core 61 通过；1000×640 英文布局测试通过。真实窗口截图：暗/亮移动配对高亮与概览连线、三路分支来源 pill。图例弹层内容通过布局/词典测试与代码检查，真实桌面鼠标注入在本会话不可用，未能在窗口内实拍展开状态。
