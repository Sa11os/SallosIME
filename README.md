# Sallos的输入法 · SallosIME

用 Rust 和 GPUI 编写的 Windows x64 中文输入法项目。当前版本提供独立的拼音试打窗口，使用内置示例词表。**上屏范围仅限这个窗口**，Windows 系统输入法接入与完整词库尚待开发。

## 启动和试打

开发环境需要 Rust stable（MSVC）、Visual Studio C++ 构建工具和 Windows SDK。双击 [start.bat](start.bat)，或在仓库根目录运行 `cargo run --locked`。首次构建会下载并编译依赖。

切到英文键盘，输入 `nihao` 后按空格，再输入 `shijie` 后按 `1`，试打区会得到「你好世界」。点击窗口底部的拼音示例也可以开始选词。

| 操作 | 结果 |
| --- | --- |
| 字母 | 组成拼音，最长 24 个字母。示例还包括 `zhongwen`、`shurufa` 和 `sallos` |
| 空格、数字键、点击候选 | 空格选首词，数字和点击按对应位置选词。空组合时空格直接上屏 |
| Enter | 按当前字母原文上屏，适用于词表外的内容 |
| Backspace | 先删除拼音，组合串为空时删除末尾的已上屏字符 |
| Esc | 取消本次拼音，或从更新页返回试打 |

试打内容仅驻留在窗口内存中，关窗即清空。更新请求与输入内容相互独立。

## 软件更新

点击右上角的版本号打开更新页。配置了 GitHub 更新源的构建默认在启动时检查最新正式版，运行期间每 24 小时检查一次，失败后 1 小时重试。可以关闭自动检查，随时手动查询。GitHub API 请求受限时，客户端会尝试同一仓库的 Latest 发布页。

发现新版后可查看发布说明，选择「下载安装包」。程序核对同版本 `SHA256SUMS.txt`，点击「安装并退出」时再校验一次。安装包保存在 `%LOCALAPPDATA%\SallosIME\Updates`，检查开关保存在 `%LOCALAPPDATA%\SallosIME\auto-update`。

更新源在编译时确定。GitHub Actions 使用当前仓库，打包脚本优先取 `SALLOS_IME_REPOSITORY`（格式为 `owner/repo`），其次读取 GitHub `origin`。直接运行 Cargo 仅使用编译时环境变量。未配置来源时显示本地构建提示，跳过联网。

## 开发与验证

| 位置 | 职责 |
| --- | --- |
| [crates/ime-core](crates/ime-core/src/lib.rs) | 纯 Rust 拼音组合、示例候选与选词测试 |
| [src/main.rs](src/main.rs) · [src/desktop.rs](src/desktop.rs) | GPUI 窗口、键盘焦点、试打和隐藏窗口自检 |
| [src/desktop/software.rs](src/desktop/software.rs) · [src/update.rs](src/update.rs) | 检查计划、版本提示、下载和安装校验 |
| [packaging](packaging/Usage.md) · [release.yml](.github/workflows/release.yml) | Windows 安装、便携包和 GitHub 发布 |

```powershell
cargo fmt --all -- --check
cargo test --locked
cargo run --locked -- --smoke
.\packaging\Build.ps1 -ValidateOnly
```

`cargo test --locked` 同时覆盖桌面端与核心。仅改拼音逻辑可先运行 `cargo test --locked -p sallos-ime-core`。`--smoke` 在隐藏的 GPUI 窗口中派发按键，验证选词、上屏、退格、取消和更新页返回，跳过真实联网与安装。`-ValidateOnly` 检查版本和更新源配置，可加 `-Tag v0.1.0` 核对指定标签。

## 打包与发布

遵循 [AGENTS.md](AGENTS.md) 和 [CHANGELOG.md](CHANGELOG.md)。日常使用调试构建。已分配发布标签或明确需要本地打包时，安装 Inno Setup 6，确认 Windows SDK 提供 `fxc.exe`，执行 `.\packaging\Build.ps1`。脚本会在 SDK 下查找编译器，特殊路径可用 `GPUI_FXC_PATH` 指定。

| 目录 | 内容 |
| --- | --- |
| `dist/releases/v<版本>/` | `SallosIME-Setup-<版本>-x64.exe`、`SallosIME-<版本>-win-x64.zip` 和两者的 `SHA256SUMS.txt` |
| `dist/latest/` | 当前安装包及仅包含该安装包的校验清单 |

安装版面向当前 Windows 用户，便携版解压后直接运行。详见[安装与升级说明](packaging/Usage.md)。

向 GitHub 推送与根 `Cargo.toml` 对应的 `vX.Y.Z` 附注标签后，工作流会校验标签、提取变更日志、测试、打包并发布 GitHub Release。手动从分支运行工作流时只上传构建产物。
