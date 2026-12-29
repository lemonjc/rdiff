# rdiff

**Rust + GPUI 的原生文件 diff / 三路 merge 工具**，核心行为与交互参考 KDiff3，CLI 兼容 `git difftool` / `git mergetool`。

- 单窗口、无标签页的现代化界面：顶部命令栏 + 对齐输入窗格（2 栏 diff / 3 栏 Base·Local·Remote，可并排/上下、可调宽度、可逐窗格隐藏）+ 右侧概览条 + 下方可调高度的合并输出编辑器；分栏比例与窗口尺寸持久化。
- 行级对齐 + 行内字符级高亮、缺失行占位、空白显示/忽略、输入摘要列、空白差异高亮、概览跳转。
- 三路自动合并与冲突分类（KDiff3 的 14 种结果类别）：逐组采用 A/B/C（可多选按顺序拼接）、全局选择、自动解决、全部设为冲突、可延迟的自动前进。
- 选项弹层：忽略大小写 / 数字 / C/C++ 注释（重算对齐）、显示空白字符、高亮空白差异；空白冲突可按设置默认采用 A/B/C（`--qall` 关闭）。
- 重算安全保护：手动选择/编辑后，任何会重置结果的操作先弹确认（继续/取消）。
- 手动对齐行（修正自动对齐歧义）与正则自动合并（整行匹配冲突组）。
- 输出区为交互式多行编辑器：直接键入、鼠标拖选/键盘选区、复制/剪切/粘贴、`Ctrl+A`、撤销/重做快照栈、`Enter` 换行、`Ctrl+Enter` 插入空行、`Ctrl+D` 删除行、`Backspace`/`Delete` 删除或合并行；保留源色条与 A/B/C/`m`/`?` 标记，冲突占位行只读（需采用 A/B/C 解决）；未解决冲突时禁止保存。
- 编码/行尾检测与保持（UTF-8/BOM、UTF-16、chardetng 回退、LF/CRLF/CR），二进制文件检测。
- 编码与行尾控制：每个输入窗格头可下拉选择编码（自动检测 / 常见编码列表 / 输入标签，手动覆盖重新解码并保留原始字节，`F5` 重载保持覆盖）；输出栏可选输出编码（自动沿用 A / 来自 A/B/C / 指定编码）与行尾（自动 / LF / CRLF / CR），立即作用于保存字节。
- 显示与导航：自动换行（跨 2/3 窗格同步行高，按 GPUI `LineWrapper` 排版并缓存）、行号开关、可拖动垂直/水平滚动条（滚轮/Shift+滚轮保留）；当前差异、首个/末个差异跳转与窗格键盘行导航。
- `--auto` 无头模式：无冲突时直接写出结果并退出 0，适合 `git mergetool`。

![三路合并（有冲突）](docs/screenshots/merge-conflict.png)

| 2 文件 diff | 3 文件 diff | 解决并保存后 |
|---|---|---|
| ![2 文件 diff](docs/screenshots/diff-2.png) | ![3 文件 diff](docs/screenshots/diff-3.png) | ![解决并保存](docs/screenshots/merge-resolved.png) |

## 构建

要求：Rust 1.85+（开发使用 1.100.1，edition 2024）、Windows 10/11（MSVC，需 Visual Studio Build Tools + CMake）；代码保持跨平台但 Linux/macOS 未实测。

```powershell
cargo build --release
# 产物: target\release\rdiff.exe
cargo test --workspace
```

首次构建需要编译 GPUI 相关 crate，耗时较长。

## 用法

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
| `-h, --help` / `-V, --version` | 帮助 / 版本 |

退出码：`0` 成功（合并已保存或纯 diff 查看）；`1` 取消/未保存/错误；`2` 命令行用法错误。

## Git 集成

`rdiff` 支持 Git 内置 kdiff3 工具模板的完整调用形态（选项与位置参数混排、`--L1/--L2/--L3`、`-o`、`--auto`、两文件无 base 合并）：

```powershell
# 把 C:/Tools/rdiff/rdiff.exe 换成实际路径
git config --global difftool.rdiff.cmd '"C:/Tools/rdiff/rdiff.exe" --L1 "$MERGED (A)" --L2 "$MERGED (B)" "$LOCAL" "$REMOTE"'
git config --global mergetool.rdiff.cmd '"C:/Tools/rdiff/rdiff.exe" --auto --L1 "$MERGED (Base)" --L2 "$MERGED (Local)" --L3 "$MERGED (Remote)" -o "$MERGED" "$BASE" "$LOCAL" "$REMOTE"'
git config --global mergetool.rdiff.trustExitCode true

git difftool --tool=rdiff
git mergetool --tool=rdiff
```

