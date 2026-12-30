# rdiff

**Rust + GPUI 的原生文件 diff / 三路 merge 工具**，核心行为与交互参考 KDiff3，CLI 兼容 `git difftool` / `git mergetool`。

- 单窗口、无标签页的现代中性工作台界面，配备原创「双栏对齐 + 合并桥」应用图标（标题栏、空态卡片、Windows exe/窗口/任务栏图标统一使用）：窄标题栏（品牌图标、模式徽章、路径摘要、未保存 pill、主题/设置图标）+ 分组图标命令栏 + 对齐输入窗格（2 栏 diff / 3 栏 Base·Local·Remote，可并排/上下、可调宽度、可逐窗格隐藏）+ 右侧概览条 + 下方可调高度的合并输出编辑器；合并模式显示上下文操作条；低频操作收进「更多」菜单；分栏比例与窗口尺寸持久化，最小 1000×640 不裁切。
- 行级对齐 + 行内字符级高亮、缺失行占位、空白显示/忽略、输入摘要列、空白差异高亮、概览跳转。
- 语法高亮：内置 `syntect` + `two-face`（约 200 种语言，纯 Rust 正则后端），按扩展名/特殊文件名/shebang 自动识别 Rust、C/C++、C#、Java、JS/JSX/TS/TSX、Python、Go、Ruby、PHP、SQL、Shell、HTML/CSS、JSON、YAML、TOML、XML、Markdown、Lua、Kotlin、Swift、Zig、Proto、GraphQL、Makefile、Dockerfile、CMake 等；输入窗格与合并输出均按亮/暗主题语义色板着色，并保留 fine diff 背景、当前行/选区/查找/折行/可见空白叠加；窗格头语言图标菜单可搜索并切换自动检测、纯文本或手动语言（当前会话有效），触发按钮同时显示当前语言图标与语言名，列表每项显示品牌图标或字母徽标与语言名；大文档后台计算、按语言/内容缓存并在输出编辑后去抖刷新；选项与设置可开关（`SyntaxHighlight`）；HTML 导出同步包含语法着色。
- 三路自动合并与冲突分类（KDiff3 的 14 种结果类别）：逐组采用 A/B/C（可多选按顺序拼接）、全局选择、自动解决、全部设为冲突、可延迟的自动前进。
- 选项弹层：忽略大小写 / 数字 / C/C++ 注释（重算对齐）、显示空白字符、高亮空白差异；空白冲突可按设置默认采用 A/B/C（`--qall` 关闭）。
- 重算安全保护：手动选择/编辑后，任何会重置结果的操作先弹确认（继续/取消）。
- 手动对齐行（修正自动对齐歧义）与正则自动合并（整行匹配冲突组）。
- 输出区为交互式多行编辑器：直接键入、鼠标拖选/键盘选区、复制/剪切/粘贴、`Ctrl+A`、撤销/重做快照栈、`Enter` 换行、`Ctrl+Enter` 插入空行、`Ctrl+D` 删除行、`Backspace`/`Delete` 删除或合并行；保留源色条与 A/B/C/`m`/`?` 标记，冲突占位行只读（需采用 A/B/C 解决）；未解决冲突时禁止保存。
- 编码/行尾检测与保持（UTF-8/BOM、UTF-16、chardetng 回退、LF/CRLF/CR），二进制文件检测。
- 编码与行尾控制：每个输入窗格头可下拉选择编码（自动检测 / 常见编码列表 / 输入标签，手动覆盖重新解码并保留原始字节，`F5` 重载保持覆盖）；输出栏可选输出编码（自动沿用 A / 来自 A/B/C / 指定编码）与行尾（自动 / LF / CRLF / CR），立即作用于保存字节。
- 显示与导航：自动换行（跨 2/3 窗格同步行高，按 GPUI `LineWrapper` 排版并缓存）、行号开关、可拖动垂直/水平滚动条（滚轮/Shift+滚轮保留）；差异跳转按连续差异块（hunk）进行（合并模式尊重拆分/合并差异组），当前差异、首个/末个差异跳转与窗格键盘行导航。
- 差异语义色：新增（绿）、减少（红）、更改（蓝）、移动（紫）、空白差异（琥珀）用主题匹配的低透明度背景区分，摘要条与差异下拉图例同步；未解决冲突保持危险红优先。
- 视图过滤：命令栏「视图」弹出层可切换「全部内容 / 仅差异」、调节仅差异模式的上下文行数（默认 3，范围 0–50）和「忽略次要差异」（空白及已启用忽略选项下的差异；未解决冲突永不忽略）；仅差异模式下导航、查找与复制只作用于可见行，行号仍显示原文件行号。
- 查找：`Ctrl+F` 查找条（区分大小写、命中计数、上一个/下一个），`F3`/`Shift+F3` 跨输入与输出循环跳转并字符级高亮匹配；跳过未解决冲突占位行，关闭查找清除高亮。
- Diff 段落与保护：拆分/合并差异组（Split/Join Diff），合并多个组为一个未解决冲突占位；会丢失手动选择/编辑的操作先弹确认；覆盖保存既有输出前按设置生成 `<输出>.orig` 备份；可选自动复制选区到剪贴板。
- 概览与统计：概览条支持 标准 / A↔B / A↔C / B↔C 模式（刻度定位与自动换行行高一致）；统计弹层显示各输入行数/字节/编码/行尾、两两相等性、二进制状态与冲突计数。
- 导出对照 HTML：`Ctrl+P` 或状态栏「导出 HTML」生成自包含 HTML（2 栏 / 3 栏 / 合并含输出列，含语法着色、细粒度、差异与冲突样式及 HTML 转义），用默认浏览器打开供打印或存 PDF。
- 设置面板与定制：`Ctrl+,` 或「设置…」打开分页设置（外观/编辑/差异与合并/快捷键/最近与重置）；可改主题、字体族/字号、语法高亮开关、自定义 A/B/C/冲突/差异背景/当前组/空白高亮颜色、Tab 宽度与空格/自动缩进、diff/merge 选项、正则、备份、自动复制、界面语言（中文/English，立即切换）与最近文件；快捷键可点击捕获重绑（重启生效）；支持恢复默认设置与重置窗口/分栏。
- CLI 配置覆盖：`--cs Key=Value`（可重复）、`--config <file>`、`--confighelp` 与可配置的 `ignorable_cmdline_options`，优先级为 默认 < 设置/`--config` 文件 < `--cs`。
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

