# rdiff

Rust + GPUI 的原生文件 diff / 三路 merge 工具，交互参考 KDiff3，命令行兼容 `git difftool` / `git mergetool`。

[![Rust](https://img.shields.io/badge/Rust-1.85%2B-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

## 特性

- **现代桌面界面** — 单窗口、无标签页；对齐输入窗格、右侧概览条、下方合并输出编辑器；支持并排/上下、可调分栏、逐窗格隐藏。
- **差异可视化** — 行级对齐与字符级高亮；新增、减少、更改、移动、空白差异使用主题匹配的语义色与摘要标记；连续差异行按差异块导航。
- **语法高亮** — 内置 `syntect` + `two-face`，自动识别约 200 种语言与特殊文件名/shebang；窗格头语言菜单带品牌图标、搜索与手动覆盖。
- **三路合并** — 自动合并与 KDiff3 14 类结果；逐组或全局采用 A/B/C、手动对齐、正则自动合并、冲突导航、Split/Join 差异组及重算确认保护。
- **交互式输出编辑** — 直接编辑、选区、剪贴板、撤销/重做；冲突占位只读；未解决冲突时禁止保存；支持 `.orig` 备份。
- **视图过滤** — 可切换「全部内容 / 仅差异」，配置上下文行数（默认 3，0–50），并忽略次要差异。
- **实用工具** — 查找、编码/行尾检测与覆盖、自动换行、统计弹层、自包含 HTML 报告导出、中文/English 界面与完整快捷键重绑。

## 截图

![三路合并（有冲突）](docs/screenshots/merge-conflict.png)

| 2 文件 diff | 3 文件 diff | 解决并保存后 |
|---|---|---|
| ![2 文件 diff](docs/screenshots/diff-2.png) | ![3 文件 diff](docs/screenshots/diff-3.png) | ![解决并保存](docs/screenshots/merge-resolved.png) |

## 快速开始

**构建**

要求：Rust 1.85+（edition 2024）、Visual Studio Build Tools 与 CMake。

```powershell
cargo build --release
# 产物: target\release\rdiff.exe
cargo test --workspace
```

**基本用法**

```powershell
rdiff a.txt b.txt                       # 双栏 diff
rdiff a.txt b.txt c.txt                 # 三路 diff
rdiff --merge base.txt local.txt remote.txt -o merged.txt
rdiff --auto --merge base.txt local.txt remote.txt -o merged.txt
```

**Git 集成**

```powershell
git config --global difftool.rdiff.cmd '"C:/Tools/rdiff/rdiff.exe" --L1 "$MERGED (A)" --L2 "$MERGED (B)" "$LOCAL" "$REMOTE"'
git config --global mergetool.rdiff.cmd '"C:/Tools/rdiff/rdiff.exe" --auto --L1 "$MERGED (Base)" --L2 "$MERGED (Local)" --L3 "$MERGED (Remote)" -o "$MERGED" "$BASE" "$LOCAL" "$REMOTE"'
git config --global mergetool.rdiff.trustExitCode true

git difftool --tool=rdiff
git mergetool --tool=rdiff
```

完整选项与 Git 配置见 [使用说明](docs/usage.md)。

## 文档

| 文档 | 内容 |
|---|---|
| [使用说明](docs/usage.md) | 命令行选项、退出码、`--auto`、Git 集成、`--cs` / `--config` / `--confighelp` |
| [功能与界面说明](docs/features.md) | 界面布局、差异显示、语法高亮、合并操作、输出编辑、查找、导出、快捷键 |
| [配置说明](docs/configuration.md) | `settings.json` 字段、颜色、快捷键、语言与布局配置 |
| [架构说明](docs/architecture.md) | 模块划分与内部实现 |

## 许可

MIT，见 [LICENSE](LICENSE)。核心算法为洁净室 Rust 实现，仅参考 KDiff3 0.9.98 的行为与交互，不包含 GPL 代码。
