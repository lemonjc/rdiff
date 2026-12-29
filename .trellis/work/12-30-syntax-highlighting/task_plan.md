# rdiff 语法高亮功能计划

## 当前状态与下一步

- **状态**：已完成（代码提交 `43028b65ad`；验证与截图证据见 [progress.md](progress.md)）。阶段 1–3、R1–R6 全部完成，文档与真实窗口验收已记录。
- **目标**：为输入窗格（A/B/C）与合并输出编辑器增加常见语言语法高亮；自动识别为主、支持手动覆盖语言；主题匹配的亮/暗语义色板；导出的 HTML 同步包含语法着色。
- **已定决策**：用户确认三项取舍——`auto-manual`（自动识别 + 每窗格手动选择）、`include`（HTML 导出包含语法高亮）、`theme-matched`（内置亮/暗语义色板，不新增语法颜色设置项）。技术路线采用 `syntect 5.3 + two-face`，不采用 tree-sitter。
- **首个可用入口**：打开任意已有语法支持的源文件（例如 `.rs`、`.py`、`.ts`、`.c`），输入窗格立即按语言着色；合并输出编辑器与 HTML 导出使用同一语义色板。

## 已确认决策与边界

| 编号 | 决策 | 说明 |
| --- | --- | --- |
| D1 | `syntect 5.3.0` + `two-face`（约 200 种语言） | 与 `gpui-component 0.13.0` 自带的轻量高亮方案一致（其 syntect 后端使用 `two_face::syntax::extra_newlines()` + `ParseState` + TextMate scope 语义映射）。依赖使用 pure-Rust 正则（`regex-fancy`），不引入 Oniguruma C 依赖。相比 tree-sitter 少几十个语法 crate 与维护成本，覆盖常见语言足够；多行注释/字符串通过 `ParseState` 逐行延续状态。 |
| D2 | 自动识别 + 手动覆盖 | 自动：文件路径扩展名/文件名 → 首行 shebang；无法识别为纯文本。手动：输入窗格头与输出窗格头的紧凑语言图标菜单（搜索、列出全部支持语言）覆盖；选择“自动检测”恢复自动，“纯文本”关闭该窗格高亮。覆盖仅当前会话保存，不写入设置。 |
| D3 | 高亮位置 | 输入 A/B/C 窗格与合并输出编辑器；未解决冲突占位、缺失行、二进制/占位提示保持现有颜色；不改变对齐/合并/保存逻辑。 |
| D4 | 主题匹配语义色板 | 亮/暗两套内置色板，语义类别约 12 类：注释、关键字、字符串、数字、类型、函数、常量、标签、属性、运算符/标点、invalid 等；与现有 `Palette` 差异底色、当前行、选区、查找高亮协调；不新增“语法颜色”设置项。 |
| D5 | HTML 导出包含语法高亮 | 导出报告使用固定浅色主题 CSS（当前报告本身为浅色），语法颜色采用同一浅色语义色板；`fine` 差异底色与语法前景色可叠加；输出列同样高亮。 |
| D6 | 可关闭开关 | `Settings` 新增 `syntax_highlight: bool`（默认 `true`），在“选项”弹层与“设置 › 编辑”提供开关；支持 `--cs SyntaxHighlight=false/true` 与 `--confighelp`；持久化、恢复默认。语言覆盖不持久化。 |
| D7 | 性能与响应 | 语法 spans 按（文本内容/文档版本 + 语言）缓存；绘制帧只读取缓存，不重新解析。小文档可同步计算；大文档（以及输出编辑后的重算）放后台并按 generation/version 丢弃过期结果；输出编辑合并短延迟重算；主题切换只替换色板不重新解析。 |
| D8 | 非目标 | 语义重构/诊断/折叠、tree-sitter 级 AST、用户自定义语法文件、语法主题包、语言特定缩进；不改 diff/merge 核心与现有快捷键。 |

## 项目证据（路线依据）