Windows 产物使用 GUI 子系统：双击或从启动器打开不会弹出控制台窗口；在 `cmd`/PowerShell/Git Bash 中执行 `rdiff --help`、`--confighelp`、`--auto` 等 CLI 用法时，若标准输出未重定向会自动附着到父控制台（重定向/管道输出保持原样）。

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
| `--cs <键=值>` | 临时覆盖配置（可重复，键名见 `--confighelp`） |
| `--config <文件>` | 本次运行改用指定 JSON 设置文件 |
| `--confighelp` | 列出配置键、当前值与说明后退出 0 |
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

## 配置覆盖（`--cs` / `--config` / `--confighelp`）

```powershell
# 临时用 C 方的空白解决三路空白冲突，再走无头保存
rdiff --cs WhiteSpace3FileMergeDefault=C --auto -o out.txt base.txt local.txt remote.txt
# 本次改用指定 JSON 设置文件，可叠加多个 --cs（后者覆盖前者与设置文件）
rdiff --config my-rdiff.json --cs IgnoreCase=true --cs Language=English a.txt b.txt
# 列出全部键、当前值与说明后退出
rdiff --confighelp
```

- 优先级：默认值 < 设置文件（或 `--config` 指定文件）< `--cs`。
- 支持的键：`Theme`、`ShowWhitespace`、`HighlightWhitespaceDelta`、`ShowLineNumbers`、`WordWrap`、`SyntaxHighlight`、`IgnoreCase`、`IgnoreNumbers`、`IgnoreComments`、`AutoAdvance`、`AutoAdvanceDelay`（0–2000 ms）、`WhiteSpace2FileMergeDefault` / `WhiteSpace3FileMergeDefault`（`0`/`off`、`1`/`A`、`2`/`B`、`3`/`C`）、`AutoMergeRegExp`、`RunRegExpAutoMergeOnMergeStart`、`CreateBakFiles`、`AutoCopySelection`、`Language`（`zh-CN`/`en`）、`TabSize`（1–16）、`ReplaceTabs`、`AutoIndentation`、`FontFamily`、`FontSize`（8–18 px）、`IgnorableCmdlineOptions`。
- 布尔值接受 `true/false`、`1/0`、`yes/no`、`on/off`；未知键或非法值 stderr 报错并退出 2；`--config` 文件缺失或不是有效 JSON 退出 2。
- `ignorable_cmdline_options`（默认 `-u;-query;-html;-abort`）列出允许忽略的未知参数（分号分隔）；未列入的未知选项仍退出 2。

