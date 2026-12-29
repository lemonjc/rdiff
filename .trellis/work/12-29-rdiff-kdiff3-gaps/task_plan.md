# rdiff 功能补齐：对齐 KDiff3 0.9.98 的 P1 + P2 缺口（分阶段实现）

## 当前状态与下一步

- 阶段：**实施中 — 当前 S7**（2026-12-29；S1–S6 已验收并提交）。用户已确认范围 **P1 + P2**（文件级 diff/merge 与 KDiff3 的体验差距）；随后授权「按计划实施」（S1–S7 逐阶段实现、验收并提交）。过程与证据见 [progress.md](progress.md)。
- 前置：v1 已交付（7 个提交，HEAD `b7bbee8`，工作树干净）。v1 计划与验收证据见 [../12-29-rdiff-gpui-diff-merge/task_plan.md](../12-29-rdiff-gpui-diff-merge/task_plan.md)；本计划的源码/文档依据见 [findings.md](findings.md)。
- 覆盖：G1–G14（见需求表），分 7 个阶段 S1–S7。**P3 不在本计划**（目录比较/合并、历史/日志自动合并 + IrrelevantMergeCmd + 正则测试框、预处理命令 sed、KIO/KPart/Explorer 集成），另立后续计划。
- 首个交付入口（S1 完成后）：无参数 `rdiff` 打开空态窗口 → 打开/拖放/粘贴建立 2–3 个输入 → diff 或 merge；`F5` 重载。
- 下一步允许动作：实施 **S7**；每阶段结束运行阶段验收（`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、该阶段真实窗口验证），通过并提交后再进入下一阶段。
- 失败处理：验收失败先修到通过，不跳过、不静默降级；遇到需用户决定的取舍（见「决策点」）先提问；本机无法验证的项（外部纯文本拖放、物理打印、Linux/macOS）记录「未验证」并给出替代证据。

## 已确认决策（用户）与约束

| 决策 | 结论 | 来源 |
|---|---|---|
| D1 范围 | P1 + P2：补齐文件级 diff/merge 的 KDiff3 体验差距（G1–G14） | 用户回答（2026-12-29） |
| D2 不在范围 | P3：目录比较/合并、历史/日志自动合并及配套、预处理命令（sed）、KIO/KPart/Explorer 集成 | 用户回答 |
| D3 本次授权 | 只写计划；不改代码，实施另行授权 | 用户回答（plan_only） |
| D4 兼容约束 | 保持 v1 已验收契约：git difftool/mergetool CLI 形态与退出码、`--auto` 无头语义、洁净室 MIT（不复制 KDiff3 代码/文案/测试数据）、已有 70 项测试继续通过（行为意图不变时更新断言） | v1 计划 D4/D1 + README + 基线检查 |
| D5 平台 | Windows 11 主目标，代码保持跨平台；Linux/macOS 仍标未验证 | v1 计划 D6 |
| D6 路线可调整 | 阶段内实现方式（编辑器、换行缓存、打印等）可依 spike 结果调整，但用户可见验收必须满足；偏离写入 findings/progress | 本计划（拟议路线） |

## 需求与验收总表（G1–G14）

| 编号 | 缺口（上轮对比） | 阶段 | 验收证据（摘要） |
|---|---|---|---|
| G1 | 打开/文件输入：打开对话框、最近文件、拖放文件、粘贴文本为输入、`F5` 重载、同名路径消歧、每窗格更换 | S1 | 单测（消歧/最近/内存源）+ 空态窗口/打开/拖放/粘贴/重载/更换窗口实测 + 截图 |
| G2 | 主输出编辑器：任意选区、剪切/复制/粘贴、全选、撤销/重做、插入/删除行 | S4 | `EditorBridge` 逻辑测试 + 窗口内直接编辑/剪贴板/撤销/保存文件断言 + 截图 |
| G3 | 输出编码/行尾选择器、混合行尾冲突提示、每输入编码覆盖 | S3 | core 重解码/编码/行尾字节测试 + 窗口编码/行尾选择与冲突警告实测 + 保存字节断言 |
| G4 | 忽略选项接线（大小写/数字/C++ 注释）+ 空白双开关 + 输入摘要列/空白差异高亮 | S2 | core 选项/注释/空白冲突测试 + 摘要列/棋盘格高亮窗口实测 + 截图 |
| G5 | 空白冲突自动解决默认值、重算前未保存确认、auto-advance 延迟（0–2000ms） | S2 | core 默认解决/`--qall` 测试 + 状态机测试 + 确认弹层与延迟窗口实测 |
| G6 | 布局显示：可拖分栏、word wrap、行号开关、窗格显隐、分栏方向、滚动条拖动 | S5 | 布局/折行/点击换算单测 + 同一窗口实测拖拽/wrap/显隐/滚动 + 重启持久化 + 截图 |
| G7 | 导航补齐：当前/第一个/最后一个差异跳转、窗格键盘导航 | S5 | 导航单测 + 窗口实测 + README 快捷键更新 |
| G8 | 查找/查找下一个（`Ctrl+F`/`F3`，输入与输出） | S6 | 查找遍历单测 + 窗口实测（滚动/高亮/计数）+ 截图 |
| G9 | 打印/导出（HTML 对照视图 + 浏览器打印） | S6 | HTML 生成器单测 + 窗口 `Ctrl+P` 生成并打开 HTML + 截图；物理打印未验证 |
| G10 | Split/Join Diff Sections | S6 | MergeDoc 分组测试 + 窗口操作与保存门禁实测 + 截图 |
| G11 | 保存 `.orig` 备份 + 自动复制选区 | S6 | 备份策略单测 + 剪贴板验证 + 文件断言 |
| G12 | Overview 模式（Normal/AB/AC/BC）、总量统计弹层、二进制状态详情 | S6 | marks/统计单测 + 窗口模式切换与统计弹层实测 + 截图 |
| G13 | 设置面板与定制：字体/颜色/字号/tab/自动缩进/语言/快捷键/最近管理/窗口几何 | S7（窗口几何/分栏持久化先在 S5 落地） | 设置读写/快捷键映射单测 + 设置面板实测 + 英文界面截图 + 重启保持 |
| G14 | CLI 配置覆盖：`--cs`、`--config`、`--confighelp`、可忽略参数白名单 | S7 | CLI 子进程测试（未知键退出 2/`--confighelp`/忽略参数）+ 临时仓库 `--cs` 影响 `--auto` 结果 |

## 阶段计划

### S1 — 文件槽位与打开闭环（G1）

**状态**：已完成（core/session/engine/CLI/UI 改造 + 8 项无头 GPUI 交互测试；真实窗口截图验证因工作站锁定未重拍，rfd 文件选择与 OS 拖放事件未自动化，见 [progress.md](progress.md)）。

**结果**：`rdiff` 无参数打开空态窗口；可通过打开对话框、每窗格更换、拖放文件、粘贴剪贴板文本建立 2–3 个输入并支持输出槽；`F5` 重载磁盘输入；同名文件显示可区分标签；最近文件持久化并可用于重开。

**工作包**
1. **槽位化会话模型**：`crates/rdiff/src/engine.rs` 把 `TextSession` 从固定 `sources: Vec` 改为 `inputs: [Option<SourceText>; 3]` + 每槽位来源（文件路径 / 内存文本）+ `output: Option<PathBuf>` + 显式模式（diff/merge）。`Prepared` 增加空/部分槽位会话；`main.rs` 与 `cli.rs` 对 0–1 个文件不再直接退出 2：0 个文件打开空态 GUI，1 个文件打开 GUI 并仅填充 A 槽等待第二输入（原 `cli.rs:164` 拒绝单文件的检查及对应单元测试按新意图更新，写入 progress）；`--auto` 无头路径契约不变（仍需 2/3 个输入文件 + `-o`，否则按用法/运行错误退出）。
2. **空态与打开弹层**：空态视图（打开文件…、粘贴剪贴板为新输入、最近文件、拖放提示）。`Ctrl+O` 打开「打开文件」弹层：A/B/C 三个槽（rfd 单文件选择、清空）、输出槽（可选、保存位置选择）、[比较]/[合并] 动作；最近输入/输出分区可点击填充或替换。每窗格头增加「更换…」按钮（选择文件/清空），2↔3 输入切换时重建对齐/合并。
3. **拖放与粘贴**：根视图 `on_drop::<ExternalPaths>` 接收 1–3 个文件，按顺序填入 A/B/C 并清空输出（≥2 个文件立即重算；2→diff，3→三路）；输入窗格 `Ctrl+V` / 命令「粘贴为输入」用 `cx.read_from_clipboard()` 取文本，创建显示名为「剪贴板文本」的内存 `SourceText`，替换该槽并重算。外部纯文本拖入为探测项：GPUI 只确认路径拖放（`ExternalPaths`）；拿不到文本拖放则记录未验证并用粘贴替代。
4. **`F5` 重载**：重新读取所有文件槽位并重算对齐/合并；内存来源跳过并提示；输出已修改时的确认在 S2 接入（S1 按现有手动对齐方式直接重算，S2 补齐统一确认）。
5. **同名文件消歧**：新增 `display_names()`（文件名冲突时按公共父目录补足到可区分前缀，参考 KDiff3 `improveFilenames`；内存源用「剪贴板文本 1/2」）；用于窗格头与标题；单元测试覆盖同目录重名（同文件）、不同目录同名、单侧同名。
6. **最近文件**：`Settings` 增加 `recent_inputs: Vec<String>`、`recent_outputs: Vec<String>`（去重、最近在前）；CLI 启动、打开、保存时更新并写盘；Open 弹层与最近按钮共用。

**验收**
- 单测/子进程：消歧命名、最近列表更新/去重/持久化、内存 `SourceText`（换行/编码默认）、槽位数量到模式映射；既有 CLI 测试（`--auto`、退出码、`--help/--version`）全绿。
- 真实窗口（截图）：无参数空态；`Ctrl+O` 打开 2 文件→diff、加输出→merge；拖放 2 文件；`Ctrl+V` 粘贴文本替换 A 并重算；改磁盘文件后 `F5` 刷新；同名文件窗格头可区分；最近文件可重开；窗格「更换…」生效。
- `cargo fmt --check`、clippy `-D warnings`、`cargo test --workspace` 通过。

**风险/未验证**：槽位化重构牵动 `app.rs` 状态机与保存/关闭逻辑（现有 70 项测试回归保护）；外部纯文本拖入未验证；Linux/macOS 文件对话框未验证。

### S2 — 差异/合并选项、空白显示与安全保护（G4、G5）

**状态**：已完成（core/settings/UI 改造 + 引擎与无头 GPUI 测试；真实窗口截图因工作站锁定未重拍，见 [progress.md](progress.md)）。

**结果**：忽略大小写/数字/C++ 注释可用并持久化；空白显示拆成「字符显示」与「差异高亮」两开关 + 输入摘要列；空白冲突可按默认来源自动解决（2/3 文件）；任何将丢失手动编辑的重算先确认；auto-advance 有可配置延迟（0–2000ms，默认 500）。

**工作包**
1. **`rdiff-core` 选项**：`DiffOptions` 增加 `ignore_comments`；`normalize_key` 剥离 C/C++ 注释（`//` 至行尾、`/* */` 跨行，跳过字符串/字符字面量），并标记纯注释行；合并分类把「仅注释/空白变化」视为空白类冲突（对齐 KDiff3 `removeComments`/`bContainsPureComment` 语义；边界写入文档与测试）。
2. **选项接线与设置**：`Settings` 增加 `ignore_case`、`ignore_numbers`、`ignore_comments`、`show_whitespace_chars`（迁移旧 `show_whitespace`）、`highlight_whitespace_delta`、`white_space_2file_default`/`white_space_3file_default`（0 关闭/1 A/2 B/3 C）、`auto_advance_delay_ms`（0–2000，默认 500）。命令栏加「选项」弹层（忽略大小写/数字/C++ 注释、显示空白字符、高亮空白差异），变更后重算（走确认）。
3. **空白显示与摘要列**：输入窗格左侧新增摘要列（约 18px）：差异/缺失/冲突色块或字母、空白差异棋盘格（`highlight_whitespace_delta` 开时）、缺行断线；`show_whitespace_chars` 等价现 `show_whitespace`；两开关互不替代。绘制在 `paint.rs`，行号槽右移；view-model 提供逐行摘要标记。
4. **重算确认**：core 增加 `MergeDoc::has_manual_changes()`（相对自动结果是否有用户编辑/选择/手动对齐）；UI 集中 `confirm_modified(action)` 弹层（继续/取消）覆盖：手动对齐添加/清除、全局选择、正则应用、自动解决、全部设为冲突、选项变更、`F5` 重载、换文件/粘贴/拖放替换。
5. **空白冲突默认值**：合并开始（GUI 与 `--auto`）且 `!cli.qall` 时，按 `white_space_3file_default`/`white_space_2file_default` 调用 `choose_global(side, UnsolvedWhitespaceConflicts)`，随后再应用正则合并开始；`--qall` 同时关闭两者；顺序与统计写入测试。
6. **Auto-advance 延迟**：按 `auto_advance_delay_ms` 延迟跳转到下一个未解决冲突；期间任何用户操作（选择、导航、编辑、再次采用、打开弹层）取消待跳转（`cx.background_executor().timer` + 代次编号，参考 rgit `app.rs:752-763`）；0 立即跳转（兼容 v1 行为）。

