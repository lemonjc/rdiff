# Findings — rdiff 规划证据

## KDiff3 0.9.98 代码地图（行为参考，不复制代码）

- 许可与版本：`D:\repos\kdiff3-code\kdiff3\COPYING` 为 GPL v2；`src-QT4/version.h` = `0.9.98`。
- 数据结构（`src-QT4/diff.h`）：
  - `Diff { nofEquals, diff1, diff2 }`（34-42）
  - `LineData`（44-58）：行指针、首个非空白字符、长度、纯注释标记
  - `Diff3Line`（75-140）：`lineA/lineB/lineC`、`bAEqB/bAEqC/bBEqC`、`bWhiteLineA/B/C`、`pFineAB/pFineBC/pFineCA`
  - `TotalDiffStatus`（157-177）、`ManualDiffHelpEntry`（180-208）、`Diff3WrapLine`（150-155）
- 文本加载与预处理（`src-QT4/diff.cpp`）：`SourceData::readAndPreprocess`（611）、`detectEncoding`（433/491）、`preprocess`（833）、`removeComments`（1045）；`equal()`（68-118）：默认忽略空白比较（`g_bIgnoreWhiteSpace`），严格模式拒绝纯空白平凡匹配（`g_bIgnoreTrivialMatches`）。
- 成对 diff：`runDiff`（`diff.cpp:1538` 内部版 / `1673` 公开版）包装 GNU diff（`gnudiff_analyze.cpp`）；默认 `IGNORE_ALL_SPACE`；选项 ignore numbers、minimal（try hard）。
- 三路对齐（`src-QT4/diff.cpp`）：`calcDiff3LineListUsingAB`（1098）、`calcDiff3LineListUsingAC`（1165）、`calcDiff3LineListUsingBC`（1233）、`correctManualDiffAlignment`（1717）、`calcDiff3LineListTrim`（1880）、`calcWhiteDiff3Lines`（2179）、`calcDiff3LineVector`（2446）。
- 行内 fine diff：`fineDiff`（`diff.cpp:2368`，`maxSearchLength=500`；`nofEquals >= 4` 才算“有用”并保留细粒度差异）、`calcDiff`（`2206`，字符级）。
- 合并分类：`mergeresultwindow.h:69-87` 的 `e_MergeDetails` 共 15 个枚举值（含初始占位 `eDefault`，14 种结果类别）；`mergeOneLine`（`mergeresultwindow.cpp:190`，两文件分支 198-224；三文件分支 227-290）。三文件规则：A 为 base；仅 B 或仅 C 改动→选改动侧；B、C 相同修改→选 C；B、C 不同修改→冲突；删除/新增/修改组合产生其余状态；空白冲突单独标记。
- 合并模型与流程：`mergeresultwindow.h:200-340` 的 `MergeEditLine`/`MergeLine`/`MergeLineList`；`MergeResultWindow::merge`（`mergeresultwindow.cpp:319`）：自动合并、空白冲突检测（`bWhiteSpaceConflict`）、同类型分组（`sameKindCheck`）、auto-solve、`nofUnsolvedConflicts`/`nofSolvedConflicts`/`nofWhitespaceConflicts` 计数、合并开始时的 history/regexp 钩子；`choose`（950）、`chooseGlobal`（1036）、`slotAutoSolve`（1046）。
- 正则自动合并：`slotRegExpAutoMerge`（`mergeresultwindow.cpp:1456-1480`）：遍历冲突 `MergeLine`，取组首 `Diff3Line`，A/B/C 存在侧文本均 `exactMatch` 正则时改选 C（两输入选 B），并在下一行拆分组。
- 手动对齐：`pdiff.cpp:2250 insertManualDiffHelp`、`2312 slotAddManualDiffHelp`、`2342 slotClearManualDiffHelpList`；`diff.cpp:1509 isValidMove`（手动对齐区间屏障，不可交叉）。
- 界面布局：`pdiff.cpp:553-627`：垂直 `pVSplitter` → 上 `DiffWindowFrame`（`m_pDiffWindowSplitter` 三个 `DiffTextWindowFrame` 并排 + `Overview` 概览条 + 垂直滚动条），下 `MergeWindowFrame`（标题条 + `MergeResultWindow` + 滚动条）；底部全局水平滚动条。`difftextwindow.cpp` 负责行绘制、选择、折行（`Diff3WrapLine`）、链接、书签；`Overview` 在 `mergeresultwindow.h:31-68`。
- 保存门禁与自动模式：`pdiff.cpp:2432` `bSavable = bMergeEditorVisible && nofUnsolvedConflicts == 0`（未解决冲突时禁用保存/另存）；`kdiff3.cpp:228-248` `--auto` 必带 `-o`（否则 stderr 提示并忽略），`--qall` 对应 `g_bAutoSolve = !qall`；`kdiff3.cpp:392-429` 无冲突时自动保存并 `exit(0)`，有冲突则显示 GUI；`kdiff3.cpp:1026` 退出码：已保存或目录比较 0，否则 1。
- CLI 选项清单：`src-QT4/main.cpp`；文档 `doc/en/index.docbook:235-335`；两文件 merge “每个差异都是必须手动解决的冲突”（`index.docbook:471-477`）；未解决冲突禁用保存（`index.docbook:466-467`）；合并组摘要列/当前组高亮/全局选择说明（`index.docbook:461-545`）。
- 测试方法：`test/alignmenttest.cpp`、`test/generate_testdata_from_permutations.py`、`test/generate_testdata_from_git_merges.py`（方法可借鉴，不复制 GPL 测试数据）。