## 界面与快捷键

- 顶部：标题栏（品牌图标、`DIFF/MERGE/BIN` 模式徽章、输入或输出路径摘要、未保存 pill、主题切换与设置图标按钮）→ 命令栏（打开/保存带图标与文字；粘贴/重载/上一差异/下一差异/查找/显示空白/选项/更多为带 tooltip 的图标按钮；合并视图为图标+文字切换按钮；差异计数下拉 `当前/总数 ▾` 收纳首个/当前/末个差异；「更多」菜单收纳另存为与手动对齐添加/清除）→ 合并上下文条（未解决/已解决/空白冲突 pill、未解决冲突上一/下一个导航按钮、当前组采用 A/B/C、全局选择、自动解决、拆分/合并差异、全部设为冲突、自动前进、带正则图标的输入框与应用按钮；窄宽度自动换行）。
- 可拖布局：输入区与输出区之间的水平分隔条、相邻输入窗格间的分隔条（并排时拖动宽度，上下时拖动高度）；分隔槽命中区 8px，鼠标悬浮时线体以主色加粗高亮并显示左右/上下 resize 光标，拖拽期间保持活动高亮与 resize 光标；「选项…」内可切换自动换行、显示行号、并排/上下、隐藏/显示各输入窗格（隐藏不影响合并输出与同步）、概览模式、保存备份与自动复制开关，以及「恢复默认布局」。
- 自动换行开启时，同一对齐行的高度取可见输入侧折行段数的最大值（输出区独立折行），滚动、点击命中、选中与导航均基于同一 `RowMetrics` 几何；横滚关闭并隐藏水平滚动条。
- 输入窗格：角色徽章（A 中性 / B 蓝 / C 绿）、文件名、语言图标菜单（触发按钮同时显示当前语言图标与语言名；tooltip 显示「语法: 自动 (Rust)」/ 手动语言 / 纯文本；菜单内含搜索、自动检测、纯文本与全部内置语言，每项带品牌图标或字母徽标）、编码 chip 下拉（标注「自动/手动」，带展开箭头）与行尾 pill、图标化的「更换」「清空」按钮（tooltip）；左侧摘要列（差异/冲突/空白差异标记）、行号槽、对齐行、缺失行占位、字符级高亮；支持在窗格内按住左键拖动选中任意文本（同一窗格内跨行、自动换行与横向滚动下生效，跳过缺失行），`Ctrl+C` 复制选中纯文本（不含 `A:`/`B:` 标签）；合并模式下当前可选合并组旁显示行内冲突操作条（上一/下一个未解决冲突 + 直接采用 A/B/C），操作条贴近最近点击位置并放在该组上方或下方、不遮挡当前冲突块行（无空间时隐藏，仍可用合并条/输出头按钮），两文件合并只显示 A/B。
- 右侧概览条：蓝色刻度 = 差异行，红色刻度 = 未解决冲突（按选项中的概览模式计算）；带视口指示，点击跳转，刻度与视口按 `RowMetrics` 变高几何定位。
- 下方合并输出：左侧源色条 + 标记列（A/B/C 来源、`m` 手动编辑、`?` 冲突占位），点击/拖动放置光标与选择文本，同时同步当前组与输入窗格；头部提供输出语言图标菜单（默认输出文件名优先，其次首个非纯文本输入语言）、输出编码/行尾 chip 下拉、冲突计数 pill、未解决冲突上一/下一个导航按钮与图标化编辑/复制行按钮；输出聚焦时当前合并组旁同样显示贴近点击位置、避开当前冲突块的行内冲突操作条；输入行尾不一致时显示警告 pill（如「输入行尾不一致：A=LF B=CRLF；当前按 LF 保存」）。
- 底部状态栏：模式 pill、当前行、差异/冲突计数与编码/行尾 chips，以及带 tooltip 的「导出 HTML」「统计」图标按钮。
- 弹层与 toast：打开文件、选项、全局选择、确认、统计、设置均使用统一对话框外壳（图标标题、右上关闭 X、分区正文、右对齐底部操作）；选项与设置中的开关使用 Switch 控件，危险操作按钮使用 danger 样式；消息 toast 为带图标的圆角卡片。图标来自内置 Lucide 图标集（无新增依赖）。