**验收**
- core 测试：忽略大小写/数字/注释（字符串内 `//`、跨行块注释、纯注释行、代码+注释）；空白/注释冲突在默认选择器下自动解决、`--qall` 保留冲突；默认选择器映射；`has_manual_changes` 状态矩阵；摘要行标记计算。
- 设置测试：旧 `show_whitespace` 迁移到 `show_whitespace_chars`；默认值与范围裁剪（延迟 0–2000）。
- 窗口实测（截图）：选项弹层切换后忽略差异生效；摘要列/空白差异棋盘格可见；手动修改后触发重算弹确认（取消保留、继续重算）；auto-advance 500ms 可见延迟与操作取消；`--auto` + 空白默认值在无头路径生效。
- 检查全绿。

**风险/未验证**：注释剥离不是完整 C 语法分析，字符串/原始字符串字面量等极端情况列为已知限制并测试常见情形；注释语义影响空白冲突分类，需与默认解决行为一起验证。

### S3 — 编码与行尾控制（G3）

**状态**：已完成（core/session/UI 改造 + core/session/engine 单测与无头 GPUI 交互测试；真实窗口截图因工作站锁定未重拍，见 [progress.md](progress.md)）。

**结果**：每个输入可手动覆盖编码并重新解码；输出编码（自动/A/B/C/指定）与行尾（自动/LF/CRLF/CR）可在界面选择并作用于保存；混合行尾被检测并提示，保存前确认。

