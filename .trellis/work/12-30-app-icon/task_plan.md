# 应用图标设计：原创「双栏对齐 + 合并桥」图标并全面接入

## 当前状态与下一步

- 阶段：**已完成**（2026-12-30，用户授权实施）。R1–R4 已实现并验证，详见「结果记录」。
- 目标：为 rdiff 设计原创、简洁、在 16px–256px 都清晰可辨的应用图标，并接入标题栏品牌位、空态卡片、Windows 可执行文件/窗口/任务栏图标及跨平台窗口图标入口。
- 首个交付入口：标题栏左上品牌图标与空态卡片图标（`rdiff` 窗口）；Windows 构建产物的 exe 图标与窗口/任务栏图标。
- 下一步允许动作：无待实施项；等待用户验收（如需提交再执行）。

## 需求与验收

| 编号 | 结论 |
| --- | --- |
| R1 · 图标设计 | 原创几何图标，不含文字/字母、不复制第三方素材；在 16/24/32/48/64/128/256 px 下轮廓清晰、缩略不糊；深色任务栏与浅色任务栏上都有足够对比度；整体与现有现代中性工作台（深中性底、A 中性/B 蓝/C 绿语义色）一致。提供全彩版（圆角方形底片 + 三色元素）与单色 `currentColor` 版（透明底，供应用内按主题主色着色）。 |
| R2 · 应用内使用 | 标题栏左上 24px 品牌底片内改用自定义单色图标（替代 Lucide `GitCompareArrows`）；空态卡片 44px 品牌底片内改用同一图标；亮/暗主题、中文/English、1000×640 最小窗口、150% DPI 下清晰且不破坏布局；移除不再使用的 `BRAND` Lucide 常量。 |
| R3 · OS 图标使用 | Windows 构建产物嵌入多尺寸 `.ico` 作为资源 ID 1（GPUI Windows 通过 `LoadImageW(PCWSTR(1))` 取窗口/任务栏图标）：exe 在资源管理器显示自定义图标，窗口/任务栏/Alt-Tab 使用同一图标；不破坏 CLI 控制台附加与退出码行为。Linux/X11 通过 `WindowOptions.icon` 设置窗口图标（若可行）；macOS 打包图标不在本次可用验证范围，记录未验证。 |
| R4 · 工程与验证 | 资源文件纳入仓库且不引入网络/运行时外部依赖；Windows `build.rs` 仅在 Windows 目标编译 `.rc`；`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 通过；真实 Windows 窗口截图与图标提取验证通过；README/架构说明按需补充。 |

## 已确认与拟议决策

| 决策 | 结论 | 来源 |
| --- | --- | --- |
| D1 设计概念（拟议） | **「双栏对齐 + 合并桥」**：圆角方形深色底片（`#0F172A`）内，左右两根圆角竖柱代表 A/B 两栏对比——左柱中性浅色 `#E2E8F0`（A），右柱主色蓝 `#3B82F6`（B）；中间以绿色 `#22C55E`（C/合并结果语义）的短横向圆角桥/节点连接，并留出清晰负空间。整体只有 3 个几何构件、无文字、无细线，16px 下仍可读；与现有 A 中性/B 蓝/C 绿的 diff/merge 语义一致。单色版保持同样几何、全部 `currentColor`（透明底），用于应用内主色着色。 | 用户「美观、简洁」要求；现有 `palette.side_a/side_b/side_c` 与标题栏品牌位风格（`.trellis/work/12-29-modern-ui-refresh` D2） |
| D2 资源文件（拟议） | 在 `crates/rdiff/assets/` 放置：`rdiff.svg`（256×256 全彩母版）、`rdiff-mark.svg`（透明底单色 `currentColor` 版）、`rdiff-256.png`（全彩 256，供 X11 解码/README）、`rdiff.ico`（包含 16/24/32/48/64/128/256 的多尺寸 ICO）。资源由同一几何参数生成；`.ico`/`.png` 提交到仓库，构建不依赖运行时生成工具（本机 Python/Pillow 12.3 可用于本地栅格化）。 | 本机无现成 SVG 栅格 CLI；Pillow 可用且仅用于生成静态资源；应用运行时零新增图片解码依赖（X11 可选 `image` 复用已有锁版本） |
| D3 应用内渲染（拟议） | 新增小型 `ui/brand.rs`（或 `style.rs` 内 helper）用 `gpui_kit::svg().data(include_bytes!(...))` 渲染 `rdiff-mark.svg`，尺寸/颜色由调用方主题 token 决定；标题栏保持一致 24px 圆角 tint 底片 + 约 16px 图标，空态保持 44px 底片 + 约 24px 图标；删除 Lucide `BRAND` 常量与引用。若 `svg().data` 在当前 GPUI 对 `currentColor` 着色不可用，回退使用全彩 PNG `img()`（保留相同布局与 ID），不引入自绘路径。 | GPUI `svg().data` 支持原始 SVG 字节并用 `text_color` 传入颜色；现有 `style::icon` 与 `TitleBar` 结构 |
| D4 Windows 资源（拟议） | GPUI Windows 平台在创建窗口时用模块资源 ID `1` 的 `IMAGE_ICON`（`load_icon()` → `LoadImageW(PCWSTR(1))`），因此 exe 图标与窗口/任务栏图标同一来源：新增 `crates/rdiff/build.rs` 使用 `embed-resource = "3.0.12"`（Cargo 缓存已有）+ `crates/rdiff/assets/rdiff.rc`（`1 ICON "rdiff.ico"`）编译资源；`build.rs` 按 `CARGO_CFG_TARGET_OS == "windows"` 条件执行，并声明 `rerun-if-changed`。不改变 `main.rs` 的 GUI 子系统/控制台附加逻辑。 | GPUI `gpui-pre-windows-0.3.16/src/platform.rs:1741 load_icon` 固定加载资源 ID 1；MSVC 工具链已可用（项目当前正常链接）；`embed-resource` 源码在本地缓存 |
| D5 跨平台（拟议） | Linux/X11 可设置 `WindowOptions.icon = Some(Arc<RgbaImage>)`；如需从 `rdiff-256.png` 解码，新增直接依赖 `image = { version = "0.25", default-features = false, features = ["png"] }`（与 `Cargo.lock` 已有 `image 0.25.10` 一致，不引入新版本/网络）；Windows 上 GPUI 忽略该字段，资源文件负责。macOS 原始可执行无 bundle 图标机制，本次仅保持代码可编译并记录未验证。 | GPUI `WindowOptions.icon` 注释「X11 only」；当前目标平台为 Windows 11，跨平台保持可编译 |
| D6 失败/回退路线 | 若 `embed-resource`/`rc.exe` 在 Windows 构建失败，优先显式定位 MSVC `rc.exe` 或改用等效资源链接方式；若应用内 SVG 在当前 GPUI 无法正确着色，回退为全彩 PNG `img()` 显示，仍保留原创图标与标题/空态使用；不得回退到继续使用 Lucide `GitCompareArrows`。 | 工程可行性优先；原创图标与可见使用是用户验收核心 |