也可以直接复用/替换现有的 kdiff3 配置（`difftool.kdiff3.cmd` / `mergetool.kdiff3.cmd`）。无共同祖先的两文件合并由 Git 自动使用 `--L1/--L2 -o "$MERGED" "$LOCAL" "$REMOTE"` 形态。

`--auto` 语义与 KDiff3 一致：无未解决冲突时直接写输出、退出 0、不显示窗口；仍有冲突时打开界面，解决并保存后关闭窗口退出 0，取消/未保存退出 1。

## 界面与快捷键

- 顶部：标题栏（模式、输出路径、未保存标记）→ 命令栏（打开/粘贴/重载、保存/另存、合并视图、上一个/下一个/当前/首个/末个差异、选项…、显示空白字符、手动对齐、主题）→ 合并操作栏（冲突计数、当前组采用 A/B/C、全局选择、自动解决、全部设为冲突、自动前进、正则自动合并）。
- 可拖布局：输入区与输出区之间的水平分隔条、相邻输入窗格间的分隔条（并排时拖动宽度，上下时拖动高度）；「选项…」内可切换自动换行、显示行号、并排/上下、隐藏/显示各输入窗格（隐藏不影响合并输出与同步）以及「恢复默认布局」。
- 自动换行开启时，同一对齐行的高度取可见输入侧折行段数的最大值（输出区独立折行），滚动、点击命中、选中与导航均基于同一 `RowMetrics` 几何；横滚关闭并隐藏水平滚动条。
- 输入窗格：角色色点（A 中性 / B 蓝 / C 绿）、文件名、编码下拉（标注「自动/手动」）与行尾标签；左侧摘要列（差异/冲突/空白差异标记）、行号槽、对齐行、缺失行占位、字符级高亮。
- 右侧概览条：蓝色刻度 = 差异行，红色刻度 = 未解决冲突；带视口指示，点击跳转。
- 下方合并输出：左侧源色条 + 标记列（A/B/C 来源、`m` 手动编辑、`?` 冲突占位），点击/拖动放置光标与选择文本，同时同步当前组与输入窗格；头部提供输出编码与行尾下拉；输入行尾不一致时显示警告（如「输入行尾不一致：A=LF B=CRLF；当前按 LF 保存」）。
- 底部状态栏：当前行、冲突计数、输出编码与行尾。