**工作包**
1. **核心**：`SourceText::reload_with_encoding(TextEncoding)` 从原始字节按指定编码重解码并重建行（保留 `raw`）；`TextEncoding::from_label` 与编码标签列表（encoding_rs 支持集合：UTF-8、UTF-16 LE/BE、GBK/GB18030、Shift_JIS、windows-1252 等）；`encode_text` 增加 BOM 控制；`default_output_settings` 增加 `line_ending_conflict` 检测（输入非 `None` 行尾风格 >1 种或 Mixed；默认沿用 A 的 dominant，A 无行尾则取已有输入）。
2. **输入编码覆盖**：窗格头编码标签改为下拉（自动检测 + 编码列表 + 标签输入），选择后重解码该槽并重算（走确认）；标注来源「自动/手动」。
3. **输出选择器**：输出面板头/状态栏增加输出编码下拉（自动（沿用 A）/来自 A / 来自 B / 来自 C / 指定编码）与行尾下拉（自动/LF/CRLF/CR）；写入 `output_settings` 并立即影响状态栏与保存；全局默认项（auto）留待 S7 设置面板。
4. **行尾冲突提示与保存确认**：`line_ending_conflict` 时输出头显示警告 chip（如「输入行尾不一致：A=LF B=CRLF；当前按 LF 保存」）；GUI 交互保存时若选择为「自动」且存在冲突 → 保存前确认弹层「按 X 保存 / 取消」，显式选择行尾后不再提示；`--auto` 无头无法弹窗，沿用默认行尾直接写出（该行为写入 README 与测试）。

