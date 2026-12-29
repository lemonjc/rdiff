# 语法高亮实施进度

## 代码实现（提交 `43028b65ad`）

### 阶段 1 · 语法核心
- `crates/rdiff/Cargo.toml`：新增 `syntect 5.3.0`（`parsing`/`default-syntaxes`/`regex-fancy`，无默认特性）与 `two-face 0.5.3`（`syntect-fancy`）；`cargo tree -p rdiff -i onig` 无匹配，未引入 Oniguruma/C 构建依赖。
- `crates/rdiff/src/syntax.rs`（新）：
  - `LazyLock<SyntaxSet>` 使用 `two_face::syntax::extra_newlines()`（约 200 种语言，MIT / MIT OR Apache-2.0）。
  - `SyntaxKind`（Comment/Keyword/String/Number/Type/Function/Constant/Tag/Attribute/Operator/Invalid）+ 每行字符区间 `SyntaxSpan`。
  - 检测：特殊文件名（Makefile/Dockerfile/CMakeLists.txt/Gemfile/.bashrc/.gitignore 等）→ 扩展名（`.h` 偏好 C、`.jsx` 映射 TypeScriptReact）→ 文件名 token → 首行 shebang/mode line；未知/plain → `None`。
  - 跨行 `ParseState` + `ScopeStack`，TextMate scope 归约为语义类别；字节操作偏移转换为字符索引，支持多行注释/三引号字符串与 Unicode。
- 单测：常见扩展名、特殊文件名/shebang、未知/纯文本、Rust 关键词/字符串/数字/注释、多行状态、Unicode 字符偏移、语言列表搜索。

### 阶段 2 · 绘制、色板、缓存与开关
- `ui/paint.rs`：新增 `SyntaxPalette::for_mode(dark)`（11 类语义色，亮/暗主题各自一套，独立于自定义 diff 背景覆盖）；输入/输出 `Paint` 增加 `syntax_lines: Option<Arc<Vec<Vec<SyntaxSpan>>>>`；`build_styled_runs` 以字符边界合并“语法前景色 + fine diff 背景”，`slice_syntax_spans` 裁剪折行段；可见空白显示保持字符数 1:1；输出占位/冲突行跳过语法；输出编辑行与输入冲突行仍应用语法色。
- `ui/app.rs`：`SyntaxCacheState`（`SyntaxKey { language, hash }`、spans Arc、generation、pending）；`sync_models` 末尾刷新缓存；≤256 KiB 同步计算，大输入后台 `background_spawn`；大输出编辑 120ms 去抖后后台计算，`accept(generation, spans)` 丢弃过期结果；主题切换只切色板不重新解析；关闭开关时绘制纯文本并保留缓存，重新开启复用。
- `settings.rs`/`config.rs`：新增 `syntax_highlight: bool`（默认 true），`SyntaxHighlight` 配置键/`--confighelp`；选项弹层 `opt-syntax-highlight-btn` 与设置编辑页 `settings-syntax-highlight-btn` Switch；`apply_language_ui` 与重置逻辑接入；`en.yml` 新文案。
- 单测：`paint::styled_runs_*`（语法+fine 组合、Unicode 字节长度、折行裁剪、可见空白）、`syntax_cache_rejects_stale_generations`、选项/设置开关持久化与缓存、配置键映射。

### 阶段 3 · 语言覆盖、搜索菜单与 HTML 导出
- `session.rs`：`language_overrides: [Option<String>; 3]` 与 `output_language_override`（`None` 自动 / `"plain"` 纯文本 / syntax 名）；`input_language`/`input_detected_language`/`output_language`/`output_detected_language`、setter 与规范化；输出自动语言优先输出文件名，其次首个非纯文本输入语言。
- `ui/app.rs`：`Picker::LanguageInput(side)`/`LanguageOutput`；`render_language_picker` 在输入窗格头与输出头提供语言图标按钮（`pane-language-{side}`、`output-language-btn`），Popover 内含搜索框（`language_filter_input`）、自动检测（显示检测结果）、纯文本、全部内置语言列表（可滚动、选中态 `choice_button` + 勾选）；点击选择立即更新 Session、关闭 Popover、刷新语法缓存；替换/清空输入槽清除对应覆盖（清空全部同时清除输出覆盖）。
- `export.rs`：`styled_html` 按字符边界合并语法类与 fine 背景（如 `syn keyword fine`），全部文本经 HTML 转义；CSS 追加浅色语义色板；输入列与输出列均使用 Session 有效语言；输出占位/冲突行不应用语法。
- 单测：`session::language_overrides_select_input_and_output_grammars`、`export::html_highlights_rust_and_combines_fine_diff_with_syntax`、`styled_html_combines_and_escapes*`、`ui::language_picker_switches_input_and_output_grammars_and_filters`、`output_edit_refreshes_syntax_spans`、最小窗口 1000×640 测试加入 `pane-language-0`/`output-language-btn` 可见性。