| 快捷键 | 动作 |
|---|---|
| `F8` / `Shift+F8` | 下一个 / 上一个差异 |
| `F6` / `Shift+F6` | 下一个 / 上一个冲突（含已解决） |
| `F7` / `Shift+F7` | 下一个 / 上一个未解决冲突 |
| `Alt+1` / `Alt+2` / `Alt+3` | 当前组采用/取消 A / B / C（可组合按顺序拼接；也可点击当前冲突行旁的行内 A/B/C 按钮或用合并条/输出头按钮） |
| `F2` / `编辑 (F2)` | 聚焦输出编辑器并定位当前合并组（冲突占位只读） |
| 输出区聚焦：键入 / `Enter` / `Backspace` / `Delete` | 输入文本 / 拆分新行 / 向前删除或合并行 / 向后删除或合并行 |
| 输出区聚焦：方向键 / `Home` / `End`（+`Shift`） | 移动光标 / 扩展选区 |
| 输出区聚焦：`Ctrl+A` / `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | 全选 / 复制 / 剪切 / 粘贴（`Ctrl+C` 无选区时复制当前行） |
| 输出区聚焦：`Ctrl+Z` / `Ctrl+Shift+Z`（或 `Ctrl+Y`） | 撤销 / 重做（连续单行输入合并为一步） |
| 输出区聚焦：`Ctrl+Enter` / `Ctrl+D` | 在当前行下方插入空行 / 删除当前行 |
| `Ctrl+Shift+C` | 复制当前输出行 |
| `Ctrl+M` | 自动解决简单冲突（重置为自动合并结果） |
| `Ctrl+Space` / `Ctrl+Home` / `Ctrl+End` | 跳转到当前差异 / 首个差异 / 末个差异 |
| `Ctrl+F` | 打开查找条（输入框内回车 / `F3` / `Shift+F3` 下一个/上一个） |
| `F3` / `Shift+F3` | 下一个 / 上一个查找命中（查找条打开时） |
| `Ctrl+P` | 导出对照 HTML 并在默认浏览器打开 |
| `Ctrl+,` | 打开设置面板（快捷键可在设置面板中重绑，重启后生效） |
| 输入区聚焦：`↑` `↓` `PgUp` `PgDn` `Home` `End` | 移动当前行并同步滚动与输出选中 |
| 输入窗格：按住左键拖动 | 按字符选择文本（可跨行；单击/`Shift`+单击仍为整行选择） |
| 输入窗格聚焦：`Ctrl+C` | 复制选中文本为纯文本（无文本选区时复制活动窗格行选区或当前行） |
| `Ctrl+S` / `Ctrl+Shift+S` | 保存 / 另存为 |
| `Esc` | 取消编辑/关闭弹层 |
| 单击 / `Shift`+单击 | 选中行 / 扩展行范围（用于手动对齐与全局查看；拖动则改为文本选择；合并模式点击冲突行显示行内采用 A/B/C 操作条） |
| 滚轮 / `Shift`+滚轮 | 垂直滚动 / 水平滚动 |

冲突快捷操作：合并模式下点击冲突行或输出冲突占位行会选中当前合并组，并在聚焦窗格、最近点击位置附近显示行内操作条（水平贴近点击点，垂直放在当前冲突块上方或下方且不遮挡块内容；块占满视口时隐藏），可直接采用 A/B/C（两文件合并仅 A/B）或点击上一/下一个未解决冲突；合并上下文条的「未解决冲突」计数旁与输出头部计数旁也提供同样的上一/下一个按钮，效果与 `F7`/`Shift+F7`、`Alt+1/2/3` 等同。

手动对齐：在输入窗格选择连续行范围（单击起点、`Shift`+单击终点，覆盖当前显示的所有输入侧），点击命令栏「⋮」更多菜单中的「添加手动对齐」（未选中行时禁用）。区间必须按行号递增且不重叠；重新计算会重置当前的手动选择与编辑。

正则自动合并：在合并操作栏输入整行匹配的正则（如 `\$Id: .* \$`），点击「应用正则」。冲突组首行在 A/B/C 存在侧均完整匹配时自动采用 C（两文件合并采用 B）；可在设置文件 `regex_on_merge_start` 打开合并开始时自动运行。

编码与行尾：输入编码选择会按原始字节重新解码并重算（存在手动合并修改时先确认）；可选「自动检测」恢复自动识别。输出编码/行尾选择影响状态栏显示与保存字节。若输入行尾不一致（样式不同或任一文件为混合行尾）且输出行尾仍为「自动」，点击保存会弹出确认（「按 X 保存 / 取消」），确认后按 A 的默认行尾（A 无行尾时取首个有行尾的输入）写出；显式选择行尾后不再提示。`--auto` 无头路径无法弹窗，直接按默认行尾写出。

查找：`Ctrl+F` 打开查找条；匹配输入 A/B/C 的当前显示行与合并输出（跳过未解决冲突占位），每个命中以字符范围高亮。输入框内回车/`F3` 跳下一个，`Shift+Enter`/`Shift+F3` 跳上一个；`Aa` 切换区分大小写；命中计数显示 `当前/总数`；跨文件末尾循环。关闭查找条清除全部高亮。

拆分/合并差异（Split/Join Diff）：在输入窗格选中一行或多行后，点击合并操作栏「拆分差异」，在选区首行之前和末行之后切开所在合并组（保持输出内容与手动编辑）；选中跨多个合并组的行范围后点击「合并差异」，这些组合并为一个未解决冲突组并生成占位行。两者都会标记未保存并参与统一确认与保存门禁。

保存备份与自动复制：`create_backup_files` 默认 `true`；覆盖已存在的输出文件前先复制为 `<输出路径>.orig`（已有 `.orig` 则覆盖），备份失败则中止保存且不改动目标文件；新建文件不生成备份；`--auto` 无头写出（含二进制相等复制）遵循同一规则。`auto_copy_selection` 默认 `false`；开启后输入窗格行选区变化时把各存在侧文本按 `A:`/`B:`/`C:` 标签与空行分隔复制到剪贴板（例如 `A:\na0\n\nB:\nb0`），输出编辑器选区变化时复制选中的纯文本；仅在选区变化时写入。

概览与统计：选项弹层可切换概览模式（标准 / A↔B / A↔C / B↔C）；统计弹层显示每个输入的行数、字节数、编码、行尾、两两相同/不同状态（二进制按原始字节）与对齐行差异数，合并会话额外显示冲突组、已解决/未解决与空白冲突计数。

导出 HTML：`Ctrl+P` 或状态栏「导出 HTML」图标按钮（tooltip 显示快捷键）把当前对照写入系统临时目录的 `rdiff-diff-<pid>-<时间戳>.html`，再用系统默认浏览器打开；HTML 为自包含表格，文本经过转义，包含输入角色列、行号、细粒度/行级/冲突/空白样式，合并会话附带带来源/`m`/`?` 标记的输出列，供浏览器打印或另存 PDF。

设置面板：`Ctrl+,`、标题栏设置图标或 `--cs`/设置文件打开的分页设置包含：
- 外观：主题（跟随系统/亮/暗）、界面语言（中文/English，切换立即生效）、字体族与字号（8–18 px，传入输入窗格、输出编辑器与折行缓存键）、7 个自定义颜色（`side_a`/`side_b`/`side_c`/`diff_bg`/`conflict_bg`/`current_bg`/`ws_delta_bg`，格式 `#RRGGBB` 或 `#RRGGBBAA`，留空恢复主题默认；亮/暗主题下覆盖均即时生效；设置页以圆角色块 + hex 输入展示）。
- 编辑：自动换行、行号、显示空白字符、高亮空白差异、输入窗格方向与 A/B/C 显示开关、Tab 宽度（1–16）、Tab 插入空格、自动缩进、自动复制选区、`.orig` 备份。
- 差异与合并：忽略大小写/数字/C/C++ 注释、自动前进与延迟（±50 ms）、两文件/三路空白冲突默认来源、正则自动合并表达式与合并开始时运行开关。
- 快捷键：列出全部可重绑的全局动作与当前按键（显示为 `Ctrl+S` 等易读格式）；点击按键按钮后按下新组合即可捕获（Esc 取消），可单项恢复默认；修改写入设置并在重启 rdiff 后生效。输出编辑器内的编辑快捷键保持固定。
- 最近与重置：查看最近输入/输出并可分别或全部清除；「恢复默认设置」（保留最近列表与配置文件路径）与「重置窗口与分栏」。
- 字体族、字号存入 wrap 缓存键，修改后立即重新折行；自定义颜色通过 `Palette` 覆盖并同时适用于亮/暗主题。