**验收**
- core 测试：UTF-8 BOM/UTF-16LE/BE 重解码与重编码字节、GBK/Shift_JIS 样例重解码、CRLF/LF/CR/Mixed 冲突检测、默认输出设置、指定编码输出字节。
- 窗口实测（截图）：GBK 样例切换编码后文本正确重排；输出编码选 UTF-16 LE 保存后字节为 UTF-16；行尾选 CRLF 与 LF 保存字节不同；混合行尾警告与保存确认弹层；状态栏显示输出编码/行尾。
- 检查全绿。

**未验证/限制**：encoding_rs 不支持 UTF-32（保持现有回退并在文档记录）；跨平台编码名称显示一致性未验证。

### S4 — 可编辑输出区（G2）

**状态**：已完成（回退路线：结构化输出区 + 自建 `OutputEditor` 扁平编辑引擎与快照撤销栈；7 项 editor 单测 + 3 项无头 GPUI 输出编辑测试；真实窗口截图因工作站锁定未重拍，见 [progress.md](progress.md)）。

**结果**：输出区成为真正的多行编辑区：可直接输入、选区、剪切/复制/粘贴、`Ctrl+A` 全选、撤销/重做、插入/删除行；保留源色条/A-B-C/m/? 标记/冲突行样式；编辑内容与保存一致，未解决冲突仍禁存；v1 逐行编辑弹层被替换并清理。