## 本机 git 与 KDiff3 契约

- git 版本 2.54.0.windows.1；全局配置已使用 kdiff3：
  - `difftool.kdiff3.cmd "C:/Program Files/KDiff3/kdiff3.exe" "$LOCAL" "$REMOTE"`
  - `mergetool.kdiff3.cmd "C:/Program Files/KDiff3/kdiff3.exe" "$BASE" "$LOCAL" "$REMOTE" -o "$MERGED"`
- Git 内置 `mergetools/kdiff3`（`C:/Program Files/Git/mingw64/libexec/git-core/mergetools/kdiff3`）调用形态：
  - difftool：`kdiff3 --L1 "$MERGED (A)" --L2 "$MERGED (B)" "$LOCAL" "$REMOTE"`
  - mergetool（有 base）：`kdiff3 --auto --L1 "$MERGED (Base)" --L2 "$MERGED (Local)" --L3 "$MERGED (Remote)" -o "$MERGED" "$BASE" "$LOCAL" "$REMOTE"`
  - mergetool（无 base，2 文件）：`kdiff3 --auto --L1 "$MERGED (Local)" --L2 "$MERGED (Remote)" -o "$MERGED" "$LOCAL" "$REMOTE"`
  - `exit_code_trustable() { true; }`：git 信任工具退出码。
- 结论：rdiff 要直接替代 kdiff3，必须支持选项与位置参数混排、`--auto` 无头成功退出 0/失败非零、2 文件 merge 形态、`--L1/--L2/--L3` 标签；当前全局配置可直接改写为 `difftool.rdiff.cmd` / `mergetool.rdiff.cmd` 验证。
- KDiff3 已安装于 `C:/Program Files/KDiff3/kdiff3.exe`，可在无冲突样例上作为 `--auto -o` 行为对照（不复制其代码/测试数据）。

## 本机 GPUI / Rust 栈

- `D:\repos\rgit`（同作者 Rust + GPUI Git 客户端）：
  - `Cargo.toml`：`gpui-kit = "=0.13.0"`，`default-features = false`，features 含 `gpui-pre`、`component`、`assets`、tree-sitter 语言；`edition = "2024"`；dev profile 给 `gpui-pre`/`gpui-base`/`gpui-component`/`taffy` `opt-level = 2`。
  - `docs/decisions/0002-gpui-stack.md`：锁定 gpui-kit 0.13.0（gpui-pre 0.3.16），导入统一走 `gpui_kit`，提交 `Cargo.lock`。
  - 约定线索：中文文档 + ADR、`rust-i18n` 中英双语、`rfd` 原生对话框、`tracing`、`dirs` 配置、`src/main.rs` 提供 `--version/--help/--check` 无头入口、`src/app.rs` 使用 `gpui_component::diff::{Diff, DiffFile, DiffState, DiffMode}` 展示 unified patch。
