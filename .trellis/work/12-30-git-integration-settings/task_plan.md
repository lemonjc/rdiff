# 设置页 Git 集成：一键配置 diff / merge 工具

## 当前状态与下一步

- 状态：已完成（提交 `2a7deb924d`）
- 首个交付入口：设置弹窗新增 `Git` 标签页，支持全局/当前仓库 Git 配置
- 下一步：无

## 用户请求

在设置中增加将本工具设置为 `git difftool` 和 `git mergetool` 的功能。

## 调研结论

- 当前设置弹窗有 5 个标签页：外观、编辑、差异与合并、快捷键、最近与重置（`crates/rdiff/src/ui/app.rs:8242`），尚无 Git 集成入口。
- `docs/usage.md` 已有手动配置命令：
  - `difftool.rdiff.cmd` 调用 rdiff 双文件 diff；
  - `mergetool.rdiff.cmd` 调用 `--auto ... -o "$MERGED"`；
  - `mergetool.rdiff.trustExitCode true`。
- 现有边界：写入用户 Git 配置属于外部副作用，必须只在显式点击后执行；且不能覆盖用户已有其他工具配置或通过 shell 拼接执行。

## 已确认决策

- **目标范围**：Git 标签页提供作用域选择：
  - `全局`（默认，`git config --global`）；
  - `当前仓库`（根据已打开输入文件路径调用 `git -C <dir> rev-parse --show-toplevel` 检测；未检测到时禁用并显示原因）。
- **安装内容**：仅管理以下 5 个键：
  - `diff.tool = rdiff`
  - `difftool.rdiff.cmd = "<当前可执行文件>" --L1 "$MERGED (A)" --L2 "$MERGED (B)" "$LOCAL" "$REMOTE"`
  - `merge.tool = rdiff`
  - `mergetool.rdiff.cmd = "<当前可执行文件>" --auto --L1 "$MERGED (Base)" --L2 "$MERGED (Local)" --L3 "$MERGED (Remote)" -o "$MERGED" "$BASE" "$LOCAL" "$REMOTE"`
  - `mergetool.rdiff.trustExitCode = true`
- **不修改** `difftool.prompt` / `mergetool.prompt`，不触碰其他工具配置。
- **安装/移除**：
  - 安装覆盖上述 rdiff 专用键，并把默认 `diff.tool` / `merge.tool` 设为 `rdiff`。
  - 移除时删除 rdiff 专用键；`diff.tool` / `merge.tool` 仅在当前值仍是 `rdiff` 时 unset，不覆盖用户后来选择的其他工具。
  - 不存在 rdiff 键时移除视为成功，不报错。
- **命令构造**：使用 `std::process::Command` 分离参数调用 `git`，不经过 shell；生成的 `.cmd` 字符串对可执行路径做双引号转义（含空格、`$`、反引号、双引号）。
- **非阻塞与状态**：检测、安装、移除均通过 `cx.background_spawn` 在后台执行；执行期间按钮禁用；完成后刷新状态并 toast 成功/失败信息。
- **状态展示**：显示当前作用域路径、Git 是否可用、是否为默认 diff/merge 工具、rdiff 命令是否已配置、可执行文件路径。
- **不新增持久化设置字段**：作用域为界面状态，Git 配置本身是外部事实状态，每次打开 Git 标签页重新检测。

## 项目证据

- 设置弹窗与页签：`crates/rdiff/src/ui/app.rs:279`（`SettingsTab`）、`:8227`（`render_settings_modal`）
- 设置控件样式：`crates/rdiff/src/ui/style.rs`（`choice_button`、`setting_switch_row`、`modal_shell`）
- 手动 Git 集成命令：`docs/usage.md:46`
- 构建说明与按钮样式测试：`crates/rdiff/src/ui/app.rs` 中 `settings_*` 集成测试
- 本地化词典：`crates/rdiff/locales/en.yml`（词典覆盖测试会检查所有新增 `tr` 文案）

## 推荐实施路线

### 阶段 1：`git_integration` 模块（纯逻辑 + 进程封装）

- 新增 `crates/rdiff/src/git_integration.rs`：
  - `GitScope`（Global / Local(PathBuf)）
  - `GitBackend`：可注入 Git 程序名 / 额外配置参数（测试使用 `git config --file <tmp>`）
  - `inspect()`：读取上述 5 个键 + 判断 Git 是否可用
  - `install()` / `uninstall()`：按决策执行键值写入/删除
  - `diff_command` / `merge_command` 生成函数与 shell 路径转义函数
- 所有错误转换为用户可读字符串（保留 git stderr，隐藏过长输出）。
- 单元测试使用临时配置文件，不接触真实用户 `~/.gitconfig`：
  - 命令字符串与含空格/特殊字符路径转义
  - 空配置安装、状态检测、再次安装幂等
  - 保留无关配置键与其他冲突工具
  - 移除仅删除 rdiff 键；默认工具已改为其他值时保留其他值
  - 找不到 git 时的错误路径