**工作包**
1. **Spike（先行，短验证）**：用 gpui-component 多行编辑引擎（`TextareaState`/`EditorState`、`InputEditsEvent` 编辑批次、`LineDecorationCollection`/`GutterDecoration`、Undo/Redo）承载输出区，验证行装饰（源色条/标记/冲突背景/当前组高亮）与编辑事件可用（API 事实见 findings；若装饰不可行再评估）。
2. **`EditorBridge`（纯逻辑，可单测）**：维护 `MergeDoc` ↔ 编辑器全文的行映射：
   - 选择 A/B/C、自动解决、全局选择、正则、手动对齐、split/join 重建 → 重算缓冲（按确认规则处理手动编辑）；
   - 编辑/粘贴/删除/插行 → 更新 `MergeLine`（`edited=true`、`m` 标记、插行归属相邻组、删行移除输出行）；
   - 冲突占位行只读（未解决冲突不能通过编辑文本消除；采用 A/B/C 才解决并替换该组输出行）；
   - 撤销/重做由编辑器引擎处理（或回退路线下自维护操作栈）。
3. **界面整合**：`render_output_area` 换为编辑器视图 + 装饰；输入/输出组选中与滚动联动保持；`F2` 改为聚焦输出编辑器并定位当前组；`OutputModel` 适配新的行映射（保留给概览/导航/状态栏使用）；移除旧编辑弹层及相关死代码。
4. **回退路线**（若第 1 步不成立）：保留结构化行渲染，改为选中行就地编辑（Textarea 覆盖）+ 命令/快捷键（插行、删行、全选、复制、粘贴、撤销栈）；验收项不变。

**验收**
- 逻辑测试：`EditorBridge` 覆盖选择来源/自动解决/全局选择后重建、直接修改、粘贴多行、插行、删行、撤销恢复、冲突占位只读、保存序列化；未解决冲突禁存与关闭确认不变。
- 窗口实测（截图 + 文件断言）：输出区直接键入文字、选择多行复制/粘贴、剪切、`Ctrl+A`、`Ctrl+Z`/`Ctrl+Shift+Z`、`Enter` 插行、删除行；`m` 标记与源色条正确；采用 A/B/C 后对应组替换；保存文件内容与界面一致。
- 检查全绿。

**风险**：最大 UI 技术风险；spike 结论与最终路线写入 findings/progress；编辑区与 `MergeDoc` 的行映射必须有不变量测试（每输出行归属恰好一个组）。

### S5 — 布局、显示与导航（G6、G7；并入 G13 的窗口几何/分栏持久化）

**状态**：已完成（自管比例可拖布局 + 行/输出分隔条 + 滚动条拖动 + `RowMetrics` 变高折行几何 + 刷新/行号/方向/窗格显隐 + 导航动作与窗格键盘导航 + 布局/窗口设置持久化；5 项 row_metrics 单测 + 4 项 S5 无头 GPUI 测试；真实窗口截图因工作站锁定未重拍，10k 行探针数据见 [progress.md](progress.md)）。

**结果**：输入/输出分隔条与输入窗格宽度可拖拽并持久化；word wrap 在 2/3 栏同步折行；行号/窗格显隐/分栏方向/滚动条可操作；具备当前/第一个/最后一个差异跳转与窗格键盘导航。

**工作包**
1. **可调布局**：`v_resizable`（输入区/输出区）+ `h_resizable`（输入窗格宽度，2/3 栏）；分栏比例与窗口尺寸（`window.viewport_size()`）写入 `Settings` 并在启动恢复（记录只存尺寸/比例，不存位置）；提供恢复默认布局动作。
2. **Word wrap**：`word_wrap` 开关；使用 GPUI 文本排版折行（`LineWrapper`/`layout_line`，按 (side,line,width,font) 缓存）计算每行折行段；同一 `AlignRow` 行高 = 各侧最大折行数 × 行高；新增 `RowMetrics` 统一供绘制、点击命中、选中、滚动、概览与导航使用（替换固定 `ROW_HEIGHT` 几何假设）；wrap 开启时禁用/隐藏水平滚动。
3. **显示开关**：`show_line_numbers`、显示/隐藏 A/B/C 输入窗格（隐藏不影响输出与同步）、切换输入窗格分隔方向（并排 ↔ 上下，`split_orientation` 持久化）、可拖动滚动条（输入区垂直、输出区垂直、输入水平；保留滚轮/Shift+滚轮）。
4. **导航补齐**：新增「当前差异」「第一个差异」「最后一个差异」动作与按钮（快捷键沿用 KDiff3 习惯 Ctrl+Space/Ctrl+Home/Ctrl+End 的语义但具体绑定可被 S7 改为可配置；保留 F6/F7/F8）；窗格键盘导航（↑↓ PgUp/PgDn Home/End 移动当前行/页并同步滚动）；更新 README 快捷键表与状态栏提示。