- [paint.rs](../../../crates/rdiff/src/ui/paint.rs) 全部自定义 canvas 绘制：`build_runs`（约 237–284 行）目前只支持单一前景色 + fine diff 背景区间；输入绘制（约 843–980 行）与输出绘制（约 1423–1545 行）各自把 `highlight_ranges`/`find_ranges`/`wrapped_segments` 映射到折行段。高亮必须与这些区间叠加，而不是替换现有功能。
- `whitespace_display`（paint.rs:227）逐字符替换（空格→`·`、Tab→`→`，字符数保持不变），所以语法 span 使用**字符区间**可与可见空白显示、折行、查找、选区直接对齐；不能使用字节区间混用。
- [app.rs](../../../crates/rdiff/src/ui/app.rs)（约 460–475、1001–1050、2210–2230 行）在会话加载/重算/编辑时构建 `InputModel`/`OutputModel`；当前没有后台高亮任务，没有语言字段；已有 `background_executor` + `cx.spawn` 模式（约 2020–2035 行）可复用。
- [session.rs](../../../crates/rdiff/src/session.rs) 保存输入槽、输出路径、输出编码/行尾等会话状态，是语言覆盖的合适位置（运行时状态，不写 settings）。
- [export.rs](../../../crates/rdiff/src/export.rs) 的 `render_html_for` 生成浅色自包含 HTML；`highlight_html`（约 26–57 行）当前只包 `<span class="fine">`；CSS 在约 91–116 行。
- [settings.rs](../../../crates/rdiff/src/settings.rs) 与 [config.rs](../../../crates/rdiff/src/config.rs) 负责开关、持久化与 `--cs` 键映射；[locales/en.yml](../../../crates/rdiff/locales/en.yml) 的词典测试要求所有界面中文字面量都有英文翻译。
- 依赖调研：`gpui-component 0.13.0` 的 `src/highlighter/syntect_backend.rs` 使用静态 `two_face::syntax::extra_newlines()` + `syntect::parsing::ParseState/ScopeStack` + scope 前缀映射；其 Cargo 依赖为 `syntect 5.3.0`（`parsing`, `default-syntaxes`, `regex-fancy`，无默认特性）与 `two-face`（`syntect-fancy`）。本地已下载 `syntect 5.3.0`、`two-face 0.5.3`；许可证 MIT / MIT OR Apache-2.0。

## 结果与验收

