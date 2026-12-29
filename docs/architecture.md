# rdiff 架构

## Workspace

```
crates/
  rdiff-core/        纯逻辑引擎（无 GPUI / 无窗口）
    src/text.rs      编码/行尾/行切分/二进制检测/比较选项/输出序列化
    src/diff.rs      成对行 diff（similar Myers）+ 成对对齐元素
    src/align.rs     两路/三路对齐、手动对齐锚点与校验
    src/fine.rs      行内字符级 fine diff 与高亮区间
    src/merge.rs     合并结果分类、合并组模型与选择/全局/正则/编辑/渲染
  rdiff/             二进制：CLI + 无头 --auto + GPUI 界面
    src/cli.rs       KDiff3 / git 兼容参数解析
    src/engine.rs    文件加载、对齐/合并准备、--auto 无头写输出
    src/settings.rs  %APPDATA%/rdiff/settings.json
    src/editor.rs     OutputEditor：输出区扁平编辑、选区、撤销/重做快照（纯逻辑）
    src/view_model.rs 渲染用投影（InputModel / OutputModel，可单测）
    src/ui/mod.rs    应用启动、主题
    src/ui/paint.rs  canvas 自绘：输入对齐窗格、概览条、输出窗格
    src/ui/app.rs    RdiffApp：状态、交互、快捷键、弹层、保存/关闭
docs/architecture.md
```

## 核心数据流

1. `SourceText` 读取字节：BOM/UTF-8 试探/`chardetng`+`encoding_rs` 回退识别编码；记录行尾风格（LF/CRLF/CR/Mixed/None）并归一化为 `\n`；按行切分（空文件 0 行）；解码文本含 `\0` 视为二进制。`SourceText::reload_with_encoding` 保留原始字节并按显式编码重新解码（匹配 BOM 剥离并记录 `bom`/`encoding_had_errors`）；`encode_text` 按编码与 `bom` 标志序列化。
2. `diff_lines` 用归一化行键（默认忽略空白，可选忽略大小写/数字/C++ 注释）做 Myers diff，输出 `DiffStep { equal, remove, add }` 列表；`pairwise_align` 将其展开为 `PairOp`（改动块内按位置配对，多余行单独成行）。`ignore_comments` 在 `line_keys` 中跨行维护 `/* */` 状态并跳过字符串/字符字面量。
3. 三路对齐（`align_rows`）：
   - A–B 与 A–C 分别做成对对齐；
   - 沿 A 的行轴合并：每个 A 行同时带上它在 B、C 中的配对行（缺失为 None）；
   - A 行之间的“间隙”中，只存在于 B 与只存在于 C 的插入行用 B–C diff 互相对齐（相同行对齐到一起）；
   - `AlignRow` 记录 A/B/C 行号、空白不敏感相等标志、纯空白行标志与三对行内 `FineDiff`；
   - 手动对齐锚点把三个文件切成独立片段，锚点区间按行号 zip，片段递归对齐。
