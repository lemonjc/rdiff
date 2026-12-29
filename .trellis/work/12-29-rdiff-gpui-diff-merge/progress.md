# Progress — rdiff

## 2026-12-29

### 授权与范围

- 用户确认「按计划执行，记得及时commit」：R1–R6、D1–D6 授权实施；按阶段验证并提交。
- 调整（已记录在计划 D6）：v1 界面为中文；英文 i18n 与 tracing 日志推迟；未添加 CI 文件；gpui headless 测试未采用（以 view-model 单测 + 真实窗口验证替代）。

### 提交记录

1. `c3d386d` chore: initialize rdiff workspace and task plan — 工作区、MIT、gitignore、mini-trellis 计划与脚手架。
2. `20ac7d9` feat(core): add diff, alignment, fine-diff and merge engine — `rdiff-core`（文本/编码/行尾、成对 Myers diff、三路对齐、fine diff、14 类合并分类、MergeDoc 选择/全局/正则/编辑/输出、手动对齐锚点）+ 45 项测试。
3. `54ad42f` feat(cli): add git-compatible CLI and headless --auto merge — CLI 解析（git difftool/mergetool 模板形态）、engine 准备、`--auto` 无头写输出/二进制复制、子进程测试。
4. `4e5b482` feat(ui): add GPUI diff/merge window, view models and settings — GPUI 单窗口界面（对齐窗格/概览/输出编辑器）、冲突操作与导航、手动对齐/正则/编辑、设置与保存/关闭确认、view-model 单测；core/clippy 整理。
5. `25de0dc` docs: add README, architecture guide and screenshots — README、docs/architecture.md。
6. `51f8985` docs: add real-window screenshots — docs/screenshots（2/3 文件 diff、merge 冲突、已解决）。
7. 本次提交 chore(trellis): record implementation progress and acceptance evidence — 更新计划状态、进度与 findings。

### M0 / M1 验证证据

- `rdiff-core`：45 tests passed（含随机三份输入对齐不变量 200 例、14 种合并分类、删除/修改冲突、空白冲突、正则自动合并、手动锚点、UTF-8 BOM/UTF-16/CRLF/无末尾换行/二进制、编码回退）。
- `rdiff` 单测 19 项 + CLI 子进程集成测试 6 项：`--auto --L1 ... --L2 ... --L3 ... -o out base local remote` 无冲突写出并退出 0；`--base` 形态；两文件合并形态；二进制相同复制 / 不同报错不写输出；CRLF 输出保持；未知选项/参数错误退出 2。
- KDiff3 对照：用已装 `C:/Program Files/KDiff3/kdiff3.exe --auto -o k.out base local remote` 与 `rdiff --auto -o r.out ...` 对 1 个无冲突三路样例对比，输出逐字节一致（`MATCH`）。另一冲突样例验证 KDiff3 行为：`--auto` 遇冲突打开 GUI，被终止时退出 1、不写输出（与我们的退出码/保存门禁一致）。

### M2–M5 实现与真实窗口验证

实现：`crates/rdiff/src/ui/{mod.rs,paint.rs,app.rs}`、`view_model.rs`、`settings.rs`、`engine.rs`/`main.rs` 调整；`rdiff-core` 导出 `validate_anchors` 并按 clippy 整理。

真实窗口（Windows 11，物理 2880×1800 / 200% 缩放，PowerShell DPI-aware 截图与 SendKeys/鼠标脚本驱动）验证项：