## 现状与依据

- 应用当前没有自定义图标资源：仓库内仅有 `docs/screenshots/*.png`，无 `assets/`、`.ico`、`.svg`、`build.rs` 或 Windows `.rc`。
- 品牌位当前使用 Lucide `GitCompareArrows`：`style.rs` 定义 `icons::BRAND`，`render_title_bar`（[app.rs](../../../crates/rdiff/src/ui/app.rs)）在 24px tint 底片中渲染 14px Lucide 图标，`render_empty_state` 在 44px 底片中渲染 22px 图标；没有其他 `BRAND` 使用。
- GPUI Windows 平台 `load_icon()` 通过 `GetModuleHandleW(None)` + `LoadImageW(module, PCWSTR(1), IMAGE_ICON, 0, 0, LR_DEFAULTSIZE | LR_SHARED)` 加载资源 ID 1，并将其注册到窗口类 `hIcon`；因此 Windows 的任务栏、Alt-Tab 与窗口图标都依赖嵌入的 exe 图标资源，而不是 `WindowOptions.icon`。
- GPUI `WindowOptions.icon: Option<Arc<image::RgbaImage>>` 仅 X11 使用；`gpui_kit::svg().data(&[u8])` 可从嵌入字节渲染 SVG，支持 `text_color` 着色（`gpui-pre-0.3.16/src/elements/svg.rs`）；`AllAssets` 只包含 Lucide 图标，不能注册自定义路径而不替换 asset source，因此应用内图标直接 `include_bytes!` 最简。
- 可用工具/依赖：本地 Python Pillow 12.3 可生成 PNG/ICO；`embed-resource 3.0.12`、`image 0.25.10` 已在 Cargo 缓存，无需联网；项目使用 MSVC 工具链并已成功链接调试/测试二进制。
- 既有测试约束：`modern_chrome_renders_at_minimum_size_light_dark_english`（1000×640 亮/暗/English 可见性与词典测试）、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo fmt --check`、`cargo test --workspace`；截图验证需先 `cargo build -p rdiff` 避免旧二进制。既有 12-29/12-30 计划无「应用图标设计」目标；本计划为新任务。

## 实施路线

### 阶段 1 · 设计与生成图标资源

- 按 D1/D2 编写 `crates/rdiff/assets/rdiff.svg`（256×256 viewBox，圆角方形深色底片 + 左侧中性圆角柱 + 右侧蓝色圆角柱 + 中央绿色圆角连接桥；纯几何 path/rect，无文字、无外链、无字体）与 `crates/rdiff/assets/rdiff-mark.svg`（透明底、`currentColor`、相同几何）。
- 从同一几何生成 `rdiff-256.png` 与多尺寸 `rdiff.ico`（16/24/32/48/64/128/256），确保小尺寸简化/清晰、圆角抗锯齿、透明外缘（或全彩底片外圆角透明）；检查 ICO 文件头与包含的尺寸数量。
- 可选：用临时本地 Pillow 脚本生成（验证后删除临时脚本，不增加构建依赖）；若保留生成脚本，放 `crates/rdiff/assets/` 并记录用途为可选工具，不进入构建。

### 阶段 2 · 应用内品牌图标替换

- 在 [ui](../../../crates/rdiff/src/ui) 增加品牌图标 helper：例如 `style::brand_mark(size, color)` 返回 `svg().data(include_bytes!("../../assets/rdiff-mark.svg")).size(px(size)).text_color(color)`（按 `gpui_kit` 实际 re-export 确认路径），或等效 `AnyElement`。
- `render_title_bar` 的 24px 圆角底片中将 Lucide `BRAND` 替换为自定义约 16px 单色图标；`render_empty_state` 的 44px 底片替换为约 24px 单色图标；保留现有容器尺寸、背景 tint 与布局，移除 `style::icons::BRAND` 常量及所有引用。
- 无头测试：渲染主题/最小尺寸/English 时品牌位置元素存在且不破坏布局（必要时给 SVG 包装增加稳定 `id` 供查询）；编译期确认自定义资产被嵌入。

### 阶段 3 · Windows 资源与跨平台窗口图标

- 新增 `crates/rdiff/build.rs`：Windows 目标下调用 `embed_resource::compile("assets/rdiff.rc", embed_resource::NONE)`；`Cargo.toml` 增加 `[build-dependencies] embed-resource = "3.0.12"`（仅构建时）。
- 新增 `crates/rdiff/assets/rdiff.rc`：`1 ICON "rdiff.ico"`；确认资源 ID 为 1 以匹配 GPUI `load_icon()`；确认无路径空格/相对路径问题与 `rerun-if-changed`。
- 跨平台窗口图标：在 [ui/mod.rs](../../../crates/rdiff/src/ui/mod.rs) 构建 `WindowOptions` 时设置 `icon` 字段（`#[cfg(not(target_os = "windows"))]` 或所有平台但 Windows 忽略）：从 `include_bytes!("../assets/rdiff-256.png")` 解码为 `Arc<image::RgbaImage>`；`Cargo.toml` 增加同版本 `image` 依赖（features `png`）。若出现版本/类型冲突，按 `Cargo.lock` 中 `gpui-pre` 依赖版本对齐，不升级 lock 中其他包。
- 验证 Windows CLI 行为不受资源嵌入影响（`--help`/`--version`/`--auto` 正常，GUI 子系统与控制台附加逻辑未改动）。

