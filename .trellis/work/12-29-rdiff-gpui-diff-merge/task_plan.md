# rdiff：Rust + GPUI 的 KDiff3 式文件 diff/merge 工具

## 当前状态与下一步

- 阶段：**M0 进行中**。用户于 2026-12-29 确认「按计划执行，记得及时commit」：本计划 R1–R6、D1–D6 全部授权实施，范围与验收不变；按阶段验证并提交，进度记录在 [progress.md](progress.md)。
- 目标：独立、原生、单窗口（无标签页）的 2/3 文件 diff 与三路 merge 工具，CLI 兼容 git difftool/mergetool；核心行为参考 KDiff3 0.9.98；v1 为洁净室 MIT 实现。
- 下一个允许动作（M0）：初始化 Cargo workspace（`crates/rdiff-core` + `crates/rdiff`），实现 `rdiff-core` 的文本加载、成对行 diff、三路对齐、字符级 fine diff、合并分类与输出模型，并让 R1 验收测试通过。
- 首个可运行入口：`cargo test -p rdiff-core`（引擎）；M2 起为 `rdiff <fileA> <fileB>`（GUI 双栏 diff）、`rdiff --merge <base> <local> <remote> -o <out>`（三路合并）。当前尚无入口。
- 失败处理：核心测试未绿不得进入 GUI 阶段；GPUI 能力假设（虚拟化对齐视图、输出编辑器）在 M2/M3 先做小验证，不成立时走备选方案并在 `findings.md` 记录。全部 v1 验收通过，或出现必须由用户决定的范围问题才停止。

## 已确认目标与边界（用户决策）

| 决策 | 结论 | 来源 |
|---|---|---|
| D1 定位 | 独立文件 diff/merge 工具；CLI 兼容 git difftool/mergetool；v1 不做仓库感知/仓库管理面板（rgit 以后可调用） | 用户在规划问答确认；本机 git 已配置 kdiff3：`difftool.kdiff3.cmd "... $LOCAL $REMOTE"`、`mergetool.kdiff3.cmd "... $BASE $LOCAL $REMOTE -o $MERGED"` |
| D2 v1 范围 | 文件级闭环：2 文件 diff、3 文件 diff、三路 merge（自动合并、冲突解决、输出编辑与保存）、CLI 与 `--auto` 无头。目录比较/合并放后续 | 用户确认；KDiff3 目录合并是独立大模块（`directorymergewindow.cpp` 3501 行） |
| D3 界面 | 单窗口无标签页的现代化上下分区（选项 A）：顶部紧凑命令栏；上方对齐输入窗格（diff 2 栏；merge 3 栏 Base/Local/Remote）+ 右侧 overview 概览条；下方通栏合并输出编辑器；2 文件 diff 自动隐藏输出区 | 用户确认选项 A；KDiff3 原布局见 `pdiff.cpp:553-627` |
| D4 许可与来源 | 洁净室 Rust 重写，MIT；不复制 KDiff3（GPL-2.0）代码，仅参考算法与交互；成对 diff 复用 Apache-2.0 的 `similar 2.7`；本机已装 KDiff3 仅作行为对照 | 用户确认；KDiff3 `COPYING` 为 GPL v2；本机 cargo 缓存已有 `similar 2.7.0`（Apache-2.0） |
| D5 v1 附加特性 | 手动对齐行、正则自动合并进 v1；历史/日志自动合并、预处理命令不进 v1 | 用户确认 |
| D6 工程栈（拟议路线，可调整） | 沿用 rgit 约定：`gpui-kit = "=0.13.0"`（`gpui-pre` 0.3.16、gpui-component）、Rust edition 2024（本机 1.100.1）、Windows 11 主目标且代码跨平台、中英双语默认中文、`rfd`、`tracing`、JSON 配置 | rgit `docs/decisions/0002-gpui-stack.md` 与 `Cargo.toml`；本机工具链 |

