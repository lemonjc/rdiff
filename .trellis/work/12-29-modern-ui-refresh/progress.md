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
