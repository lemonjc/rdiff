# Progress — rdiff 现代化 UI 改造

## 2026-12-29

### 阶段 1 完成（设计基础 + 标题栏 + 命令工具栏）

- 路线：用户确认 `layout=workbench`、`style=modern-neutral`、`scope=chrome-only`。采用 `gpui-kit` 已启用的 `gpui-component` + `gpui-kit-assets`，不新增外部依赖。
- 实现：
  - `crates/rdiff/src/ui/mod.rs`：应用资产从 `gpui_kit::assets::Assets` 切到 `AllAssets`，解锁完整 Lucide 图标目录（所有图标实际嵌入体积约 732KB 源文件）；新增 `pub mod style`。
  - `crates/rdiff/src/ui/style.rs`（新）：视觉令牌（`TITLE_BAR_HEIGHT=40`、`COMMAND_BAR_HEIGHT=44`）、语义图标映射（`style::icons`）、`tint`、`icon`、`icon_button`、`pill`、`divider_v`、`menu_item`（使用真实 `Button`，保留无头可查询性与无障碍语义）；单测 `tint_preserves_rgb_and_sets_alpha`。
  - `crates/rdiff/src/ui/app.rs`：
    - 新增 `display_keystroke`/`key_hint`：按当前可重绑快捷键生成 tooltip 提示（如 `Ctrl+O`、`Shift+F8`）。
    - 重做 `render_title_bar`：品牌图标底片 + `rdiff` + `DIFF/MERGE/BIN` 胶囊 + 输入/输出路径摘要（truncate）+ 未保存 pill；主题与设置改为纯图标按钮（tooltip 显示主题状态 / 设置快捷键）；保留 `TitleBar` 外壳（拖拽/窗口控件不变）与 `theme-btn`/`settings-btn` id。
    - 新增 `render_more_menu`（`more-menu-popover` + `more-menu-btn`）：收纳 `save-as-btn`（仅合并、未解决时禁用）、`manual-add-btn`、`manual-clear-btn`（禁用态），保留原 id 与动作；Esc/外点关闭并恢复根焦点。
    - 新增 `render_delta_menu`（`delta-menu-popover` + `delta-menu-btn`）：显示 `当前差异序号/总数`，下拉包含 `first-delta-btn`/`current-delta-btn`/`last-delta-btn`（带快捷键提示与禁用态）。
    - 重做 `render_command_bar`：分组图标工具栏——打开（图标+文字 outline）、合并时保存（图标+文字 primary，disabled 未解决>0）、粘贴/重载（图标按钮）、合并视图（图标+文字 toggled）、上下差异/查找（图标按钮）、差异跳转菜单、右侧空白/选项/更多（图标按钮）；移除标题栏长串快捷键说明与旧文字按钮列。
  - `crates/rdiff/locales/en.yml`：新增 `未保存`、`输出未保存`、`差异跳转`、`更多操作` 英文条目。
- 测试更新：`navigation_actions_and_pane_keyboard` 通过先点击 `delta-menu-btn` 再点击菜单项并断言 `picker == Some(Picker::DeltaMenu)`；`settings_panel_applies_typography_colors_language_and_reset` 依赖标题栏 `settings-btn` 正常工作。
- 验证（阶段 1）：
  - `cargo fmt --check`：通过。
  - `cargo clippy --workspace --all-targets -- -D warnings`：通过。
  - `cargo test --bin rdiff`：105 passed（含字典覆盖测试）。
- 未验证：真实窗口截图/鼠标悬停 tooltip 观感因本机桌面锁定仍待阶段 3 检查（记录见最终阶段）。

### 阶段 2 完成（界面框架与控件重做 + 弹层统一）