- 2 文件 diff（`base.txt local.txt`）：双栏对齐、行号、改动行着色、缺失行占位、概览条、状态栏；标题栏仅显示模式（修复了 diff 模式误显示“输出未保存”）。
- 3 文件 diff（`base local remote`）：三栏对齐 + B/C 插入行对齐、删除/新增占位。
- 三路 merge（`base local remote -o merged.txt`）：启动定位到首个未解决冲突组；三栏输入 + 通栏输出；冲突行红色高亮；自动 delta（C `beta REMOTE`、B `local added line`）与冲突占位 `? «合并冲突»`；未解决冲突 2。
- 逐组选择：Alt+1（采用 A）、Alt+3（采用 C）、Alt+2（采用 B）均生效；同一组再点其他来源按点击顺序拼接（A+C 输出两行）；多组选择后 Ctrl+S 保存，`merged*.txt` 内容与页面一致。
- 保存门禁与退出码：未解决冲突时保存按钮禁用、Ctrl+S 只提示“仍有 N 个未解决冲突，无法保存”不写文件；全部解决后 Ctrl+S 保存成功（标题未保存标记消失、toast “已保存到 …”）；保存后关闭退出码 0；未保存关闭弹出确认（取消 / 不保存退出 / 保存并退出），点击“不保存退出”后进程退出码 1 且不写输出文件。
- 自动前进：开启后解决 alpha 冲突自动跳到下一个未解决冲突（common tail）。
- 全局选择：弹层三作用域（全部差异与冲突 / 仅未解决冲突 / 仅空白冲突）× A/B/C；点击“仅未解决冲突 → C”后 2 个冲突全部解决，保存内容正确（`alpha REMOTE` / `common REMOTE tail`）。
- 手动对齐：Base 窗格单击+Shift 单击选行 → 添加手动对齐 → 重新计算、出现“清除手动对齐 (1)”、toast 与状态更新（核心锚点对齐另有单测）。
- 正则自动合并：正则输入框 + “应用正则”按钮触发并更新 toast/计数（Windows 中文 IME 干扰 SendKeys 的空格/符号输入，测试时用无空格模式验证触发链路）；设置 `regex_on_merge_start=true` + `regex_auto_merge="alpha \\w+"` 启动时自动把 alpha 冲突解决为 C（截图确认 未解决 1/已解决 1，正则框预填）。
- 编辑行：点击输出行 → F2 → 多行 Textarea 弹层 → 输入并“确定” → 输出行标记 `m`（警告色条）并标脏；Ctrl+S 后文件包含编辑文本；修复了 Esc 取消（capture_key_down）与 Ctrl+Enter 提交（订阅 InputEvent::PressEnter { secondary: true }）。
- 复制行：Ctrl+Shift+C 后系统剪贴板为所选输出行文本（`Get-Clipboard` 验证）。
- 显示空白：空格显示为 `·`（输入与输出窗口）；主题按钮 System→Dark→Light 循环且亮/暗配色正常；设置写入 `%APPDATA%\rdiff\settings.json`（测试后已清理）。
- 键盘导航：F8（下一个差异）、F6（下一个冲突）、F7/Shift+F7（下一个/上一个未解决冲突）生效（不循环，到头提示“没有更多冲突”）。
- 修复的 UI 缺陷：初始当前组改为首个未解决冲突（否则“当前组”按钮初始禁用）；过期 toast 在选择/导航/选择来源时清除；diff 标题文本修正；概览条左边框分隔。

### Git 集成端到端

- 临时仓库冲突场景（`color=red` vs `blue`/`green`），配置 `mergetool.rdiff.cmd` 为 git 内置 kdiff3 模板（`--auto --L1/--L2/--L3 -o "$MERGED" "$BASE" "$LOCAL" "$REMOTE"`）与 `trustExitCode=true`：
  - `git mergetool --tool=rdiff --no-prompt` 启动我们的窗口；Alt+2 采用 Local → Ctrl+S → Alt+F4；`git status` 显示 “All conflicts fixed but you are still merging”，`git ls-files -u` 为空，`f.txt` 内容为 Local 版本（`color=green`）。
- `git difftool --tool=rdiff -y HEAD~1 HEAD`：窗口弹出，关闭后命令正常结束（退出 0）。

### 最终检查（最后一次代码/文档编辑后）

- `cargo fmt --check`：通过。
- `cargo clippy --workspace --all-targets -- -D warnings`：通过（修复了 collapsible_if、needless_range_loop、large_enum_variant allow、type_complexity、field_reassign_with_default 等）。
- `cargo test --workspace`：45 + 19 + 6 全通过。
- 截图归档：`docs/screenshots/{diff-2,diff-3,merge-conflict,merge-resolved}.png`（真实窗口）。

### 未验证 / 遗留（非 v1 阻塞）

- Linux/macOS 运行未实测；未添加 GitHub Actions CI 文件。
- `另存为` 原生对话框未自动化点击（与保存共用 `write_output`）。
- 10k+ 行滚动性能未做量化基准（绘制按可视行虚拟化）。
- 英文界面 i18n、tracing 日志、目录合并、历史自动合并、预处理命令等不在 v1。