**验收**
- 逻辑测试：折行行高/行映射/点击↔行换算（含 2/3 栏不同折行数）、`RowMetrics` 不变量、导航首/末/当前差异、布局与窗口尺寸设置读写。
- 窗口实测（截图）：拖拽输出分隔与窗格宽度；长行 word wrap 在 2/3 栏对齐、滚动/点击/选中/导航正确；行号开关；隐藏/恢复窗格；切换分栏方向；滚动条拖动；首/末/当前差异跳转；重启后布局与窗口尺寸恢复。
- 10k 对齐行样例记录滚动/memory 表现（写入 progress；不设未经验证的硬阈值）。
- 检查全绿。

**风险**：几何从固定行高改为变高，涉及绘制/事件/概览全部路径；用 `RowMetrics` 单一来源 + 单测保护。wrap 性能需缓存并按可视区计算。

### S6 — 查找、Diff 段落、备份、自动复制、打印导出、统计/Overview（G8–G12）

**状态**：已完成（2026-12-29；search/export/stats 新模块 + MergeDoc split/join + 引擎 `.orig` 备份 + 设置两项开关 + UI 查找栏/选项/状态栏按钮/统计弹层/自动复制 + 变高概览几何；新增 16 项测试 = rdiff 10 项单元/引擎 + 5 项无头 GPUI + core 1 项；真实窗口截图与浏览器/打印因工作站锁定未实测，见 [progress.md](progress.md)）。

**结果**：支持查找/下一个；可拆分/合并合并组（Split/Join Diff）；保存时可按设置生成 `.orig` 备份；可自动复制选区；`Ctrl+P` 生成可打印 HTML 对照视图并在浏览器打开；Overview 支持四种模式；提供总量/冲突/二进制统计弹层。

**工作包**
1. **查找栏（G8）**：`Ctrl+F` 打开查找条（输入框、区分大小写开关、命中计数），`F3`/`Shift+F3` 下一个/上一个；搜索 A/B/C 输入行与输出（跳过冲突占位）；命中定位：滚动到对齐行并高亮匹配（字符范围或行高亮）；跨行循环；关闭清除高亮。
2. **Split/Join Diff（G10）**：`MergeDoc` 支持手工分组操作（参考 KDiff3：split 在选区首行前与末行后切开合并组；join 把选区跨过的多个组合并为一个未解决冲突组并生成占位）；UI 按钮/菜单（选中行范围后可用）；与 `has_manual_changes`/确认/保存门禁联动；`reset_auto` 清除手工分组；测试覆盖分组来源与输出。
3. **`.orig` 备份（G11）**：`Settings.create_backup_files`（默认 true，KDiff3 默认 true）；保存覆盖既有目标时先复制为 `<目标>.orig`（已有 `.orig` 则覆盖），失败中止保存并报错；`--auto` 无头写入同一规则；新文件不产生备份；测试四种情况（目标存在/不存在、`.orig` 已存在、目标只读失败）。
4. **自动复制选区（G11）**：`Settings.auto_copy_selection`（默认 false）；开启时：输入窗格行范围选择变化复制所选行文本（多侧按列拼接并带角色标签或仅当前侧——按实现定并写入 README）；输出编辑器选择变化复制所选文本；仅选择变化时写入剪贴板；验证通过 `Get-Clipboard`/测试。
5. **打印/导出（G9）**：纯函数 HTML 生成器（当前对齐行：角色列/行号/颜色/差异/冲突高亮；diff 2 栏、三路 3 栏、merge 附输出列）；`Ctrl+P` 生成临时 HTML 并用系统默认浏览器打开（供打印/存 PDF）；单测覆盖转义、列数、冲突/差异样式；记录：无原生打印对话框（未验证物理打印）。
6. **Overview 模式 + 统计（G12）**：Overview 支持 Normal / A↔B / A↔C / B↔C 模式（`overview_marks` 按对应成对差异/存在性计算，需与 S5 变高几何兼容）；统计弹层（状态栏入口）显示：各输入行数/编码/行尾、二进制相等或文本相等状态（按 pairwise 比较）、合并冲突总数/自动解决/未解决/空白冲突、差异行数；二进制会话用同一弹层显示字节大小与相等状态（保留 `--auto` 行为）。

