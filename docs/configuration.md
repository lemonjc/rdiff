# 配置说明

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

## 视图与差异

- `show_whitespace_chars` 控制空格/Tab 可见字符；`highlight_whitespace_delta` 控制仅空白差异行的底色/摘要标记（旧的 `show_whitespace` 键读取时自动迁移）。
- 视图过滤：`show_only_differences` 切换仅差异显示，`context_lines` 为仅差异模式上下文行数（0–50，默认 3），`ignore_minor_differences` 将空白及当前忽略选项产生的次要差异视为未更改；对应 CLI 键 `ShowOnlyDifferences` / `ContextLines` / `IgnoreMinorDifferences`。
- `ignore_case` / `ignore_numbers` / `ignore_comments` 参与行匹配键；`ignore_comments` 按 C/C++ 词法剥离 `//` 与 `/* */`（跳过字符串与字符字面量）。
- `auto_advance_delay_ms` 范围 0–2000（0 = 立即跳转）；延迟期间任何导航/选择/编辑会取消跳转。
- `white_space_2file_default` / `white_space_3file_default`：0 关闭、1=A、2=B、3=C；合并开始时对未解决空白冲突应用（`--qall` 关闭）。

## 布局与窗口

- `word_wrap` 自动换行、`show_line_numbers` 行号开关、`split_orientation`（`side_by_side` / `stacked`）、`pane_hidden`（A/B/C 隐藏标记）。
- `layout_output_ratio`：输出区高度占比（0.12–0.6，默认 0.28）；`layout_pane_ratios`：输入窗格相对宽/高比例，读取时归一化。
- `window_width` / `window_height`：上次关闭时视口尺寸，0 使用默认 1320×880（最小 1000×640）。

## 保存与编辑

- `create_backup_files` 控制覆盖保存前的 `.orig` 备份（默认 `true`）。
- `auto_copy_selection` 控制选区自动复制（默认 `false`）。
- `font_family`（空=主题等宽字体）/ `font_size`（8–18）/ `tab_size`（1–16）/ `replace_tabs` / `auto_indentation`：字体与输出编辑器 Tab/缩进行为；字号/字体族变化会使折行缓存失效并即时重排。

## 语言与外观

- `language`：`zh-CN`（默认）或 `en`；设置面板切换立即生效；`rust-i18n` 词典位于 `crates/rdiff/locales/{zh-CN,en}.yml`（中文源文案作为回退键，英文词典覆盖全部界面文案）。
- `custom_colors`：颜色键到 `#RRGGBB`/`#RRGGBBAA` 的映射（`side_a`/`side_b`/`side_c`/`diff_bg`/`conflict_bg`/`current_bg`/`ws_delta_bg`）；无效值忽略，留空恢复主题默认。
- `theme`：`system` / `light` / `dark`。

## 快捷键

`shortcuts`：动作 id 到按键字符串的覆盖（如 `{"save":"ctrl-alt-s"}`）；可用动作 id 由设置面板快捷键页列出：

`save`、`save_as`、`open`、`reload`、`paste_input`、`next_delta`、`prev_delta`、`next_conflict`、`prev_conflict`、`next_unsolved`、`prev_unsolved`、`choose_a`/`b`/`c`、`edit_line`、`copy_line`、`auto_solve`、`cancel`、`current_delta`、`first_delta`、`last_delta`、`open_find`、`find_next`、`find_prev`、`print_html`、`open_settings`。

启动时在 `Rdiff` 上下文用 `cx.bind_keys` 生成绑定，不调用 `clear_key_bindings`。

## 其他

- `ignorable_cmdline_options`：默认 `-u;-query;-html;-abort`；分号分隔的未知 CLI 参数被忽略。
- 设置面板「恢复默认设置」会重置所有偏好字段，但保留 `recent_inputs`/`recent_outputs` 与当前配置文件路径（最近列表可在同页单独清除）。
- `--cs` / `--config` 的优先级、取值规则与示例见 [使用说明](usage.md#配置覆盖)。