不在 v1 内（后续里程碑）：目录比较/合并、历史/日志表自动合并、预处理命令（sed 等）、打印、KIO/远程访问、资源管理器集成、rgit 内嵌调用、跨栏同步 word wrap（v1 用水平滚动）。

## 需求与验收

| 需求 | 工作与验收 | 当前状态 |
|---|---|---|
| **R1 核心 diff/合并引擎**（“核心功能参考 KDiff3”） | 工作：`rdiff-core` 文本加载与编码/行尾、成对行 diff、三路对齐（AB→AC→BC+trim）、字符级 fine diff、空白差异识别、14 种合并结果分类、合并输出模型与序列化。验收见下方 R1 明细。 | 未开始 |
| **R2 单窗口 GPUI 界面**（diff + merge） | 工作：应用壳/命令栏、自研对齐输入窗格、Overview、状态栏、合并输出编辑器、冲突操作与导航、auto-advance、保存/关闭确认。验收见下方 R2 明细。 | 未开始 |
| **R3 手动对齐行** | 工作：core `ManualAlign` + 重对齐/重合并；UI 选择行范围→添加/清除手动对齐，区域高亮，输出有修改时先确认。验收：固定错配样例手动对齐后对齐行变化符合预期；核心测试覆盖手动区间不交叉约束；GUI 操作后对齐与冲突计数更新。 | 未开始 |
| **R4 正则自动合并** | 工作：core 正则自动合并（对齐 KDiff3 `slotRegExpAutoMerge`：冲突组首行在存在侧均精确匹配正则时选 C，2 文件选 B）；设置正则、合并开始自动运行开关与手动触发；非法正则报错且不改结果。验收：匹配组自动解决、不匹配组保持冲突、2 文件选 B、非法正则提示；core 测试 + GUI 触发。 | 未开始 |
| **R5 git difftool/mergetool CLI 与无头模式** | 工作：CLI 解析与模式选择、`--auto` 无头、退出码、git 配置文档。验收见下方 R5 明细。 | 未开始 |
| **R6 文档与工程交付** | 工作：README（中文：构建、用法、git 配置、快捷键、限制）、`LICENSE`（MIT）、`docs/architecture.md`、提交 `Cargo.lock`、CI（fmt/clippy/test）。验收：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 通过；README 的 git 配置按步骤可用；Linux/macOS 未实测记为未验证。 | 未开始 |

### R1 验收明细

- `cargo test -p rdiff-core` 通过，覆盖：空文件、无末尾换行、LF/CRLF/CR/混合行尾、UTF-8 BOM/UTF-16/非 UTF-8 回退、二进制检测、空白与空行、双方相同修改、修改 vs 删除冲突、双方新增冲突、14 种合并结果分类、2 文件合并（所有差异均为冲突）、输出编码与行尾序列化、手动对齐、正则自动合并。
- 对齐不变量性质测试：随机三份输入对齐后，每个文件的行号在行序列中严格递增且覆盖 `0..行数`；同一 `AlignRow` 中不存在同一侧重复行。
- 行为对照：对无冲突样例运行 `kdiff3 --auto -o expected base local remote` 与 `rdiff --auto -o actual ...`，`actual` 与 `expected` 字节一致（若本机无 `kdiff3`，以仓库内固定期望文件为准并注明未对照）。
- 二进制：`--auto` 下二进制相同则直接复制输出并退出 0；不同则报告无法文本合并（非零退出，不写坏输出）。

### R2 验收明细

