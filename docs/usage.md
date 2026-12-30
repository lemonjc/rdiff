# 使用说明

rdiff 支持双栏 diff、三路 diff、两文件合并与三路合并，调用形式兼容 KDiff3 风格的参数，并可直接用于 `git difftool` / `git mergetool`。

## 构建与启动

要求：Rust 1.85+（edition 2024）、Visual Studio Build Tools 与 CMake。

```powershell
cargo build --release
# 产物: target\release\rdiff.exe
cargo test --workspace
```

Windows 产物使用 GUI 子系统：双击或从启动器打开不会弹出控制台窗口；在 `cmd` / PowerShell / Git Bash 中执行 `rdiff --help`、`--confighelp`、`--auto` 等 CLI 用法时，若标准输出未重定向会自动附着到父控制台，重定向或管道输出保持原样。

## 命令行

```text
rdiff [选项] <文件1> <文件2> [文件3]

rdiff a.txt b.txt                      双栏 diff
rdiff a.txt b.txt c.txt                三路 diff
rdiff --merge a.txt b.txt              两文件合并（每个差异都是冲突）
rdiff --merge base.txt local.txt remote.txt -o merged.txt
```

| 选项 | 说明 |
|---|---|
| `-m, --merge` | 合并输入 |
| `-o, --output <文件>` | 输出文件（隐含合并）；`--out` 为兼容别名 |
| `-b, --base <文件>` | 显式指定 base 作为输入 A，位置参数依次为 B、C |
| `--auto` | 无未解决冲突时不打开窗口，直接写输出并退出 0（需 `-o`） |
| `--qall` | 不自动解决冲突（关闭合并开始时的自动解决/正则自动合并） |
| `--L1/--L2/--L3 <别名>` | 替换输入 A/B/C 的显示名称 |
| `-L, --fname <别名>` | 依次替换输入显示名称（可重复） |
| `--cs <键=值>` | 临时覆盖配置（可重复，键名见 `--confighelp`） |
| `--config <文件>` | 本次运行改用指定 JSON 设置文件 |
| `--confighelp` | 列出配置键、当前值与说明后退出 0 |
| `-h, --help` / `-V, --version` | 帮助 / 版本 |

退出码：`0` 成功（合并已保存或纯 diff 查看）；`1` 取消/未保存/错误；`2` 命令行用法错误。

`--auto` 语义与 KDiff3 一致：无未解决冲突时直接写输出、退出 0、不显示窗口；仍有冲突时打开界面，解决并保存后关闭窗口退出 0，取消/未保存退出 1。

## Git 集成

### 通过设置页一键配置

打开「设置 → Git」，选择作用域：

- **全局**：写入 `~/.gitconfig`（`git config --global`）。
- **当前仓库**：根据已打开文件路径检测 Git 仓库根目录，写入仓库本地配置（`git config --local`）。

diff 与 merge 可以分别安装和移除：

- 「Git diff 工具」写入 `diff.tool=rdiff`、`diff.guitool=rdiff`、`difftool.rdiff.cmd`；「移除 diff 配置」只清理这些 rdiff 项，且仅在对应默认工具仍为 `rdiff` 时移除 `diff.tool` / `diff.guitool`。
- 「Git merge 工具」写入 `merge.tool=rdiff`、`merge.guitool=rdiff`、`mergetool.rdiff.cmd`、`mergetool.rdiff.trustExitCode=true`；「移除 merge 配置」只清理这些 rdiff 项，且仅在对应默认工具仍为 `rdiff` 时移除 `merge.tool` / `merge.guitool`。

不会修改 `difftool.prompt` / `mergetool.prompt` 或其他工具配置。

### 手动配置

`rdiff` 支持 Git 内置 kdiff3 工具模板的完整调用形态（选项与位置参数混排、`--L1/--L2/--L3`、`-o`、`--auto`、两文件无 base 合并）：

```powershell
# 把 C:/Tools/rdiff/rdiff.exe 换成实际路径
git config --global diff.guitool rdiff
git config --global difftool.rdiff.cmd '"C:/Tools/rdiff/rdiff.exe" --L1 "$MERGED (A)" --L2 "$MERGED (B)" "$LOCAL" "$REMOTE"'
git config --global merge.guitool rdiff
git config --global mergetool.rdiff.cmd '"C:/Tools/rdiff/rdiff.exe" --auto --L1 "$MERGED (Base)" --L2 "$MERGED (Local)" --L3 "$MERGED (Remote)" -o "$MERGED" "$BASE" "$LOCAL" "$REMOTE"'
git config --global mergetool.rdiff.trustExitCode true

git difftool --gui --tool=rdiff
git mergetool --gui --tool=rdiff
```

也可以直接复用/替换现有的 kdiff3 配置（`difftool.kdiff3.cmd` / `mergetool.kdiff3.cmd`）。无共同祖先的两文件合并由 Git 自动使用 `--L1/--L2 -o "$MERGED" "$LOCAL" "$REMOTE"` 形态。

## 配置覆盖

```powershell
# 临时用 C 方的空白解决三路空白冲突，再走无头保存
rdiff --cs WhiteSpace3FileMergeDefault=C --auto -o out.txt base.txt local.txt remote.txt
# 本次改用指定 JSON 设置文件，可叠加多个 --cs（后者覆盖前者与设置文件）
rdiff --config my-rdiff.json --cs IgnoreCase=true --cs Language=English a.txt b.txt
# 列出全部键、当前值与说明后退出
rdiff --confighelp
```

- 优先级：默认值 < 设置文件（或 `--config` 指定文件）< `--cs`。
- 支持的键：`Theme`、`ShowWhitespace`、`HighlightWhitespaceDelta`、`ShowLineNumbers`、`WordWrap`、`SyntaxHighlight`、`IgnoreCase`、`IgnoreNumbers`、`IgnoreComments`、`AutoAdvance`、`AutoAdvanceDelay`（0–2000 ms）、`WhiteSpace2FileMergeDefault` / `WhiteSpace3FileMergeDefault`（`0`/`off`、`1`/`A`、`2`/`B`、`3`/`C`）、`AutoMergeRegExp`、`RunRegExpAutoMergeOnMergeStart`、`CreateBakFiles`、`AutoCopySelection`、`Language`（`zh-CN`/`en`）、`TabSize`（1–16）、`ReplaceTabs`、`AutoIndentation`、`FontFamily`、`FontSize`（8–18 px）、`ShowOnlyDifferences`、`ContextLines`（0–50）、`IgnoreMinorDifferences`、`IgnorableCmdlineOptions`。
- 布尔值接受 `true/false`、`1/0`、`yes/no`、`on/off`；未知键或非法值 stderr 报错并退出 2；`--config` 文件缺失或不是有效 JSON 退出 2。
- `ignorable_cmdline_options`（默认 `-u;-query;-html;-abort`）列出允许忽略的未知参数（分号分隔）；未列入的未知选项仍退出 2。

配置文件格式与全部字段说明见 [配置说明](configuration.md)。