4. `fine_diff` 对文本不同的行做字符级 Myers diff：只有存在连续 ≥4 个相等字符时才保留细粒度差异，否则整行高亮；超长行降级为整行。
5. `classify_row` 复刻 KDiff3 `mergeOneLine` 的结果类别（A 为 base：仅 B/仅 C 改动、双方相同修改、双方不同修改冲突、删除/新增/修改组合等共 14 种），并标记空白冲突（行键相等仅因空白/忽略选项不同，或三侧均纯空白）。
6. `OutputSettings` 由 `default_output_settings` 计算（A 的编码/BOM 与主导行尾；A 无行尾回退到 B/C；`Mixed` 归一到 LF），并携带 `line_ending_conflict`（任一输入 `Mixed` 或存在多种非 `None` 行尾）。GUI 的 `Session` 记录输出编码选择（自动 / 来自某输入 / 指定编码）与行尾选择（自动 / LF / CRLF / CR），在 `refresh_output_settings` 覆盖默认值。
7. `MergeDoc` 把连续同类行组合为 `MergeGroup`（Stable / Delta / Conflict），并提供行级编辑原语 `set_line_text` / `insert_line` / `delete_line`（冲突占位与未解决冲突组拒绝修改；删除到空的分组不产生输出行）：
   - 自动合并：Stable 保留 A 行；Delta 采用自动来源（B/C）；Conflict 生成占位行，未解决时 `output_lines()` 返回 `Err(未解决数)`；
   - `choose` 切换当前组来源（再次点击取消；清空选择回到冲突），`set_chosen` 直接设置来源（支持 A+B 顺序拼接），`choose_global` 按作用域（全部/未解决/仅空白冲突）重置并全局决定，`reset_auto`、`set_deltas_to_conflicts`；
   - `apply_regex_auto_merge`：`^(?:pattern)$` 整行匹配冲突组首行（A、B、三路时 C，缺失侧按空串），匹配则组采用 C（两路 B），多行组在首行后拆分；
   - `edit_line` 修改/拆分输出行并标记 edited；
   - `output_lines` / `render_text` 生成合并结果，编码与行尾由 `OutputSettings`（默认取 A）决定。
8. `engine::open_session` 加载输入并构建 `Session`（rows + 可选 MergeDoc）；`try_auto_save` 实现 `--auto`：无冲突写输出退出 0，有冲突返回 `None` 继续 GUI；二进制相同按 KDiff3 规则选择来源直接复制，不同报错。`--auto` 遇到行尾冲突直接按默认行尾写出，不询问。
9. GPUI 界面：`InputModel`/`OutputModel` 把 session/doc 投影为渲染模型；`OutputModel` 跳过没有输出行的空分组（未解决冲突仍保留占位行）；`editor::OutputEditor` 在 `MergeDoc` 之上维护扁平输出缓冲的选区（anchor/cursor，UTF-8 字节列）、编辑原语（单行/多行替换、换行拆分、粘贴、Backspace/Delete、插行/删行）与快照撤销/重做（仅快照 `groups`，连续输入合并一步；外部重算调用 `reset` 清理历史并裁剪光标）。`paint.rs` 按 `AlignRow` 只绘制可视行（22px 行高、等宽字体、`TextRun.background_color` 做字符级高亮、`ContentMask` 裁剪、水平偏移），输出区绘制选区底色与光标，并用 `ShapedLine::split_at` 做列↔像素宽度换算；`app.rs` 维护滚动、当前行/组、手动锚点、弹层、输出编辑器焦点（`OutputEditor` key context）与保存状态。

## 交互模型