- 实现：
  - `crates/rdiff/src/ui/style.rs`：补齐 `FIND_BAR_HEIGHT=34`、`PANE_HEADER_HEIGHT=32`、`STATUS_BAR_HEIGHT=28`、`label_button`、`divider_h`、`modal_shell`（`rounded_xl` + 边框 + `shadow_lg` + `MaxHeight 680`）、`modal_header`/`modal_body`/`modal_footer`、`setting_switch_row`；补全图标映射（replace/clear/close/export/stats/auto-solve/global/split/join/alert/check/file/recent/reset/regex/info/auto-advance/edit/copy）；`icon_button` 增加 `accessibility_label`（tooltip 作为可访问名称）。
  - `crates/rdiff/src/ui/app.rs`：
    - **合并上下文条**：冲突统计改为三枚 pill（未解决/已解决/空白冲突），采用 A/B/C 为带快捷键 tooltip 的 toggled ghost 按钮；全局选择/自动解决/拆分/合并/全部设为冲突/自动前进改为图标+文字按钮；正则输入带 `Regex` 前缀图标 + 应用按钮；整条改用 `flex_wrap` 允许 1000×640 换行不裁切。
    - **窗格头/输出头**：窗格角色徽章（色点 + 角色文字 + tint 背景）、文件名、编码 chip（`dropdown_caret`）、行尾 pill、图标更换/清空；placeholder 改为图标卡 + outline 按钮；输出头高度 32、警告改为 warning pill、编码/行尾 chip、冲突统计 pill、编辑/复制行图标按钮（保留 `edit-line-btn`/`copy-line-btn` id）。
    - **查找条**：34px 高度，Search 前缀输入、`Aa` ghost toggled、命中计数 pill、上下/关闭图标按钮（保留原 id 与 tooltip 快捷键）。
    - **状态栏**：28px 高度，左侧模式 pill + 行号/空/二进制文本；右侧冲突/差异、编码、行尾 pill 与分隔线 + 导出/统计图标按钮（保留 `print-btn`/`stats-btn` id）。
    - **空态/binary/toast**：空态居中圆角卡片（品牌图标 tile、主/次按钮、最近文件纵向 Button 列表、拖放提示）；binary notice 为图标卡；toast 为带 Info 图标与 shadow 的卡片。
    - **弹层统一**：打开、全局选择、关闭确认、未保存确认、行尾确认、选项、统计、设置全部套 `modal_shell`（图标标题 + 右上 X 关闭 + 分区正文 + 右对齐 footer）；所有关闭/取消路径恢复根焦点；确认类危险按钮保留 `danger`；设置保持 780×640 固定高度与标签页，快捷键页按键显示格式化（`Ctrl+S`）并使用 outline 键帽按钮；选项/设置中的开关改用受控 `Switch`（保留原 `opt-*`/`settings-*` id 与 `accessibility_label`）；`关闭` 按钮与 `open-*`/`global-*`/`stats-*` 等原 id 与测试断言保留。
    - **提示与可访问性**：所有图标按钮 tooltip 使用当前可重绑快捷键（`key_hint`），tooltip 作为 `accessibility_label`；菜单项使用真实 `Button`（左对齐内容、可选快捷键提示、disabled 状态），受控 `Popover` 关闭时恢复根焦点。
  - `crates/rdiff/locales/en.yml`：新增 `区分大小写`、`已解决 %{count}`、`空白冲突 %{count}`、`差异行 %{count}`、`编码 %{encoding}`、`行尾 %{ending}`、`也可将 2–3 个文件拖放到窗口`、`差异跳转`、`更多操作`、`未保存`、`输出未保存` 等英文条目；词典覆盖测试通过。
  - **测试新增**：`display_keystroke_formats_combinations`；`modern_chrome_menus_tooltips_and_states`（英文/中文 tooltip 快捷键、更多菜单打开/禁用态随选区变化/Esc 关闭、差异菜单打开/项点击/关闭）；`modern_chrome_renders_at_minimum_size_light_dark_english`（1000×640 下亮/暗主题与英文界面主界面全部关键元素可见、选项/设置弹层 X 与关闭按钮）；`navigation_actions_and_pane_keyboard` 更新为先打开差异计数菜单再点击菜单项。