- `cargo run -p rdiff -- <fileA> <fileB>`：双栏对齐 diff；缺失行占位、字符级高亮、行号、右侧概览条、垂直同步滚动、上/下一个差异、水平滚动、显示空白开关；不显示输出区。
- `cargo run -p rdiff -- <fileA> <fileB> <fileC>`：三栏对齐 diff（A/B/C），同样支持上述导航与概览；不显示输出区。
- `cargo run -p rdiff -- --merge <base> <local> <remote> -o <out>`：Base/Local/Remote 三栏 + 下方输出编辑器；冲突计数；逐组 A/B/C 选择（按钮与 Alt+1/2/3，多次点击按顺序拼接）、全局选择（全部/仅未解决/仅空白冲突）、自动解决/取消解决、上/下一个未解决冲突/冲突/差异、auto-advance（开关与延迟）、未解决冲突时禁用保存与另存、保存/另存、未保存关闭确认、输出修改标记。
- 视觉与交互证据：真实窗口运行并截图保存到 `docs/screenshots/`（2 文件 diff、3 文件 diff、有冲突 merge、解决后 merge）；对齐行↔文件行映射、滚动同步、导航状态机、合并选择状态用自动化测试覆盖（优先 `gpui_kit::test` headless；不可行时用纯状态单元测试 + 手动窗口验证并记录）。
- 现代化界面要求：无标签页、无传统菜单栏堆叠；等待/错误用通知；角色配色固定（A/Base 中性、B/Local 蓝、C/Remote 绿、冲突琥珀/红）；等宽字体；亮/暗主题。

### R5 验收明细

- 可解析 git 内置 kdiff3 模板的全部调用形态（选项可在位置参数前后混排）：
  - difftool：`rdiff --L1 "$MERGED (A)" --L2 "$MERGED (B)" "$LOCAL" "$REMOTE"`
  - mergetool（有 base）：`rdiff --auto --L1 "$MERGED (Base)" --L2 "$MERGED (Local)" --L3 "$MERGED (Remote)" -o "$MERGED" "$BASE" "$LOCAL" "$REMOTE"`
  - mergetool（无 base，2 文件）：`rdiff --auto --L1 "$MERGED (Local)" --L2 "$MERGED (Remote)" -o "$MERGED" "$LOCAL" "$REMOTE"`
- `--auto` + `-o` 且无未解决冲突：不打开窗口、写出输出、退出码 0；有未解决冲突：打开 GUI；用户取消/未保存退出：退出码 1；`--auto` 无 `-o`：stderr 提示并忽略 auto（打开 GUI）。
- `-o/--output/--out` 隐含 merge；`-m/--merge` 无 `-o` 时打开合并视图；`-b/--base` 兼容；`--qall` 关闭自动解决（空白冲突不自动解决）；`--version`/`--help`。
- CLI 单元测试覆盖各参数形态、模式判定与退出码；临时 git 仓库实测 `git mergetool --tool=rdiff`（无冲突用例自动完成、退出码 0、`git status` 显示已解决）与 `git difftool --tool=rdiff`（窗口打开）。手工窗口路径无法自动化时记录为手动验证项。

## 推荐路线与阶段

技术结构（拟议，实施中可调整）：Cargo workspace；`crates/rdiff-core` 为纯逻辑库（无 GPUI、无窗口）；`crates/rdiff` 为二进制（CLI + GPUI 界面），`--auto` 无头路径不启动 GPUI。`rdiff-core` 内按 `text` / `diff` / `align` / `fine` / `merge` / `manual` / `regex_merge` 分模块；`crates/rdiff/src/ui/` 放 `diff_pane`、`overview`、`merge_editor`、`command_bar` 等视图。

### M0 工程骨架 + 核心引擎（R1，含 R3/R4 核心）