- `gpui-component 0.13.0`（cargo registry 源码已核实）：
  - `src/diff/mod.rs`：只读、虚拟化 patch 展示（`DiffFile::parse(patch)`）；`DiffMode::{Split, Unified}`；`conflict.rs` 解析工作区冲突标记（current/base/incoming）。不能表达三路对齐缺失行、多窗格同步滚动或可编辑输出 → rdiff 的对齐视图需自研。
  - `src/input/mod.rs`：导出 `InputState`、`EditorState`、`TextareaState`、`Rope`、`GutterDecoration`、`LineDecorationCollection`、`RangeDecorationCollection`、`InputEvent` 等多行编辑引擎 API；`src/input/editor.rs` 存在。候选用于合并输出编辑器，需 spike 验证行级源色/占位行/结构化组的贴合度。
  - `gpui-base 0.13.0`：`virtual_list`（`v_virtual_list`、`VirtualList`、`VirtualListScrollHandle`）。
  - `gpui-kit 0.13.0`：`TitleBar`、`resizable`、`TabBar`、`Input`、`Button`、`Menu`、`Dialog`、`Notification`、`Table`/`VirtualList`、`diff`、`StatusBar`、`dock` 等（`src/lib.rs`）。
- 可用 crates（本机缓存）：`similar 2.7.0`（Apache-2.0；Myers/Patience/LCS，行/字符 diff）、`encoding_rs 0.8.44`、`chardetng 0.1.17`、`ropey 2.0.0-beta.1`、`gpui-pre 0.3.16`。
- 工具链：rustc/cargo 1.100.1（stable-x86_64-pc-windows-msvc），Windows 11 x64。

## 影响设计的结论

1. 引擎与 UI 分离：`rdiff-core` 纯逻辑（文本/对齐/fine diff/合并模型/序列化），`--auto` 无头路径不启动 GPUI；GPUI 只做视图与交互。
2. 对齐输入窗格自研 `DiffPane`（按 `AlignRow` 虚拟化绘制），复用 gpui-component 的 frame/menu/button/input/resizable 通用组件；其 `diff` 组件不适用于三路对齐视图。
3. 合并输出编辑器是最大 UI 未知数：先 spike 复用 `InputState`/`EditorState` 行/范围装饰；不满足则自研结构化行编辑器（每行文本 + 源元数据 + 占位行）。
4. 默认比较语义仿 KDiff3：行匹配忽略空白；严格搜索忽略平凡空白匹配；空白差异单独标记；空白冲突可被默认选择器自动解决。
5. `--auto`、退出码、`--L1/--L2/--L3` 与 2 文件 merge 是 git difftool/mergetool 的硬契约。
6. 洁净室边界：只阅读 KDiff3 源码理解行为并自行编写夹具；不复制代码、注释或测试数据文件；`similar` 许可为 Apache-2.0（已核实）。

## 待验证的技术假设

- H1：GPUI 自绘对齐窗格在 10k+ 对齐行下滚动可用（M2 记录行数与帧时间）。
- H2：输出编辑器可复用 gpui-component 多行编辑引擎，或自研成本可控（M2/M3 spike）。
- H3：`similar` 生成的成对 diff 足以支撑三路对齐与 `--auto` 对照；不足时在 `rdiff-core::diff` 内换 Myers 实现。
- H4：三遍对齐算法在边界（空文件、无末尾换行、重复行、纯空白行）下保持不变量（M0 性质测试）。

## 实施后的补充（2026-12-29）