**验收**
- 单元测试：查找命中遍历（含跨行与大小写）、split/join 分组与占位/计数/reset、备份策略、HTML 生成器（转义/三栏/两栏/合并）、overview 四模式 marks、统计数值、自动复制选区文本。
- 窗口实测（截图 + 文件/剪贴板断言）：查找条跳转/计数；split/join 后冲突计数与保存门禁；保存生成 `.orig`（内容为旧文件）；自动复制选区写入剪贴板；`Ctrl+P` 生成并打开 HTML（含高亮样式）；Overview 模式切换；统计弹层（文本与二进制会话）；均记录截图。
- 检查全绿。

**决策点**：打印采用 HTML 导出 + 浏览器打印（推荐；如需原生打印对话框/打印机驱动，追加平台特定阶段）。

### S7 — 设置面板、定制、语言与 CLI 配置覆盖（G13、G14）

**结果**：设置面板覆盖外观（主题/字体/字号/自定义颜色）、编辑器（tab/自动缩进/自动复制/换行/行号）、差异（忽略选项）、合并（延迟/空白默认/正则/备份）、语言（中文/English）、快捷键、最近文件；配置全部持久化；`--cs`/`--config`/`--confighelp`/可忽略参数按 KDiff3 约定工作。

**工作包**
1. **设置面板**（`Ctrl+,` 或命令栏齿轮；用 `dialog`/`setting`/`switch`/`select`/`color_picker` 等组件）：各分区对应 Settings 字段；修改即时应用（可即时刷新者）或提示重启（语言、快捷键）；「恢复默认」。
2. **外观/编辑器定制落地**：字体族/字号传入输入窗格、输出编辑器与 wrap 缓存键；自定义颜色（A/B/C/冲突/差异背景/当前组/空白高亮）进入 `Palette` 覆盖（默认跟随主题），亮/暗主题下即时刷新。
3. **编辑器行为**：Tab 宽度、Tab 插入空格、自动缩进接入 S4 编辑器（若引擎支持则映射设置；否则在编辑器事件层处理 Tab/Enter）。
4. **语言 i18n**：引入 `rust-i18n` 与 `locales/zh-CN.yml`、`locales/en.yml`，把 `app.rs`/弹层/状态栏/按钮文案改为 `t!` 键；默认 zh-CN，设置可切 English；切换生效方式（重启或即时）按 API 能力决定并记录；核对主要界面与弹层无中文残留（英文截图）。
5. **快捷键**：`shortcuts` 设置（动作→按键）；列出动作与当前绑定，点击捕获新按键、恢复默认；启动时用 `cx.bind_keys`（`Rdiff` 上下文）按设置生成绑定，不调用 `clear_key_bindings`（避免破坏输入框快捷键）；修改后重启生效；纯函数生成绑定列表可单测。
6. **最近文件管理 + 窗口重置**：设置面板查看/清除最近文件；「重置窗口大小/分栏」。
7. **CLI 配置覆盖（G14）**：`--cs <key=value>`（可重复；键名对齐 KDiff3 并映射 Settings：Theme、ShowWhitespace、ShowLineNumbers、WordWrap、IgnoreCase、IgnoreNumbers、IgnoreComments、AutoAdvance、AutoAdvanceDelay、WhiteSpace2FileMergeDefault、WhiteSpace3FileMergeDefault、AutoMergeRegExp、RunRegExpAutoMergeOnMergeStart、CreateBakFiles、AutoCopySelection、Language、TabSize、ReplaceTabs、AutoIndentation、FontFamily、FontSize…；未知键/非法值 stderr 报错退出 2）；`--config <file>`（本次运行改用指定 JSON 设置文件）；`--confighelp`（打印键/当前值/说明，退出 0）；`ignorable_cmdline_options` 设置（默认 `-u;-query;-html;-abort`，分号分隔）命中的未知参数忽略，其余未知参数仍退出 2；`--cs` 优先级：默认 < 设置/`--config` 文件 < `--cs`；CLI 专用开关（`--qall`、`--auto` 等）保持独立；更新 `--help`/README。