| 快捷键 | 动作 |
|---|---|
| `F8` / `Shift+F8` | 下一个 / 上一个差异 |
| `F6` / `Shift+F6` | 下一个 / 上一个冲突（含已解决） |
| `F7` / `Shift+F7` | 下一个 / 上一个未解决冲突 |
| `Alt+1` / `Alt+2` / `Alt+3` | 当前组采用/取消 A / B / C（可组合按顺序拼接） |
| `F2` / `编辑 (F2)` | 聚焦输出编辑器并定位当前合并组（冲突占位只读） |
| 输出区聚焦：键入 / `Enter` / `Backspace` / `Delete` | 输入文本 / 拆分新行 / 向前删除或合并行 / 向后删除或合并行 |
| 输出区聚焦：方向键 / `Home` / `End`（+`Shift`） | 移动光标 / 扩展选区 |
| 输出区聚焦：`Ctrl+A` / `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | 全选 / 复制 / 剪切 / 粘贴（`Ctrl+C` 无选区时复制当前行） |
| 输出区聚焦：`Ctrl+Z` / `Ctrl+Shift+Z`（或 `Ctrl+Y`） | 撤销 / 重做（连续单行输入合并为一步） |
| 输出区聚焦：`Ctrl+Enter` / `Ctrl+D` | 在当前行下方插入空行 / 删除当前行 |
| `Ctrl+Shift+C` | 复制当前输出行 |
| `Ctrl+M` | 自动解决简单冲突（重置为自动合并结果） |
| `Ctrl+Space` / `Ctrl+Home` / `Ctrl+End` | 跳转到当前差异 / 首个差异 / 末个差异 |
| 输入区聚焦：`↑` `↓` `PgUp` `PgDn` `Home` `End` | 移动当前行并同步滚动与输出选中 |
| `Ctrl+S` / `Ctrl+Shift+S` | 保存 / 另存为 |
| `Esc` | 取消编辑/关闭弹层 |
| 单击 / `Shift`+单击 | 选中行 / 扩展行范围（用于手动对齐与全局查看） |
| 滚轮 / `Shift`+滚轮 | 垂直滚动 / 水平滚动 |

手动对齐：在输入窗格选择连续行范围（单击起点、`Shift`+单击终点，覆盖当前显示的所有输入侧），点击「添加手动对齐」。区间必须按行号递增且不重叠；重新计算会重置当前的手动选择与编辑。

正则自动合并：在合并操作栏输入整行匹配的正则（如 `\$Id: .* \$`），点击「应用正则」。冲突组首行在 A/B/C 存在侧均完整匹配时自动采用 C（两文件合并采用 B）；可在设置文件 `regex_on_merge_start` 打开合并开始时自动运行。

编码与行尾：输入编码选择会按原始字节重新解码并重算（存在手动合并修改时先确认）；可选「自动检测」恢复自动识别。输出编码/行尾选择影响状态栏显示与保存字节。若输入行尾不一致（样式不同或任一文件为混合行尾）且输出行尾仍为「自动」，点击保存会弹出确认（「按 X 保存 / 取消」），确认后按 A 的默认行尾（A 无行尾时取首个有行尾的输入）写出；显式选择行尾后不再提示。`--auto` 无头路径无法弹窗，直接按默认行尾写出。

## 配置

设置保存于 `%APPDATA%\rdiff\settings.json`（Windows）：

```json
{
  "theme": "system",
  "show_whitespace": false,
  "show_whitespace_chars": false,
  "highlight_whitespace_delta": false,
  "ignore_case": false,
  "ignore_numbers": false,
  "ignore_comments": false,
  "auto_advance": false,
  "auto_advance_delay_ms": 500,
  "white_space_2file_default": 0,
  "white_space_3file_default": 0,
  "regex_auto_merge": "",
  "regex_on_merge_start": false,
  "word_wrap": false,
  "show_line_numbers": true,
  "split_orientation": "side_by_side",
  "pane_hidden": [],
  "layout_output_ratio": 0.28,
  "layout_pane_ratios": [],
  "window_width": 0.0,
  "window_height": 0.0
}
```

- `show_whitespace_chars` 控制空格/Tab 可见字符；`highlight_whitespace_delta` 控制仅空白差异行的底色/摘要标记（旧的 `show_whitespace` 键读取时自动迁移）。
- `ignore_case` / `ignore_numbers` / `ignore_comments` 参与行匹配键；`ignore_comments` 按 C/C++ 词法剥离 `//` 与 `/* */`（跳过字符串与字符字面量）。
- `auto_advance_delay_ms` 范围 0–2000（0 = 立即跳转）；延迟期间任何导航/选择/编辑会取消跳转。
- `white_space_2file_default` / `white_space_3file_default`：0 关闭、1=A、2=B、3=C；合并开始时对未解决空白冲突应用（`--qall` 关闭）。
- 布局：`word_wrap` 自动换行、`show_line_numbers` 行号开关、`split_orientation`（`side_by_side` / `stacked`）、`pane_hidden`（A/B/C 隐藏标记）、`layout_output_ratio`（输出区高度占比 0.12–0.6，默认 0.28）、`layout_pane_ratios`（输入窗格相对宽/高比例，读取时归一化）、`window_width`/`window_height`（上次关闭时视口尺寸，0 使用默认 1320×880；最小 1000×640）。

## 限制（v1 未包含）

- 目录比较/合并、历史/日志自动合并、预处理命令（sed 等）、打印、KIO/远程访问、资源管理器集成。
- 二进制文件仅支持相同字节直接复制（`--auto`）或提示差异，不提供二进制 diff/合并。
- 界面文字为中文；`--L1/--L2/--L3` 别名照常显示。
- `ignore_comments` 为词法级注释剥离（不解析原始字符串字面量/预处理续行等极端 C 语法）。
- 编码列表基于 WHATWG `encoding_rs`：不支持 UTF-32；手动编码标签按 encoding_rs 接受的标签解析。
- Linux/macOS 未实测。

## 许可

MIT，见 [LICENSE](LICENSE)。核心算法为洁净室 Rust 实现，仅参考 KDiff3 0.9.98 的行为与交互，不包含 GPL 代码。