### 阶段 2：设置页 Git 标签

- `SettingsTab` 增加 `Git`，标签栏增加 `settings-tab-git`；标签文案固定 `Git`。
- 新增 `render_settings_git(language, cx)`：
  - 顶部说明：写入范围与 5 个配置键的用途
  - 作用域 segmented 控件：`全局` / `当前仓库`（未检测到时禁用；显示仓库根目录）
  - 状态卡片：Git 可用性、当前 diff tool、merge tool、rdiff 命令配置情况、可执行文件路径
  - 操作按钮：`设为 Git diff / merge 工具`（主操作，`settings-git-install-btn`）、`移除 rdiff 配置`（`settings-git-uninstall-btn`）、`刷新状态`（`settings-git-refresh-btn`）
  - 执行中显示 `处理中…` 并禁用操作；结果 toast 提示
- App 状态增加 `git_scope`、`git_repo_root`、`git_status`、`git_pending`、`git_backend`；打开设置或切换到 Git 标签时在后台检测仓库与配置。
- 新文案加入 `locales/en.yml`，中文使用默认 key；保持 1000×640 英文界面不溢出。

### 阶段 3：文档与验收

- `docs/usage.md` Git 集成一节补充：设置 → Git 一键配置、作用域、安装/移除行为；保留手动 `git config` 命令。
- `docs/features.md` 设置面板说明补充 Git 标签页。
- 真实窗口检查：深/浅色主题、1000×640 英文布局、安装后状态刷新与 toast；用临时 `--file` 后端或临时隔离配置验证实际写入，不修改本机真实全局配置。
- 回归：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`。

## 验收结果

| ID | 验收结果 | 证据 / 检查 |
|---|---|---|
| R1 | 设置弹窗有 `Git` 标签，可切换全局/当前仓库作用域并显示检测结果 | 无头 UI 测试 + 设置页截图 |
| R2 | 点击安装后目标作用域写入 5 个正确键值，重复安装幂等且不破坏其他 Git 配置 | 临时 `git config --file` 单元测试断言读取结果 |
| R3 | 点击移除后删除 rdiff 专用键，仅在默认工具仍为 rdiff 时 unset 默认工具 | 单元测试覆盖默认工具被改为其他值的情况 |
| R4 | 未检测到 Git 或发生错误时页面显示原因，不崩溃、不误写配置 | 缺失 git 路径测试 + UI 错误态测试 |
| R5 | 后台执行期间界面不卡顿，完成/失败有 toast 与状态刷新 | 无头 UI 测试（`run_until_parked`） |
| R6 | 英文 1000×640 六标签布局、Git 页全部控件可见；中英文文案齐全 | 现有布局测试扩展 + 词典测试 + 截图 |
| R7 | README 不膨胀，详细说明位于 `docs/usage.md` / `docs/features.md` | 文档检查 |

## 验收记录（2026-12-30）

- R1：设置弹窗新增 `Git` 标签；作用域可切换全局/当前仓库，当前仓库由输入文件路径检测；本地作用域无仓库时禁用并显示原因。证据：`settings_git_tab_installs_and_removes_rdiff_config`、`local_target_writes_repository_config`。
- R2：安装写入 5 个键，重复安装幂等，保留无关 Git 配置。证据：`install_inspect_uninstall_round_trip_preserves_other_config`。
- R3：移除清理 rdiff 专用键，默认工具被改为其他值时保留。证据：`uninstall_keeps_defaults_changed_to_another_tool`。
- R4：缺失 Git 时显示错误并禁用安装，不崩溃、不误写。证据：`missing_git_reports_error_without_panicking`、UI 错误态断言。
- R5：检测/安装/移除在后台执行，完成后刷新状态并显示 toast；真实窗口使用隔离 `GIT_CONFIG_GLOBAL` 点击安装成功写入并能读回。
- R6：`modern_chrome_renders_at_minimum_size_light_dark_english` 扩展检查六标签与 Git 页控件在 1000×640 英文下可见；词典测试覆盖新增英文翻译。
- R7：更新 `docs/usage.md` 与 `docs/features.md`，README 保持精简。
- 验证：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`（172 + 8 + 60）全部通过。

## 非目标

- 不自动配置其他 Git 工具（kdiff3、meld 等）或移除它们。
- 不修改 `core.editor`、`merge.conflictStyle`、`difftool.prompt` 等无关配置。
- 不新增 Git 图形操作（status/commit/push）。
- 不持久化作用域选择；每次按当前检测结果重新确认。

## 下一步

等待用户授权实施后从阶段 1 开始。