- 点击输入行 → 选中行并同步当前合并组与输出窗格位置（焦点回到根容器，避免误编辑输出）；点击/拖动输出行 → 聚焦输出编辑器、设置选区/光标，同时同步当前组与输入窗格。
- 输出编辑器（`F2` 或点击输出区聚焦）：键入、`Enter` 插行/拆分、`Backspace`/`Delete` 删除或合并行、方向键/Home/End（+Shift 选区）、鼠标拖选；`OutputEditor` context 绑定 `Ctrl+A/C/X/V/Z/Shift+Z/Y/Enter/D`（覆盖全局 `Ctrl+V` 粘贴输入）；冲突占位行只读并提示先采用 A/B/C；`Esc` 收起选区并交还根焦点。编辑经 `after_editor_change` 标记未保存并重建 `OutputModel`；采用 A/B/C、全局选择、自动解决、正则、选项、手动对齐、重载/换文件等外部重建调用 `editor.reset` 清理撤销栈并同步光标。
- 当前组采用/取消 A/B/C（Alt+1/2/3 或按钮）：遵循 KDiff3 的“点击切换 + 多选按点击顺序拼接”语义；清空选择回到未解决冲突。自动前进开启时，解决冲突后按 `auto_advance_delay_ms` 延迟跳到下一个未解决冲突（延迟期间导航/选择/编辑/采用/弹层会取消；0 立即）。
- 全局选择、自动解决、全部设为冲突、正则应用、手动对齐变更、选项变更、重载/换文件/粘贴/拖放/切换模式在会重置手动选择或编辑时，经统一 `PendingAction` 确认弹层（继续/取消）后执行。
- 选项弹层：忽略大小写/数字/C/C++ 注释（重算对齐，持久化），显示空白字符与高亮空白差异（仅影响绘制，持久化）。
- 合并开始（GUI 与 `--auto`）时，未解决空白冲突按 `white_space_2file_default`/`white_space_3file_default` 自动采用对应来源（`--qall` 关闭），随后再按设置运行正则自动合并。
- 未解决冲突 > 0 时禁用保存/另存；关闭有未保存合并结果的窗口时弹出确认（保存并退出 / 不保存退出 / 取消）。
- 退出码：保存后关闭返回 0；未保存关闭或取消返回 1；纯 diff/二进制视图关闭返回 0。
- 输入编码下拉（窗格头）：自动检测 / `TextEncoding::CHOICES` 列表 / 手动标签输入；手动覆盖设置 `InputSlot.encoding_manual=true` 并按原始字节重新解码，`F5` 重载保留覆盖；变更走统一 `PendingAction` 确认（手动合并修改存在时）并刷新缓存行。
- 输出编码/行尾下拉（输出栏）：选择写入 `Session.output_encoding_choice` / `output_line_ending_choice` 后调用 `refresh_output_settings`，立即影响状态栏与保存字节；合并结果存在时标记未保存。
- 行尾冲突：输出栏显示「输入行尾不一致：A=LF B=CRLF；当前按 LF 保存」警告；保存时若行尾仍为自动且存在冲突，弹出 `ConfirmLineEnding`（按 X 保存 / 取消，可携带关闭窗口意图），确认后写出；显式选择行尾则跳过询问。
- 设置持久化：主题、显示空白字符、高亮空白差异、忽略大小写/数字/注释、自动前进与延迟、空白冲突默认来源、正则与合并开始自动运行开关、最近文件。

## CLI 契约

- `rdiff [OPTIONS] <FILE1> <FILE2> [FILE3]`，选项与位置参数任意顺序；`--base` 把第一个文件设为 A；`-m`/`-o`/`--out` 进入合并模式；`-o` 隐含合并。
- 兼容 git 内置 kdiff3 模板：
  - `rdiff --L1 "$MERGED (A)" --L2 "$MERGED (B)" "$LOCAL" "$REMOTE"`
  - `rdiff --auto --L1 ... --L2 ... --L3 ... -o "$MERGED" "$BASE" "$LOCAL" "$REMOTE"`
  - `rdiff --auto --L1 "$MERGED (Local)" --L2 "$MERGED (Remote)" -o "$MERGED" "$LOCAL" "$REMOTE"`（两文件合并）
- `--auto` 无 `-o` 时 stderr 提示并忽略；`--qall` 关闭合并开始时的自动解决/正则自动合并。

## 测试

- `crates/rdiff-core` 单元测试：编码/行尾/二进制、成对 diff、对齐不变量（含随机输入）、fine diff、14 种合并分类、选择/全局/正则/编辑/手动锚点/序列化。
- `crates/rdiff` 单元测试：CLI 解析形态、engine 准备与二进制/CRLF 输出、view model 投影、`editor::OutputEditor`（选区/多行替换/插删行/撤销重做/只读占位/外部重建裁剪）、无头 GPUI 交互测试（打开/选项/编码/行尾/输出编辑器键入、鼠标拖选、剪贴板、撤销重做与保存）。
- `crates/rdiff/tests/cli.rs`：子进程验证 `--auto` 无头写出、二进制复制、错误退出码（2/1）。
- UI 手动验收：真实窗口截图与交互（diff、merge、冲突解决、手动对齐、正则合并、双击/快捷键、保存）。