- 对齐实现：最终采用“A 轴配对 + A 行间隙内 B/C 插入行用 B–C diff 对齐”（`crates/rdiff-core/src/align.rs::core_three`），而非逐行照搬 KDiff3 的 AB→AC→trim(+BC) 过程。理由：结构更简单、天然保持“每行恰好出现一次且递增”的不变量（随机 200 例测试通过）、对 KDiff3 简单夹具形状（B/C 共享插入、空白差异、空行）与无冲突自动合并输出一致；与 KDiff3 在重复行/复杂移动场景的启发式可能不同（已验证 1 个无冲突三路样例 `--auto -o` 逐字节一致）。
- 合并分类与选择语义按 KDiff3 `mergeOneLine` / `choose` 复刻：`choose` 为切换式（再次点击取消、清空选择回到冲突、多个来源按点击顺序拼接），`choose_global` 会重置用户编辑（`AllGroups` / `UnsolvedConflicts` / `UnsolvedWhitespaceConflicts`），`set_deltas_to_conflicts` 与 `reset_auto` 对应 KDiff3 的 Unsolve / AutoSolve。
- 正则自动合并：用 `^(?:pattern)$` 包装复刻 `QRegExp::exactMatch`；缺失侧按空串参与匹配（与 KDiff3 `getString` 返回空串一致）；多行冲突组按首行拆分。
- GPUI 落地要点（实测 API，供后续维护）：
  - 对齐窗格/概览/输出窗格全部用 `canvas` + `window.text_system().shape_line(...)` + `ShapedLine::paint(origin, line_height, TextAlign::Left, None, window, cx)` 自绘；字符级高亮通过 `TextRun { background_color: Some(...) }` 实现；`window.with_content_mask(Some(ContentMask { bounds }), ...)` 裁剪滚动/水平偏移内容；`quad(...)` 画背景、占位、来源色条与概览刻度。
  - 点击/滚轮坐标：canvas 绘制闭包把 `bounds` 与可视行数写入 `Rc<RefCell<...>>` / `Rc<Cell<usize>>`，事件处理器用 `event.position.y` 减 `bounds.origin.y` 除以 `px(ROW_HEIGHT)` 得行号（`Pixels / Pixels -> f32`；`Pixels` 的 f32 字段不可直接访问，使用 `.as_f32()` 或除法）。
  - 布局：`h_flex()` 默认交叉轴居中，横向并排输入窗格需 `.items_stretch()` 才能撑满高度；`h_flex` 内边距/分隔线配合 `border_r_1`/`border_t_1`。
  - 合并输出行编辑复用 gpui-component `TextareaState` 弹层：`InputEvent::PressEnter { secondary, .. }` 用于 Ctrl+Enter 提交；Esc 会被 Textarea 自己消费，需在外层遮罩 `.capture_key_down(...)` + `cx.stop_propagation()` 取消；`TextareaState::focus(window, cx)` 聚焦，`value()` 读取内容。
  - gpui-component 的 `InputState` 自带补全/IME 行为；Windows 中文 IME 会使自动化 SendKeys 的空格被候选窗消费——这是输入法行为，不是应用输入缺陷（文本编辑通过 `doc.edit_line` 验证）。
  - 主题：`Theme::change(mode, Some(window), cx)`；`cx.theme()` 通过 `ActiveTheme` 获得 `&Theme`（`Deref<Target = ThemeColor>`）；颜色 `Hsla` 可直接传给 `quad`/`bg`/`text_color`，透明底色用 `Hsla { a: ... }` 调整。
  - 关闭确认：`window.on_window_should_close(cx, |window, cx| bool)` 可拦截关闭；按钮里 `window.remove_window()` 关闭窗口；进程退出码由 `ui::run` 读取共享 `Rc<Cell<bool>>`（保存成功为 true）返回。
- 环境/测试细节：本机物理屏幕 2880×1800、200% 缩放（逻辑 1440×900），PowerShell 截图与窗口坐标需 `SetProcessDPIAware()`，否则只截到窗口左上角 1/2.25 区域。
- Git 集成实测：`mergetool` 采用 git 内置 kdiff3 模板（`--auto --L1/--L2/--L3 -o "$MERGED" "$BASE" "$LOCAL" "$REMOTE"`）时 rdiff 窗口正常打开，选择来源并 Ctrl+S、关闭窗口后 git 显示 “All conflicts fixed but you are still merging”（退出码 0 且 `git ls-files -u` 清空）；`difftool` 形态（`--L1/--L2 "$LOCAL" "$REMOTE"`）窗口正常打开/关闭。
- 未做量化：10k+ 行滚动性能未基准测试（绘制本身按可视行数虚拟化；`InputModel::build` 在每次选择/编辑后克隆 rows，超大文件可再优化为 `Rc` 共享）；`另存为` 对话框未自动点击验证。
