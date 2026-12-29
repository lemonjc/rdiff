# Progress — rdiff KDiff3 P1+P2 缺口补齐

## 2026-12-29

- 计划提交：`22fc931` docs(trellis): add staged plan for KDiff3 P1+P2 gaps。
- 用户「按计划实施」：授权 S1–S7 逐阶段实现、验收并提交。
- 开始 **S1（文件槽位与打开闭环，G1）**。

### S1 完成（G1 文件槽位与打开闭环）

- 实现：
  - 新增 `crates/rdiff/src/session.rs`：`Session { inputs: Vec<InputSlot>, output, merge, options, aliases, rows, doc, output_settings, is_binary, binary_copy_source }`；`InputSlot` 区分文件/内存来源；`Session::compute(anchors)` 统一计算；`pane_labels()` 同名文件按最小父目录后缀消歧（参考 KDiff3 `improveFilenames`），内存源重复时按槽位字母消歧。
  - `engine.rs` 改为 `open_session(cli, settings)` / `try_auto_save(&Session, cli)` / `write_output(path, &Session)`；启动正则自动合并仍受 `--qall` 控制。
  - `cli.rs`：允许 0/1 个文件（空参打开空态 GUI；1 个文件填充 A 槽等待第二输入）；`--auto` 无头仍要求 2/3 输入 + `-o`；更新单测。
  - `main.rs`：0/1 文件不再退出 2；CLI 输入/输出记入最近文件。
  - `settings.rs`：新增 `recent_inputs`/`recent_outputs`（去重、最近在前、上限 20）；旧 settings.json 兼容。
  - `ui/app.rs`：`RdiffApp` 改为持有 `Session`；新增空态视图（打开/粘贴/最近文件）、「打开文件」弹层（A/B/C 输入槽 + 输出槽 + 最近文件 + 比较/合并）、每窗格头「更换」「清空」、占位窗格（等待第二输入/粘贴剪贴板）、拖放文件（`on_drop::<ExternalPaths>`）、`Ctrl+V`/「粘贴输入」写内存源、`F5` 重载、`合并视图` 模式切换；标题/状态栏适配槽位与 0/1 输入。
  - `crates/rdiff/Cargo.toml` 增加 dev 依赖 `gpui-kit` 的 `test-support`（仅测试用），引入 `#[gpui_kit::test]` 无头窗口测试。
- 验证：
  - `cargo test --workspace`：38 rdiff 单测（含 8 项无头 GPUI 交互测试）+ 6 CLI 集成 + 45 core 全通过；`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过。
  - 无头 GPUI 测试覆盖：空态打开/关闭打开弹层（Esc）、最近文件填入打开弹层并「比较」生成 diff、`Ctrl+V`/占位窗格「粘贴剪贴板」生成第二输入并重算、清空输入回到占位/空态、合并视图切换（diff↔merge）、`Alt+3` 选择 C + `Ctrl+S` 保存输出、`F5` 重载磁盘更新、拖放路径处理（2 文件→diff；3 文件→三路）。
  - 环境限制：本机 Windows 会话于 18:08 锁定（`LogonUI.exe` 运行），桌面截屏/实时窗口自动化不可用；S1 真实窗口截图与 rfd 原生文件选择点击、OS 文件拖放事件未实测（逻辑已由无头测试/单测覆盖）。

### S2 完成（G4/G5 差异选项、空白显示与安全保护）

- 实现：
  - `rdiff-core/src/text.rs`：`DiffOptions.ignore_comments`；`strip_c_comments` 词法剥离 `//`、`/* */`（跨行状态；跳过字符串/字符字面量）；`line_keys` 跨行生成归一化键。
  - `rdiff-core/src/merge.rs`：空白/注释/大小写/数字导致的仅忽略差异归为空白类冲突；`validate_regex`；`has_manual_changes()` 与自动结果比较。
  - `rdiff/src/settings.rs`：新增 `ignore_case` / `ignore_numbers` / `ignore_comments`、`show_whitespace_chars`（旧 `show_whitespace` 迁移）、`highlight_whitespace_delta`、`auto_advance_delay_ms`（裁剪 0–2000，默认 500）、`white_space_2file_default` / `white_space_3file_default`（0–3）；`diff_options()`、`white_space_default()`。
  - `rdiff/src/engine.rs`：合并开始且 `!cli.qall` 按设置 `choose_global(UnsolvedWhitespaceConflicts, side)` 后再运行正则自动合并；`Settings::default()` 的忽略选项接入 `open_session`。
  - `rdiff/src/view_model.rs` / `ui/paint.rs`：输入摘要列（差异/冲突/空白差异小标记）绘制；`highlight_whitespace_delta` 行底色 + 摘要标记；`show_whitespace_chars` 控制空格/Tab 可见字符。
  - `rdiff/src/ui/app.rs`：统一 `PendingAction` + `Modal::ConfirmModified` 确认弹层覆盖手动对齐、全局选择、正则应用、自动解决、全部设为冲突、选项变更、重载、切换合并模式、换文件/清空/粘贴/拖放/打开新会话（`has_manual_changes()` 判定）；`Modal::Options`（忽略大小写/数字/注释、显示空白字符、高亮空白差异）；`auto_advance_delay_ms` 定时前进（代次编号，`select_row`/`select_group`/`nav_*`/`choose_current`/`begin_edit`/弹层等取消待跳转；0 立即）；`toggle_whitespace` 改为字符显示，新增 `toggle_highlight_ws`；无头测试隔离 settings 路径。