| 请求 | 工作与可验证证据 | 当前状态 |
| --- | --- | --- |
| R1 · 常见语言识别与手动覆盖 | 自动检测覆盖常见扩展名/特殊文件名/shebang（Rust、C/C++、C#、Java、JS/TS/TSX、Python、Go、Ruby、PHP、SQL、Shell、HTML、CSS/SCSS、JSON、YAML、TOML、XML、Markdown、Lua、Kotlin、Swift、Zig、Proto、GraphQL、Makefile、Dockerfile、CMake 等）；未知/二进制→纯文本。窗格头语言图标菜单可搜索、显示当前/自动识别项、选中态清晰；选择立即重绘并用覆盖语言生成 spans；替换/清空输入槽清除对应覆盖；输出 auto 优先输出文件名，其次首个非纯文本输入语言。 | 已完成，见 [progress.md](progress.md) |
| R2 · 绘制叠加与多行正确性 | 输入三窗格 + 合并输出行显示语法前景色；fine diff 背景、当前行/冲突/差异底色、查找高亮、选区、折行、可见空白、水平滚动全部保留且可读；多行块注释/三引号字符串延续到后续行，关闭后恢复正常；未解决占位/缺失行/二进制保持原样式。 | 已完成，见 [progress.md](progress.md) |
| R3 · 主题、设置与开关 | 亮/暗主题立即切换语法色板且不重新解析；色板与现有自定义差异颜色协调；选项弹层与设置编辑页开关可即时关闭/开启；`--cs SyntaxHighlight=false`、配置持久化、恢复默认、中英文词典测试通过。 | 已完成，见 [progress.md](progress.md) |
| R4 · HTML 导出 | `Ctrl+P` / 导出文件生成的 HTML 含语法颜色 CSS class、转义保持正确（`<script>`/`&` 等不被注入）、输出列也高亮、`fine` 与语法颜色可叠加；现有两栏/三栏/合并/缺失行断言继续通过。 | 已完成，见 [progress.md](progress.md) |
| R5 · 性能与缓存 | 连续 `render_frame` 不重复解析；输入加载/语言变更只计算一次；输出编辑触发带版本的后台/去抖重算并丢弃过期结果；大文件或超长行不会阻塞滚动/输入；测试覆盖缓存复用与过期结果丢弃。 | 已完成，见 [progress.md](progress.md) |
| R6 · 回归与体验验收 | `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿；真实窗口（亮/暗、中/英、1000×640）截图确认颜色可读、无溢出/裁切；更新 README/architecture/progress。 | 已完成，见 [progress.md](progress.md) |

## 推荐实施路线

### 阶段 1 · 语法核心模块（无 GPUI 依赖）

1. 在 `crates/rdiff/Cargo.toml` 添加：
   - `syntect = { version = "5.3.0", default-features = false, features = ["parsing", "default-syntaxes", "regex-fancy"] }`
   - `two-face = { version = "0.5", default-features = false, features = ["syntect-fancy"] }`（或与 gpui-component 一致的 `0.4.5`；实现时用 `cargo tree` 确认无 `onig`/C 构建依赖）
2. 新增 `crates/rdiff/src/syntax.rs`：
   - `static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);`（惰性初始化，首次高亮完成反序列化）。
   - `pub enum SyntaxKind { Plain, Comment, Keyword, String, Number, Type, Function, Constant, Tag, Attribute, Operator, Invalid }`；`SyntaxSpan { start: usize, end: usize, kind: SyntaxKind }` 使用**字符索引**、非重叠、按行存储。
   - scope → 语义类别映射：参考 gpui-component 的“最内层可识别 scope 优先”策略，覆盖 `comment`、`keyword`、`string`、`constant.numeric`、`constant.language`、`entity.name.type`、`entity.name.function`、`entity.other.attribute-name`、`entity.name.tag`、`storage.type`、`support.type`、`variable`（可回退 Plain）、`keyword.operator`/`punctuation`、`invalid` 等常见前缀；未知回退 Plain（继承基础前景色）。
   - 语言解析：`detect_language(path, first_line) -> Option<LanguageRef>`；按 扩展名（小写）→ 特殊文件名/文件名 token → 首行 shebang 顺序；`resolve_language(override, path, text)`；`supported_languages()` 与大小写不敏感 `search_languages(query)`（返回用于菜单的显示名与稳定名称）；纯文本/null 语言不解析。
   - `highlight_lines(syntax_id, lines: &[String]) -> Vec<Vec<SyntaxSpan>>`：逐行 `ParseState` + `ScopeStack`，带回车/换行解析，字节操作偏移转字符索引；可选按行追加换行以正确处理行注释/块注释状态；保持空行、CRLF 文本、Unicode（中文/emoji）边界安全。
   - 能力：`is_valid_comment_continuation` 类行为由 ParseState 承担；不依赖 GPUI，便于 HTML 导出与单测复用。
3. 单测（`syntax::tests`）：常见扩展名/无扩展名/shebang 检测表；未知→None；scope 映射代表集；Rust 块注释、Python 三引号、C 字符串/转义跨行；Unicode 行字符偏移；语言列表搜索/规范化；`two_face` 语法集包含所有验收语言。

**阶段 1 验证**：`cargo test -p rdiff syntax::tests`；`cargo tree -p rdiff -i onig` 无结果；`cargo clippy` 无警告。

### 阶段 2 · 绘制、色板、缓存与开关

1. `ui/paint.rs`：
   - `Palette` 增加 `syntax: SyntaxPalette`（或 `syntax_colors: [Hsla; N]`）；新增 `SyntaxPalette::light()` / `dark()` 常量色板（见下），由现有 theme 明暗/亮暗分支选取；自定义 diff 颜色覆盖不影响语法色板。
   - 建议语义色（实现时确保对比度并在真实截图微调）：
     - 暗：注释 `#7f8c98`、关键字 `#c792ea`、字符串 `#a5d6a7`、数字 `#f78c6c`、类型 `#82aaff`、函数 `#82aaff`/`#7fdbca`、常量 `#ffcb6b`、标签 `#f07178`、属性 `#ffcb6b`、运算符/标点 `#89ddff`、invalid `#ff5370`
     - 亮：注释 `#6a737d`、关键字 `#a626a4`、字符串 `#22863a`、数字 `#b76e00`、类型 `#1a56db`、函数 `#005cc5`、常量 `#b76e00`、标签 `#d73a49`、属性 `#b76e00`、运算符/标点 `#0550ae`、invalid `#cf222e`
     - 仅使用当前主题色/自定义色之外的语法专用色；确保在 `a_bg/b_bg/c_bg/fine_bg/current_bg/selection_bg` 上可读（必要时略提高亮度/饱和度）。
   - `InputPaint`/`OutputPaint` 新增 `syntax_lines: Option<Rc<Vec<Vec<SyntaxSpan>>>>` 与 `syntax_palette: SyntaxPalette`。
   - 重构 `build_runs` 为支持多前景色区间的纯函数（例如 `build_styled_runs(display, syntax_spans, fine_ranges, base_fg, syntax_palette, fine_bg)`）：
     - 以字符区间合并边界：syntax 前景色 + fine diff 背景色必须同时保留；
     - 对折行段用 `base_char` 裁剪语法区间；对 `show_whitespace` 的 `whitespace_display` 保持字符数不变，映射后仍按字符位置着色；
     - 占位行/冲突占位/二进制不走语法（保留 danger/muted）；当前行、查找、选区背景继续由现有 quad 绘制在文字下方；
     - 合并相邻同色 `TextRun`，避免每个 token 生成冗余 run；大行不产生额外解析。
   - 输入与输出两个绘制分支全部接入（无换行/有换行、输入无折行/折行、输出无折行/折行、输出冲突/编辑行）；确保 `shape_line` 的 run 长度仍是 display 字节长度（非字符数）。