### 自动化验证（代码提交前）
- `cargo fmt --check`：通过。
- `cargo clippy --workspace --all-targets -- -D warnings`：通过。
- `cargo test --workspace`：rdiff 137 passed、CLI 8 passed、rdiff-core 60 passed、doc 0 passed。

## 真实窗口与文档验证

- **亮/暗主题主窗口**：用 `a.rs`/`b.rs`（Rust 排序示例）与三路合并 `base.rs/local.rs/remote.rs` 实机截图确认：
  - 暗色：注释灰、关键字紫、字符串绿、数字橙、类型蓝、函数青；fine diff 背景（如 `<`/`<=`、`count`/`total` 的字符级差异）与语法前景色同时清晰可见；冲突行红色背景上语法色仍可读。
  - 亮色：注释灰、关键字紫、字符串绿、数字棕橙、类型/函数蓝；fine diff 浅黄背景与差异行浅底色可读，无刺眼/不可辨识 token。
  - 合并输出稳定行含语法色，未解决冲突占位保持 danger 红色；解决 B 并保存后 toast 与输出内容正确。
- **语言菜单（真实窗口点击）**：点击窗格头语言图标（`Aあ`）成功打开 Popover，截图中可见搜索框、`自动检测（Rust）`选中态（primary + 勾选）、`纯文本` 与可滚动语言列表；窗格头 tooltip 由 `icon_button` 无障碍标签提供。手动切换/搜索/输出覆盖由无头测试 `language_picker_switches_input_and_output_grammars_and_filters` 覆盖。
- **1000×640 英文**：真实窗口缩放到 1000×640 逻辑尺寸（英文 `en` 配置）截图确认：顶部命令栏、三栏窗格头（A/B/C、文件名、语言图标、编码 chip、行尾、操作图标）全部可见，文件名校验无截断；语法色正常；无控件溢出。
- **大文件后台路径**：生成 7000 行 / 486,679 字节的 Rust 文件对（超过 256 KiB 同步阈值），启动 2.5s 后 `PrintWindow` 截图：可见行已按 Rust 语法着色，窗口无卡死/崩溃；后台回填完成后正常刷新。
- **HTML 导出**：单元/文件写出测试覆盖 `.syn.keyword` 等 CSS、`syn keyword/string` span、fine+语法组合类、HTML 转义与输出列；`write_html_report_includes_syntax_classes` 验证实际写文件包含语法样式。未打开真实浏览器逐像素截图（避免占用用户 Chrome 会话）。
- **文档与截图**：`README.md`、`docs/architecture.md` 已更新；`docs/screenshots/diff-2.png`、`diff-3.png`、`merge-conflict.png`、`merge-resolved.png` 已用 Rust 示例重拍，展示实际语法高亮与细粒度背景。
- **CLI**：`./target/debug/rdiff.exe --confighelp` 输出 `SyntaxHighlight = true / 启用语法高亮`；配置覆盖、`--auto` 与 CLI 集成测试通过。

## 最终验证结果

- `cargo fmt --check`：通过。
- `cargo clippy --workspace --all-targets -- -D warnings`：通过。
- `cargo test --workspace`：rdiff 138 passed（新增 `write_html_report_includes_syntax_classes`）、CLI 8 passed、rdiff-core 60 passed。

## 未验证项 / 边界

- Linux/macOS 真实窗口未实测（GPUI 渲染路径与色彩逻辑跨平台，验证在 Windows 桌面完成）。
- 真实浏览器视觉（HTML 报告）未逐像素检查；CSS/类名/转义/合并 span 由单测和文件写出测试覆盖。
- 极端超长单行（数万字符）未单独计时/降级；后台 + generation 机制已覆盖大文件路径。