- 验证：
  - `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿：47 rdiff（含 3 项 S2 无头 GPUI 测试）+ 6 CLI + 53 core。
  - core 测试覆盖：忽略大小写/数字/注释（字符串内 `//`、字符字面量、跨行块注释、代码+行尾注释）；仅注释/空白差异判为空白冲突；合并默认空白来源（3 文件默认 C、2 文件默认 A、`--qall` 保留冲突）；`has_manual_changes` 状态（选择/编辑/重置/自动等价选择/无差异转换）；`ignore_case` 影响对齐键。
  - 无头 GPUI 测试覆盖：选项弹层切换忽略大小写后重算并持久化 `ignore_case`；显示选项切换保持弹层打开并写 `highlight_whitespace_delta`；手动采用 C 后全局选择弹确认、取消保留输出、继续按全局重算；auto-advance 延迟 300ms 需推进时钟后跳到下一未解决冲突，`F8` 导航取消待跳转。`window.render_frame` 覆盖摘要列/选项弹层/确认弹层绘制路径。
  - 环境限制：18:25 工作站仍锁定（`LogonUI.exe` 运行），S2 真实窗口截图/实时延迟观感未重拍；由无头渲染帧与时钟推进测试替代。

### S3 完成（G3 编码与行尾控制）

- 实现：
  - `rdiff-core/src/text.rs`：`TextEncoding::CHOICES` 列表（UTF-8/UTF-16 LE/BE、GBK/GB18030/Big5/Shift_JIS/EUC-JP/EUC-KR、windows-1252/1251、ISO-8859-2、KOI8-R，均可经 `from_label` 往返）；`SourceText::reload_with_encoding` 保留 `raw` 按显式编码重解码（识别匹配 BOM、记录 `encoding_had_errors`）；`encode_text` BOM 开关测试；`OutputSettings.line_ending_conflict` 检测（任一 Mixed 或多种非 None 行尾）；`default_output_settings` 输出具体行尾（A 主导，A 无行尾回退 B/C，Mixed 归一到 LF）。
  - `rdiff/src/session.rs`：`InputSlot.encoding_manual` + `set_encoding_override(Option<TextEncoding>)`（None 恢复自动检测）、`reload()` 保留手动编码覆盖；`OutputEncodingChoice { Auto, Input(usize), Encoding }`、`LineEndingChoice { Auto, Lf, CrLf, Cr }`；`Session::refresh_output_settings` 叠加用户选择，`line_ending_prompt_needed`、`line_ending_conflict_detail`。
  - `rdiff/src/ui/app.rs`：输入窗格头编码下拉（Popover：自动检测 + 编码列表 + 标签输入；显示「自动/手动」；重解码走 `PendingAction::SetInputEncoding` 确认保护并刷新缓存行）；输出栏编码下拉（自动沿用 A / 来自 A/B/C / 指定编码 + 标签输入）与行尾下拉（自动/LF/CRLF/CR），立即更新状态栏与保存字节并标记未保存；行尾冲突警告 chip；保存前 `ConfirmLineEnding` 弹层（取消保留文件、确认按默认行尾写出；关闭窗口触发的保存携带 `close_after`）；Popover 关闭/选择后恢复根焦点，保证快捷键继续工作；Esc 关闭下拉。
  - `rdiff/src/engine.rs`：`--auto` 无头遇到行尾冲突直接按默认行尾写出（无弹窗）；输出选择（UTF-16LE 无 BOM + CRLF、来自 B 复制编码与 BOM）写盘字节断言。
- 验证：
  - `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿：55 rdiff（含 4 项无头 GPUI 测试）+ 6 CLI + 58 core。
  - core 测试：编码列表往返、显式编码重解码/恢复自动/GBK 与 UTF-16 显式解码、BOM 开关输出字节、默认输出设置与行尾冲突矩阵（冲突/A 主导/Mixed 归一/全无行尾/CR）。
  - session/engine 测试：输入覆盖开关手动标记并恢复；重载保持手动编码；输出选择叠加（来自 B / 指定编码 / 显式行尾 / 自动还原）；`--auto` 混合行尾直接写出 A 默认 LF；显式 UTF-16LE+CRLF 与来自 B 的 BOM 字节断言。
  - 无头 GPUI 测试：输入编码下拉切换 windows-1252 重解码（缓存行同步更新）并恢复自动检测；手动合并选择后改输入编码弹确认（取消保留、继续重解码并重置自动合并）；输出编码/行尾下拉生效并影响保存字节；自动行尾+冲突触发保存确认（取消不写文件、确认按 LF 写出 UTF-8），显式行尾保存不提示。
  - 环境限制：18:34 工作站仍锁定（`LogonUI.exe` 运行），S3 真实窗口截图未重拍；由无头 Popover 点击/渲染帧与字节断言替代。