1. 初始化 workspace：根 `Cargo.toml`（members：`crates/rdiff-core`、`crates/rdiff`）、`.gitignore`（`/target/`）、`LICENSE`（MIT）、rustfmt/clippy 约定；`crates/rdiff` 先提供最小 `main.rs`（`--version`/`--help`）和 `gpui-kit = "=0.13.0"`（`default-features = false, features = ["gpui-pre", "component", "assets"]`，dev profile 给 gpui 相关 crate 设 `opt-level = 2`，同 rgit）。
2. `text`：原始字节→编码检测（BOM/UTF-8/chardetng+encoding_rs 回退）、行尾风格（LF/CRLF/CR/混合/无末尾换行）、行切分（保留每行起始/长度/首个非空白位置/是否纯空白）、二进制检测、按输出编码与行尾重编码保存。
3. `diff`：成对行 diff → `DiffStep { equal, remove, add }`（对应 KDiff3 `Diff`）；选项：忽略空白（默认开）、忽略数字、忽略大小写、try hard/minimal；用 `similar` 实现并保持模块边界，必要时在模块内回退自研 Myers。
4. `align`：`AlignRow { a, b, c, eq_ab, eq_ac, eq_bc, whitespace_only, fine_diffs }` 与三遍对齐（AB → 用 AC 插入 C → 用 BC 校正），再执行空位回填/trim 与空白行/纯注释行标记；支持 `ManualAlign` 屏障与区间不交叉校验。
5. `fine`：行内字符级 diff（仅对不同行），保留“连续相等 ≥ 4 个字符才值得 fine diff”的启发式避免噪声；长行设置搜索上限（用测试确定，不照抄常数）。
6. `merge`：`MergeClass`（对齐 KDiff3 `e_MergeDetails` 除初始占位外的 14 种结果类别）与 `merge_class(row)`；`MergeGroup`/`MergeLine`/`MergeDoc` 模型；`auto_solve`（无冲突自动取 B/C/删除；空白冲突可自动解决）、冲突与空白冲突标记、`choose(group, sides)`、`choose_global(side, scope)`、`auto_solve`/`unresolve`、`render_output()`；2 文件合并分支（所有差异为冲突）。
7. `manual` 与 `regex_merge`：手动对齐重算；正则自动合并。
8. 测试：`crates/rdiff-core/tests/` 自写固定夹具 + 性质测试 + 可选 KDiff3 对照脚本（检测到 `kdiff3` 才运行，非必须依赖）。

### M1 CLI 与无头模式（R5）

- CLI 解析：`rdiff [OPTIONS] <FILE1> <FILE2> [FILE3]`；支持 `-m/--merge`、`-b/--base`、`-o/--output`、`--out`、`--auto`、`--qall`、`--L1/--L2/--L3`、`-L/--fname`（可重复）、`--version`、`--help`；选项与位置参数任意顺序。
- 模式判定：2 文件→diff；3 文件→三路 diff；`-m`/`-o`/`-b`→merge；2 文件 merge。
- `--auto` 无头路径：无未解决冲突→写输出、退出 0、不初始化 GPUI；有冲突→继续到 GUI；无 `-o`→stderr 提示并忽略 auto。
- `crates/rdiff/tests/cli.rs` 以子进程调用编译产物验证退出码、输出文件内容、无窗口；临时 git 仓库验证 `git mergetool --tool=rdiff` 无冲突用例。

### M2 GPUI 窗口壳 + 对齐 diff 视图（R2 diff 部分）

- 窗口：`TitleBar` + 紧凑命令栏（打开/保存、角色头、显示空白、主题、上/下一个差异）+ 主区 + 状态栏；`rfd` 打开/保存；文件拖放；最近文件、窗口尺寸、分栏宽度持久化（`%APPDATA%\rdiff\settings.json`）。
- 自研 `DiffPane`：按 `AlignRow` 虚拟化绘制（只渲染可视行），等宽字体，行号槽，缺失行占位，字符级 fine diff 高亮，当前差异/当前组背景，空白字符显示；共享垂直滚动（按 align row）、同步水平滚动；2 栏（A/B）与 3 栏（A/B/C）diff；右侧 `Overview` 自绘色条（差异/冲突/视口，点击跳转）。
- 先做能力验证（spike）：虚拟化 + 自绘文本在 10k+ 对齐行下的滚动表现并记录结果；若卡顿则优化渲染/缓存。
- 复用 `gpui-component` 的 `TitleBar`、`Button`、`Menu`、`Dialog`、`Notification`、`resizable` 等通用组件；不复用其 `diff` 组件展示对齐视图（见 findings）。

### M3 三路合并视图 + 输出编辑器（R2 merge 部分）