2. 缓存与语言解析（[app.rs](../../../crates/rdiff/src/ui/app.rs)）：
   - 新增 `SyntaxCache`（或 app 字段）：每个输入侧缓存 `{ language, source_version/fingerprint, spans: Arc<Vec<Vec<SyntaxSpan>>>, generation }`；输出缓存 `{ language, output_version, spans, generation }`；缓存键包含 text 版本与语言；主题变化不影响缓存。
   - 输入：在会话建立/替换/重载/编码切换/语言覆盖/设置重算后请求高亮；相同文本 + 语言直接复用；普通大小同步计算，大文档（实现时以约 256 KiB 文本阈值为界）用 `cx.background_spawn` + 结果回主线程；每次请求 generation 递增，过期结果丢弃不覆盖新结果。
   - 输出：`sync_models` 及每次输出编辑后推进 `output_version`；短延迟（约 120ms）后台重算整篇输出；计算期间保留旧 spans（避免闪烁），完成后匹配 generation 再替换；清空/切换会话清缓存；关闭 `syntax_highlight` 时忽略缓存直接绘制纯文本，开启时如无有效缓存重新计算。
   - 如果实现中后台计算导致无头测试不稳定，提供可注入/可等待方式（测试用小文档同步路径；后台路径用 generation 单测验证，不依赖睡眠）。