### 阶段 4 · 验证、文档与收尾

- 自动化：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`；新增/保留最小尺寸、主题、English 测试通过。
- Windows 真实验证（重建 `target/debug/rdiff.exe` 后）：
  1. 用 Win32 `ExtractIconExW` / PowerShell 提取 exe 图标并保存 PNG 查看，确认与 `rdiff.svg` 设计一致且包含多尺寸；确认无默认空白/旧图标。
  2. 启动窗口并用 `GetClassLongPtrW(GCLP_HICON)` / `WM_GETICON` 或任务栏截图确认窗口/任务栏使用自定义图标；截图确认标题栏 24px 品牌位与空态 44px 品牌位显示新图标（亮/暗主题至少各一张）。
  3. 验证 exe 从资源管理器/新进程启动仍正常显示自绘 UI，不改 CLI 行为。
- 文档：README（或 `docs/architecture.md`）补充应用图标资源/构建资源说明与图标展示（可选加入 `rdiff-256.png` 链接）；记录 Linux X11 未实测、macOS 未验证。
- 清理临时生成脚本/文件，检查 `git status` 只包含资源、构建脚本、代码、测试与文档。

## 结果记录

- **资源**：`crates/rdiff/assets/rdiff.svg`（256 全彩母版）、`rdiff-mark.svg`（透明底 `currentColor` 单色版）、`rdiff-256.png`、`rdiff.ico`（16/24/32/48/64/128/256 七尺寸，ICO 头校验）、`rdiff.rc`（`1 ICON "assets/rdiff.ico"`）。
- **应用内**：`ui/style.rs` 新增 `brand_mark(size, color)`（`svg().data(include_bytes!("../../assets/rdiff-mark.svg"))` + 主题主色着色），替换标题栏 24px 品牌位（16px 图标）与空态 44px 品牌位（24px 图标）；移除 Lucide `BRAND` 常量。`ui/mod.rs` 从 `rdiff-256.png` 解码设置 `WindowOptions.icon`（X11 等使用；`Cargo.toml` 添加同版本 `image` 依赖）。
- **Windows 资源**：新增 `crates/rdiff/build.rs`（仅 Windows 编译 `rdiff.rc`）与 `embed-resource = "3.0.12"` build-dependency；`ExtractIconEx` 验证 exe 图标资源数量 1、可提取 32×32 自定义图标；启动窗口 `GetClassLongPtr(GCLP_HICON)` 非零（窗口/任务栏 class icon 来自资源 ID 1）。
- **自动化验证**：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿（rdiff 120 项 + CLI 8 项 + core 60 项）；新增 `ui::style::tests::embedded_icon_assets_are_valid` 校验 SVG/PNG/ICO 签名与 7 尺寸。
- **真实窗口验证**：`cargo build -p rdiff` 后启动空态窗口（1100×720）：
  - 暗色与浅色主题截图均确认标题栏 24px 品牌位与空态 44px 品牌位显示自定义单色图标（随主题/主色着色，无空白）；
  - 图标资源提取 PNG 确认全彩图标与 `rdiff.svg` 设计一致；
  - 临时进程/文件已清理，`target/debug/rdiff.exe` 为本次构建（00:47）。
- **未验证**：Linux/X11 窗口图标仅按 `WindowOptions.icon` 路径编译接入，当前主机未实测；macOS bundle 图标未接入/未验证。

## 风险与检查点

- **资源 ID 必须为 1**：GPUI Windows `load_icon()` 固定 `PCWSTR(1)`；若 `.rc` 使用 `IDI_ICON1` 宏未定义为 1，会导致加载失败并回落默认图标；构建后用资源提取和窗口类图标双重验证。
- **ICO 尺寸与 DPI**：只放 16/32 会在 150% DPI 任务栏发虚；必须生成完整 16/24/32/48/64/128/256 多尺寸和清晰边缘；Windows 缩略图/小图标下绿色桥与双柱不能糊成色块。
- **`currentColor` 着色**：GPUI `svg().data` 可能对 `currentColor` 解析依赖 SVG 写法；若渲染空白，改用显式颜色传入或回退 PNG `img()`；真实窗口截图检查亮/暗主题下的可见性。
- **资源文件与构建脚本路径**：`embed-resource`/`rc.exe` 对引号、相对路径、空格敏感；`build.rs` 仅在 Windows 执行并声明 rerun；验证 `cargo build --workspace`/测试二进制链接正常（资源只链接到 bin，不影响 CLI 测试）。
- **跨平台依赖**：直接 `image` 依赖版本须与 `gpui-pre` 的 `image` 对齐，避免锁定两版本；Linux/macOS 仅保证编译路径/文档，不能在当前 Windows 主机宣称已实测。
- **启动/运行中二进制锁定**：验证前确认没有旧 `rdiff.exe` 占用 `target/debug/rdiff.exe`，必要时使用隔离 target dir；真实验证结束清理临时进程/文件。
- **停止条件**：R1–R4 的视觉、文件、构建、测试与 Windows 真实图标证据全部满足即完成；若 Windows 资源嵌入或 SVG 着色不可行，按 D6 回退到等效方案并保留原创图标与可见使用，不降级为 Lucide 图标。