- 验证（阶段 2）：
  - `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿：108 rdiff + 8 CLI + 60 core。
  - 真实窗口（C:/Users/Leon/AppData/Local/Temp/rdiff-ui-verify/，本机桌面已解锁）：启动三路 merge 窗口 2906×1717（2x DPI）截图确认标题栏/图标工具栏/合并上下文条/三窗格/输出头/状态栏渲染正常；`Ctrl+,` 打开设置弹层截图确认统一 modal（图标标题、分段页签、颜色色块/输入、底部恢复/关闭按钮）与遮罩层级；切到亮主题后主窗口截图确认亮/暗主题、pill/图标/自定义配色一致。阶段 3 继续补 diff 模式、更多菜单、英文/最小尺寸与 docs/screenshots 更新。

### 阶段 3 完成（真实窗口视觉验收、截图更新与最终回归）

- 真实窗口验收（本机桌面已解锁，Windows 2x DPI；应用均为当前二进制，`--config` 指向临时配置避免污染用户设置）：
  - 亮/暗主题主窗口：2 文件 diff（DIFF 双栏、无合并条/输出区）、3 文件 diff（DIFF 三栏）、三路 merge（冲突未解决）截图确认标题栏、图标命令栏、合并上下文条、角色徽章/文件名/编码 chip/行尾 pill/图标更换清空、输出头、状态栏与 pill 配色一致；亮色截图确认对比度与自定义色板无异常。
  - 设置弹层（`Ctrl+,`）：真实窗口截图确认统一 modal（图标标题、右上 X、分段页签容器、hex 输入 + 圆角色块、Switch 选项、底部恢复默认/重置布局/关闭）；Esc 关闭后主窗口恢复。
  - 更多菜单：真实点击工具栏 `⋯` 打开受控 Popover，截图确认右侧对齐、图标+文字行、另存为快捷键提示、禁用项（未选中行时的手动对齐添加/清除）灰显；Esc 关闭。
  - 差异计数菜单：真实点击 `3/3 ▾` 打开，截图确认首/当前/末差异行与快捷键提示、当前项图标；点击后跳转并关闭。
  - 空态：无参数启动截图确认居中卡片、品牌图标、主/次按钮、纵向最近文件列表与拖放提示；英文界面文案完整。
  - 1000×640 最小窗口（真实 `MoveWindow` 调整至 2000×1280 physical / 1000×640 logical，英文）：命令栏、合并条两行（统计+当前组+自动前进；全局/自动解决/拆分/合并/全部冲突 + 正则输入与应用）、三窗格头（A/B/C 徽章 + 完整文件名「Base/Local/Remote」+ 编码 chip + LF pill + 图标按钮）、输出头与状态栏全部可见无裁切；水平滚动条按既有行为出现。
  - 交互文件断言：真实窗口 `Alt+2` 采用 B 后 `Ctrl+S` 保存 `out.txt`，内容为 Local 文本（`local_value`/`local`/`extra()`），截图显示已解决状态与保存 toast。
  - 视觉验收后调整：窗格角色徽章从 `Base · A` 类长文本压缩为 `A/B/C` 字母（1000 宽下文件名不再截成单字）；正则输入宽度 190→140；`自动前进` 移到合并条第一行分组，1000×640 英文下合并条由 3 行降为 2 行；差异菜单「当前差异」改用 `LocateFixed` 图标。
  - 清理：恢复被首次手测写入的 `%APPDATA%/rdiff/settings.json`（theme 回到 `system`，移除本次临时最近文件）与临时进程。
- 文档/截图：
  - 用最终二进制重拍并替换 `docs/screenshots/diff-2.png`、`diff-3.png`、`merge-conflict.png`、`merge-resolved.png`（暗色中文，README 原有图片链接继续有效）。
  - `README.md` 更新界面/弹层/手动对齐入口/设置图标与快捷键格式说明；`docs/architecture.md` 增加 `ui/style.rs`、`AllAssets`、界面框架数据流 17、测试清单与设置面板入口。
- 最终验证（最后一次代码编辑后）：
  - `cargo fmt --check`：通过。
  - `cargo clippy --workspace --all-targets -- -D warnings`：通过。
  - `cargo test --workspace`：108 rdiff + 8 CLI + 60 core 全部通过（含 `display_keystroke_formats_combinations`、`modern_chrome_menus_tooltips_and_states`、`modern_chrome_renders_at_minimum_size_light_dark_english` 与词典覆盖测试）。
- 未验证项：原生文件选择/保存对话框点击、OS 拖放事件、物理打印与 Linux/macOS 仍为未验证（沿用既有记录）；tooltip 的悬停视觉/窗口原生拖动按钮未手工逐项操作，由真实截图、无头事件与 `description()`/`accessibility_label` 断言覆盖。

## 后续修复：标题栏图标点击无响应

- 用户反馈：标题栏主题与设置两个图标点击无反应。
- 根因：`gpui-component` 的 `TitleBar` 给包含 children 的 `h_flex` 挂了 `WindowControlArea::Drag` hitbox；Windows `WM_NCHITTEST` 回调按 hitbox 绘制顺序查找 `window_control_hitboxes`，父级 Drag hitbox 先于子按钮命中，返回 `HTCAPTION`，系统在标题栏拖拽循环中吞掉鼠标点击。无头测试直接按元素 id 派发点击，绕过平台 hit-test，因此此前未暴露。
- 修复：把主题/设置包进 `.id("titlebar-actions").occlude()` 容器（`BlockMouse` 使父级 Drag hitbox 从 `mouse_hit_test.ids` 截断），其余标题栏区域保持拖动/双击行为。
- 真实窗口验证（`--config` 临时配置，不污染用户设置）：点击主题图标由暗色切到亮色（太阳图标 + 亮底色），点击设置图标成功打开设置弹层；修复前同坐标点击仅显示 hover 无动作。
- 回归：`cargo fmt --check`、clippy、`cargo test --workspace`（108+8+60）通过。

## 后续修复：多选控件选中态与差异选项弹层关闭

- 用户反馈：主题/语言/概览模式等多选控件看不出当前选中项；选项界面内切换忽略大小写/忽略数字/忽略 C/C++ 注释会关闭选项界面。
- 根因：
  - `gpui-component` 的 `Button::toggled()` 只设置无障碍 pressed 元数据，不改变视觉；选中样式需要 `Selectable::selected`（或 primary 变体）。
  - `toggle_diff_option` 显式写了 `self.modal = None`，在重新计算前关闭了 Options 弹层。
- 修复：
  - 新增 `ui::style::choice_button(button, selected)`：选中项用 primary 填充 + `.selected(true)`/`.toggled(true)`，未选中项为 ghost，所有多选/开关按钮统一使用。
  - 主题、界面语言、设置标签页、输入窗格可见性、概览模式、输入/输出编码与行尾选择、合并视图、显示空白、采用 A/B/C、自动前进、区分大小写、快捷键捕获均改为清晰选中态；主题/语言/窗格/概览/输入窗格方向使用带 muted 底的 segmented 分组。
  - `输入窗格方向` 从单键循环改为「并排 / 上下」segmented 选择（`set_split_orientation`）。
  - 移除 `toggle_diff_option` 中关闭弹层的语句；`Modal::ConfirmModified` 记录 `return_to`（Options/Settings），取消、右上 X 或确认继续后都会恢复原选项/设置弹层。
- 测试与验证：
  - 更新选项弹层测试：切换忽略大小写/数字/注释后 `modal` 保持 `Some(Modal::Options)`；新增 `options_modal_restores_after_diff_option_confirmation` 验证手动修改存在时取消/继续均返回 Options。
  - 断言概览模式、主题、语言按钮 `checked()` 状态随点击切换；更新 split 测试为 `opt-split-stack-btn`。
  - 真实窗口检查（PrintWindow 避开前台截图工具遮挡）：设置外观页中「外观 / 暗 / 中文」选中 pill 明显；选项弹层中「并排 / A B 显示 / 标准」选中 pill 明显；同步重拍 `docs/screenshots/*`，`merge-resolved.png` 显示选中的合并视图与「采用 B」。
  - `cargo fmt --check`、clippy `-D warnings`、`cargo test --workspace`（109+8+60）全部通过。