3. 设置与 UI 开关：
   - `Settings` 新增 `syntax_highlight: bool` 默认 `true`（`serde(default)` 已有）；`reset_defaults` 自动恢复；[config.rs](../../../crates/rdiff/src/config.rs) 增加 `"SyntaxHighlight"` 键（布尔、`--confighelp` 描述）、`--cs SyntaxHighlight=false` 覆盖率。
   - `Options` 弹层“布局与显示”与 `Settings › 编辑` 添加 Switch（id 建议 `opt-syntax-highlight-btn`、`settings-syntax-highlight-btn`），沿用 `style::setting_switch_row` / 选项行样式；切换后保存设置、刷新窗口；新中文文案同步 `locales/en.yml`。
   - 顶部或状态栏不加额外常驻按钮，保持现代界面简洁。

**阶段 2 验证**：
- 纯函数单测：`build_styled_runs`（语法+fine 同区间、折行段、可见空白、多字节 Unicode、空行）；缓存复用与 generation 丢弃测试。
- 无头 UI：默认开启时 `render_frame` 无 panic；选项/设置切换写盘并即时生效；输出编辑后缓存版本变化/结果刷新；`show_whitespace=true` 与 `word_wrap=true` 下正常绘制。
- `cargo fmt --check`、clippy `-D warnings`、`cargo test --workspace`。

### 阶段 3 · 手动语言选择、HTML 导出与文档/真实窗口验证

1. 会话语言覆盖（[session.rs](../../../crates/rdiff/src/session.rs)）：
   - `Session` 新增 `language_overrides: [Option<String>; 3]`、`output_language_override: Option<String>`（默认 None；不序列化到 settings）；辅助方法 `input_language(side)`（overrides 优先，否则按输入路径/shebang 自动，否则输出 fallback）、`output_language()`（输出 override > 输出路径自动 > 首个非纯文本输入语言）；`clear`/替换输入槽清除对应 override；reload/编码切换/重算保留。
2. 语言菜单（[app.rs](../../../crates/rdiff/src/ui/app.rs)）：
   - `Picker` 增加 `LanguageInput(usize)` / `LanguageOutput`；`render_pane_header`（三个输入窗格）与 `render_output_header` 添加紧凑图标按钮（建议 `pane-language-{side}`、`output-language-btn`，使用 Lucide `Languages` 图标，`style::icon_button`；tooltip 显示 “语法: 自动 (Rust)” / “语法: Rust” / “语法: 纯文本”）。宽度不小于 1000px 时保持文件名可读；必要时将按钮做成 24px 或与现有编码 chip 紧凑排列。
   - Popover 内容：顶部“自动检测（检测到 Rust）”与“纯文本”两项，下面带搜索框（`Input` + Search 图标，打开时清空过滤词）和可滚动语言列表（按显示名排序，过滤大小写不敏感）；当前选中项使用 `choice_button` 选中态；项点击后设置 override（auto 则清除）并关闭 Popover、恢复焦点；Esc/外点关闭；所有 id 唯一，测试可点击。
   - 语言列表来源 `syntax::supported_languages()`（仅列出 two-face 语法集可用语言，去除 Plain Text/重复），常见语言优先或全量排序，搜索结果为空显示提示；筛选词只在 UI 状态存在，不保存。
   - 添加语言按钮后仍需保持 1000×640 布局、英文界面和暗/亮主题的可用性。
3. HTML 导出（[export.rs](../../../crates/rdiff/src/export.rs)）：
   - `render_html_for` 使用 Session 的语言覆盖与自动检测（或增加带 overrides 的渲染函数，保留现有测试签名）；对每条输入行与输出行调用 `syntax::highlight_lines`（小文档同步；导出一次性任务可接受）。
   - `highlight_html` 支持同时传入 fine ranges 与 syntax spans：按字符边界切分，输出如 `<span class="syn kw fine">…</span>` 或组合类；保证 HTML 转义（含引号）先于/不破坏 class；输出列使用输出语言并保留 marker/冲突/编辑样式。
   - 追加固定浅色语义 CSS（`.syn.comment`/`.kw`/`.str`/`.num`/`.type`/`.fn`/`.const`/`.tag`/`.attr`/`.op`/`.invalid` 等，颜色与 `SyntaxPalette::light()` 一致）；`.fine` 仅提供背景，颜色由语法类保留。
   - 测试：`syntax` class 出现与正确 kind、`<script>`/`&` 转义、fine+语法同时存在、输出行高亮、现有两栏/三栏/合并/缺失断言不回归。
