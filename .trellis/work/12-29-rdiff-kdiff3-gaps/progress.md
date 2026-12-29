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