**验收**
- 单元/子进程测试：Settings 全字段读写与旧字段迁移；`--cs` 解析/键映射/错误退出 2；`--config` 生效、`--confighelp` 输出完整、忽略参数跳过；快捷键列表生成纯函数；i18n 词典键与代码 `t!` 键一致性（若可行，脚本/测试核对）。
- 窗口实测（截图）：设置面板各分区修改并重启保持；自定义颜色亮/暗主题生效；英文界面主要界面与弹层无中文残留；快捷键重绑（改一个动作，重启后生效）；字体/字号/Tab/自动缩进生效；窗口重置。
- CLI 实测：临时 git/文件场景 `--cs WhiteSpace3FileMergeDefault=C --auto -o out base local remote` 自动解决空白冲突并写出；`--confighelp` 文本；`--config <file>` 与忽略参数。
- 最终全量：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`；git 临时仓库 `mergetool/difftool` 回归；README/架构文档/截图更新；各阶段独立 commit。

**风险/未验证**：gpui-component 内置组件文案（如输入框提示）可能不随 rust-i18n 切换，记录为已知限制；快捷键/语言修改后需重启生效；Linux/macOS 未验证。

## 决策点与待确认取舍（实施前/实施中）

1. **打印路线**：推荐 HTML 对照视图 + 默认浏览器打印（GPUI 无原生打印 API，避免平台打印驱动）；若需原生打印对话框需追加平台特定工作。计划验收按推荐路线。
2. **输出编辑器冲突占位**：推荐未解决冲突占位行**只读**（只能采用 A/B/C 或 split/join 解决，保存门禁不变）；若要求可键入文本覆盖占位仍视为未解决，需要另行定义状态语义。
3. **快捷键生效时机**：推荐启动时按设置绑定、修改后提示重启（避免清空输入框快捷键上下文）；KDiff3 KDE 版为即时生效。
4. **语言切换**：默认重启生效；若 `rust-i18n` 可安全即时切换则即时生效并记录。
5. **文本拖入**：GPUI 仅确认文件路径拖放；外部纯文本拖入作为探测项，不支持时以 `Ctrl+V` 粘贴输入替代并记录未验证。

## 关键风险与技术验证点（详见 [findings.md](findings.md)）

- **S4 输出编辑器同步**：gpui-component 编辑引擎（编辑批次/行装饰/Undo）与 MergeDoc 的行映射是最大未知；先 spike，失败则回退「结构化行内编辑 + 撤销栈」，两者都要满足 G2 验收。
- **S5 Word wrap 几何**：变高行影响绘制、点击、滚动、概览、导航全部路径；`RowMetrics` 单一来源 + 单测 + 10k 行性能记录（不设未验证阈值）。
- **S1 槽位化重构**：`TextSession`/`Prepared`/`RdiffApp` 现强绑定固定 2/3 输入与 `--auto` 无头假设；现有 70 项测试回归 + 新增空槽/内存源/重载/槽位切换测试。
- **S2 注释忽略与空白冲突分类**：纯注释行/空白差异的等值语义影响默认解决；与 KDiff3 `removeComments`/`bContainsPureComment` 对照并记录本实现边界（字符串/字面量处理）。
- **S3 编码范围**：`encoding_rs` 不支持 UTF-32；编码列表限定其支持集合，UTF-32 保持现有回退并记录限制。
- **确认机制集中化**：所有重算入口（手动对齐、全局选择、正则、自动解决、全部冲突、选项变更、重载、换文件、split/join）必须统一走 `confirm_modified`，防止遗漏丢编辑。
- **许可**：保持洁净室，不复制 KDiff3 代码/文案/测试数据；行为对照用本机 KDiff3 或自写夹具。

## 验证与停止条件

- 每阶段结束：运行该阶段验收（`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` + 窗口实测/截图/文件断言），将结果与偏差记录到 `progress.md`（实施时创建/追加）并更新本计划状态，然后按阶段提交（如 `feat(s1): ...`）。
- 验收失败：修到通过再进入下一阶段；不以静默降级、缩小验收或跳过阶段代替。
- 无法验证项：明确记录「未验证」与原因/替代证据（外部纯文本拖放、物理打印、Linux/macOS）。
- 停止：G1–G14 全部满足或明确标记未验证；出现需要用户决定的范围/取舍（决策点 1–5 或新发现）先提问再继续。
- 当前状态：S1–S6 已完成；S7 待实施（2026-12-29 用户授权「按计划实施」）。