4. 文档与验收：
   - 更新 README（功能列表、语言支持/手动切换、开关/`--cs SyntaxHighlight`、HTML 导出说明）、architecture（语法模块/缓存/绘制叠加）。
   - 主进度记录写入本任务目录 `progress.md`，包含构建/测试/截图证据和未验证项。
   - 真实窗口验证：亮/暗主题下打开 `.rs`/`.py`/合并输出（含多行注释/字符串）截图；1000×640 英文界面；打开语言菜单搜索并切换语言、切回自动、关闭语法高亮开关后确认立即变纯文本；导出 HTML 在浏览器打开确认语法色/差异底色。

## 关键风险与对策

- **字符/字节偏移混用**：现有 `highlight_ranges`、`find_ranges`、选区使用字符索引，而 `TextRun.len` 使用 display 字节长度。统一 span 为字符区间，构建 run 时再按 `display.char_indices()` 转字节；增加中文/emoji/可见空白/折行组合单测，禁止按字节直接切字符串。
- **前景色与 fine diff 背景冲突**：`TextRun` 同时携带 `color` 与 `background_color`，必须把语法颜色与 fine 背景合并到同一 run 或相邻 run；测试验证 fine 区间为语法 token 子集/超集/交叉三种情况。
- **多行状态缓存失效**：输出编辑后旧 spans 会短暂错误；用 generation + 文档版本双重校验，过期结果丢弃；输出清空/切换会话必须清空缓存避免颜色串行。
- **后台线程与静态 SyntaxSet**：`SyntaxSet` 需要 `Send + Sync`（`LazyLock` 共享）；后台任务只返回 `Vec<Vec<SyntaxSpan>>`，不传 GPUI 对象；若大文件首次 `extra_newlines()` 初始化耗时明显，保持惰性并在加载后后台触发，避免首帧阻塞。
- **长行/fancy-regex 性能**：超长行或压缩 JSON 可能生成大量 spans；合并相邻同色 span、限制/降级极长行（实现时记录实际耗时，保证滚动/输入不卡顿）；UI 测试确保绘制帧不触发重新解析。
- **语言菜单宽度与弹层层级**：在 1000×640 三栏英文下验证新增图标不截断文件名；Popover 参照现有编码选择器路径，测试点击/关闭/选中态；避免与标题栏 `WindowControlArea` 区域重叠。
- **词典与配置**：新界面文案（`自动检测`、`纯文本`、搜索占位/空结果、开关标签等）必须同时加入 `locales/en.yml`，否则 locale 覆盖测试失败；`SyntaxHighlight` 配置键加入 `config.rs` 列表与 `--confighelp`。
- **HTML 安全与兼容**：所有源码文本必须先 HTML 转义，syntax class 仅由固定枚举产生；不得破坏现有 `render_html` / `render_html_for` 公开签名与打印路径。

## 验证命令与停止条件

- 每阶段：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、对应模块测试。
- 最终：`cargo test --workspace` 全绿；`cargo build -p rdiff` 后用真实桌面窗口验证 R1–R6（截图/HTML 文件/设置文件检查）；Windows 桌面可用时用 `PrintWindow` 截图并核对像素/语法颜色，语言菜单与输出编辑用键盘/鼠标实点。
- **停止条件**：R1–R6 验收证据齐全（真实窗口或明确记录的桌面限制 + 无头/单元测试覆盖）才结束；若后台缓存导致测试不稳定或输出编辑出现闪烁/串色，不关闭任务，改为同步小文档路径 + 版本校验后再验证。