## 配置

设置保存于 `%APPDATA%\rdiff\settings.json`（Windows）：

```json
{
  "theme": "system",
  "show_whitespace": false,
  "show_whitespace_chars": false,
  "highlight_whitespace_delta": false,
  "show_only_differences": false,
  "context_lines": 3,
  "ignore_minor_differences": false,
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
  "window_height": 0.0,
  "create_backup_files": true,
  "auto_copy_selection": false,
  "font_family": "",
  "font_size": 13.0,
  "tab_size": 4,
  "replace_tabs": true,
  "auto_indentation": true,
  "language": "zh-CN",
  "shortcuts": {},
  "custom_colors": {},
  "ignorable_cmdline_options": "-u;-query;-html;-abort"
}
```

- `show_whitespace_chars` 控制空格/Tab 可见字符；`highlight_whitespace_delta` 控制仅空白差异行的底色/摘要标记（旧的 `show_whitespace` 键读取时自动迁移）。
- 视图过滤：`show_only_differences` 切换仅差异显示，`context_lines` 为仅差异模式上下文行数（0–50，默认 3），`ignore_minor_differences` 将空白及当前忽略选项产生的次要差异视为未更改；对应 CLI 键 `ShowOnlyDifferences` / `ContextLines` / `IgnoreMinorDifferences`。
- `ignore_case` / `ignore_numbers` / `ignore_comments` 参与行匹配键；`ignore_comments` 按 C/C++ 词法剥离 `//` 与 `/* */`（跳过字符串与字符字面量）。
- `auto_advance_delay_ms` 范围 0–2000（0 = 立即跳转）；延迟期间任何导航/选择/编辑会取消跳转。
- `white_space_2file_default` / `white_space_3file_default`：0 关闭、1=A、2=B、3=C；合并开始时对未解决空白冲突应用（`--qall` 关闭）。
- 布局：`word_wrap` 自动换行、`show_line_numbers` 行号开关、`split_orientation`（`side_by_side` / `stacked`）、`pane_hidden`（A/B/C 隐藏标记）、`layout_output_ratio`（输出区高度占比 0.12–0.6，默认 0.28）、`layout_pane_ratios`（输入窗格相对宽/高比例，读取时归一化）、`window_width`/`window_height`（上次关闭时视口尺寸，0 使用默认 1320×880；最小 1000×640）。
- `create_backup_files` 控制覆盖保存前的 `.orig` 备份（默认 `true`）；`auto_copy_selection` 控制选区自动复制（默认 `false`）。
- `font_family`（空=主题等宽字体）/ `font_size`（8–18）/ `tab_size`（1–16）/ `replace_tabs` / `auto_indentation`：字体与输出编辑器 Tab/缩进行为；字号/字体族变化会使折行缓存失效并即时重排。
- `language`：`zh-CN`（默认）或 `en`；设置面板切换立即生效；`rust-i18n` 词典位于 `crates/rdiff/locales/{zh-CN,en}.yml`（中文源文案作为回退键，英文词典覆盖全部界面文案）。
- `custom_colors`：颜色键到 `#RRGGBB`/`#RRGGBBAA` 的映射（`side_a`/`side_b`/`side_c`/`diff_bg`/`conflict_bg`/`current_bg`/`ws_delta_bg`）；无效值忽略，留空恢复主题默认。
- `shortcuts`：动作 id 到按键字符串的覆盖（如 `{"save":"ctrl-alt-s"}`）；可用动作 id 由设置面板快捷键页列出（`save`、`save_as`、`open`、`reload`、`paste_input`、`next_delta`、`prev_delta`、`next_conflict`、`prev_conflict`、`next_unsolved`、`prev_unsolved`、`choose_a`/`b`/`c`、`edit_line`、`copy_line`、`auto_solve`、`cancel`、`current_delta`、`first_delta`、`last_delta`、`open_find`、`find_next`、`find_prev`、`print_html`、`open_settings`）；启动时在 `Rdiff` 上下文用 `cx.bind_keys` 生成绑定，不调用 `clear_key_bindings`。
- `ignorable_cmdline_options`：默认 `-u;-query;-html;-abort`；分号分隔的未知 CLI 参数被忽略。
- 设置面板「恢复默认设置」会重置所有偏好字段，但保留 `recent_inputs`/`recent_outputs` 与当前配置文件路径（最近列表可在同页单独清除）。

## 限制（v1 未包含）

- 目录比较/合并、历史/日志自动合并、预处理命令（sed 等）、KIO/远程访问、资源管理器集成。
- 无原生打印对话框：`Ctrl+P`/「导出 HTML」生成临时 HTML 并由默认浏览器打开打印/存 PDF；物理打印未自动化验证。
- 二进制文件仅支持相同字节直接复制（`--auto`）或提示差异，不提供二进制 diff/合并。
- 界面支持中文（默认）/English（设置面板或 `--cs Language=en` 切换）；`--help` 和部分底层 I/O/正则错误文案保持中文。
- `ignore_comments` 为词法级注释剥离（不解析原始字符串字面量/预处理续行等极端 C 语法）。
- 编码列表基于 WHATWG `encoding_rs`：不支持 UTF-32；手动编码标签按 encoding_rs 接受的标签解析。
- Linux/macOS 未实测。

## 许可

MIT，见 [LICENSE](LICENSE)。核心算法为洁净室 Rust 实现，仅参考 KDiff3 0.9.98 的行为与交互，不包含 GPL 代码。