- 布局按 D3：上 3 栏输入（Base/Local/Remote）+ 右侧概览；下通栏输出编辑器；diff 模式自动隐藏输出区。
- 输出编辑器（先 spike 评估复用 gpui-component 多行编辑引擎，或自研结构化编辑器）：行级源色条（A/B/C/m），冲突占位 `<Merge Conflict>` 与 `<No src line>` 仅 UI 显示、不写入文件；直接文本编辑并标记 modified；复制/粘贴。
- 冲突交互：当前组高亮联动（点击输入或输出任一行选中对应 merge group 并对齐滚动）；逐组 A/B/C 切换（按钮 + Alt+1/2/3，多次点击按顺序拼接）；全局菜单（选择 A/B/C 全部 / 仅未解决 / 仅空白冲突；Set deltas to conflicts；Automatically solve simple conflicts）；上/下一个未解决冲突、冲突、差异；auto-advance 开关与延迟；未解决冲突 > 0 时禁用保存/另存（状态栏显示剩余冲突数）；保存/另存/关闭确认。
- 选项/手动对齐/正则自动合并导致重算且输出已修改时先确认。
- `--auto` 有冲突分支接入本视图：解决并保存后退出 0；取消退出 1。

### M4 手动对齐行 + 正则自动合并 UI（R3/R4）

- 手动对齐：在 2/3 个输入窗格中选择行范围（拖选/Shift 点选），命令「添加手动对齐」/「清除手动对齐」，范围着色；重对齐并重算 merge（先确认丢失修改）。
- 正则自动合并：设置中配置正则与「合并开始时运行」开关；命令手动触发；非法正则提示。

### M5 打磨与交付（R6）

- 设置：主题（系统/亮/暗）、字体（等宽回退）、tab 宽度、显示空白、忽略空白/数字/大小写、auto-advance 延迟、空白冲突默认选择器、正则；快捷键帮助；中英双语 `rust-i18n`（`locales/en.yml`、`locales/zh-CN.yml`）。
- 日志（`tracing`）、README、`docs/architecture.md`、截图、CI（fmt/clippy/test）、提交 `Cargo.lock`。
- 最终检查：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`；手动矩阵：2 文件 diff、3 文件 diff、无冲突 merge（`--auto` 与 GUI）、有冲突 merge、手动对齐、正则自动合并、CRLF/UTF-16/无末尾换行/二进制、临时仓库 `git mergetool`/`git difftool`。

## 关键风险与假设（详见 [findings.md](findings.md)）

1. **输出编辑器**是最大 UI 风险：gpui-component 的 `diff` 只读解析 unified patch，不能承载三路对齐与结构化合并且可编辑；其多行输入引擎（`InputState`/`EditorState`/`TextareaState` 与行/范围装饰）能否贴合“按合并组着色 + 占位行 + 源行跟踪”需在 M2/M3 前 spike；不成立则自研结构化编辑器并在 findings 记录取舍。
2. **三路对齐与 KDiff3 行为一致性**：洁净室重写，允许启发式细节差异，但必须通过对齐不变量性质测试与无冲突样例的 KDiff3 `--auto` 对照；差异记录在 findings。
3. **性能**：大文件对齐与长行 fine diff 需要上限/降级（整行高亮）；M2 记录 10k+ 行滚动表现。
4. **许可洁净**：只参考 KDiff3 行为与文档，不复制其 GPL 代码或测试数据；`similar` 为 Apache-2.0（已核实）。

## 验证与停止条件

- 每阶段结束运行该阶段验收命令并保留证据（测试输出、输出文件 diff、截图）；证据写回对应需求状态。
- 验收失败：修到通过再进入下一阶段；不跳过。无法验证的项（如本机无 KDiff3 对照、headless 限制）记录为未验证并给出替代证据（固定期望夹具/手动窗口步骤）。
- 停止：R1–R6 全部通过（或明确记录的未验证项）且可运行/可提交；仅在出现必须用户决定的范围/取舍问题时停下提问。
