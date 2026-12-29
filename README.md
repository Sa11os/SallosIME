# Sallos的输入法 · SallosIME

SallosIME 是面向 Windows x64 的中文拼音输入法。Windows 文本服务（TSF）把选中的汉字写入当前输入框，GPUI 桌面端负责拼音试打、外观和软件更新。安装并启用键盘后，关掉桌面窗口仍可输入中文。

**[下载 Windows x64 最新版](https://github.com/Sa11os/SallosIME/releases/latest)** · [安装与升级](packaging/Usage.md) · [更新日志](CHANGELOG.md) · [反馈问题](https://github.com/Sa11os/SallosIME/issues)

- **安装版**　下载 `SallosIME-Setup-<版本>-x64.exe`。支持直接升级和同版本修复，安装后可从 Windows 的“已安装的应用”卸载。
- **便携版**　下载并解压 `SallosIME-<版本>-win-x64.zip` 即可试打。在其他应用输入中文需要注册系统输入组件。
- **校验**　发布页附有 `SHA256SUMS.txt`。当前构建未签名，运行前请核对文件来源和校验值。

## 在其他软件里输入中文

1. 安装后，打开 Windows 设置 → 时间和语言 → 语言和区域 → 中文（简体，中国）→ 语言选项 → 添加键盘，选择「Sallos的输入法」。已启用的用户升级后重新打开用过旧版的应用即可。
2. 在 x64 桌面应用中点进可编辑文本框，按 `Win + 空格` 选择 **Sallos的输入法**，关闭大写锁定。
3. 输入 `nihaoshijie`，按空格得到「你好世界」。继续输入 `srf`，按 `1` 得到「输入法」。输入 `shi` 可翻页挑选同音字。
4. 测试切窗时，输入 `nihao`，保留候选，切到另一窗口。候选应消失，两边正文保持原样，切回后可开始新的拼音。

| 操作 | 效果 |
| --- | --- |
| 字母、`v`、`'` | 全拼、简拼或混合输入，`v` 表示 ü，单引号分隔音节，例如 `xi'an` 选「西安」 |
| 空格、`1` 至 `5`、鼠标点击 | 确认高亮词、按页内序号选词或直接点选。选择前缀词后可继续转换剩余拼音 |
| 方向键、`-` / `=`、`PageUp` / `PageDown` | 移动高亮或切换候选页，每页最多五项 |
| Enter、Backspace、Esc | 提交拼音原文、删除末尾拼音、取消当前组合 |
| Caps Lock、应用快捷键 | 开启大写锁定时按键交给应用。Ctrl、Alt 和 Windows 键组合沿用应用或系统行为 |

系统组件面向支持 TSF 的 x64 桌面文本框。密码、只读和受保护区域会跳过输入处理。32 位应用、ARM64 原生宿主、安全桌面和仅支持系统候选界面的场景尚未覆盖。开发 DLL 未签名，部分应用可能限制加载。详情见[微软输入法要求](https://learn.microsoft.com/en-us/windows/apps/develop/input/input-method-editors)。

## 试打与外观

双击桌面的 **Sallos的输入法**，或在开始菜单搜索同名程序。也可以运行 `%ProgramFiles%\SallosIME\sallos-ime.exe`。在侧栏选择「拼音试打」「外观」或「软件更新」，也可按 `Ctrl + 1 / 2 / 3` 切页。试打区自带拼音引擎，建议配合英文键盘或点击示例使用。离开试打页或窗口失焦时清空待选拼音，已确认的试打文字保留到关窗。

「外观」提供日间、夜间和跟随系统。点击预览卡片或用左右方向键切换，按 Esc 返回。桌面立即应用配色，系统候选窗从下一次拼音组合开始读取同一项偏好。偏好保存在 `%LOCALAPPDATA%\SallosIME\appearance`。

**升级后仍显示白绿候选框？** 每个应用会在自己的进程中加载输入组件。请从系统托盘完全退出仍显示旧配色的应用，再打开它。若多个常驻应用都在用旧版，保存工作后注销 Windows 并重新登录。若安装向导提示需要重启，请按提示重启。

拼音、候选与上屏均在本地处理。内置[词库快照](crates/ime-core/data/README.md)含 20,925 个单字与 138,954 个多字符词条，支持连续组句、多音字与前缀选词。词库使用 jieba 与 pypinyin 等数据，随包提供[第三方声明](crates/ime-core/data/NOTICE.txt)。

## 开发版安装与恢复

需要 Windows x64、Rust stable（MSVC）、Visual Studio C++ 构建工具和 Windows SDK。双击 [start.bat](start.bat) 或运行 `cargo run --locked` 打开桌面端。首次构建会下载并编译依赖。

| 在仓库根目录执行 | 作用 |
| --- | --- |
| `.\Install-Ime.bat install` | 编译并请求管理员授权，安装到 `%ProgramFiles%\SallosIME-dev`，为当前用户启用可选键盘，保留默认键盘 |
| `.\Install-Ime.bat status` | 检查 COM 路径、DLL 哈希、语言配置、键盘类别、当前用户启用状态与备份 |
| `.\Install-Ime.bat update` | 编译并更新开发版，保留上一份 DLL、词库声明和当前用户的启用选择 |
| `.\Install-Ime.bat rollback` | 从 `.previous` 恢复上一版，重新打开应用后生效 |
| `.\Install-Ime.bat uninstall` | 先切换到其他键盘、关闭使用中的应用，再执行移除 |

从开发版、ZIP 注册版或安装版升级时，直接运行 0.1.1 或更高版本的安装包。向导会识别已有输入服务，保留键盘选择、外观和更新设置，自动迁移至 `%ProgramFiles%\SallosIME` 或原地更新。同版本可重复运行以修复安装。升级后重新打开使用旧组件的应用，若向导提示需要重启，保存工作后再重启。

开发版重复执行 `Install-Ime.bat install` 会自动更新。安装向导接管后，开发目录仅作离线备份。请用新版安装包继续更新，移除安装版请从 Windows“已安装的应用”操作。

## 软件更新

点击侧栏「软件更新」或左下角版本号打开更新页。配置了 GitHub 更新源的构建默认在启动时检查最新正式版，运行期间每 24 小时检查一次，失败后 1 小时重试。可以关闭自动检查，随时手动查询。GitHub API 请求受限时，客户端会尝试同一仓库的 Latest 发布页。

发现新版后可查看发布说明，选择「下载安装包」。程序核对同版本 `SHA256SUMS.txt`，点击「安装并退出」时再校验一次。安装包保存在 `%LOCALAPPDATA%\SallosIME\Updates`，检查开关保存在 `%LOCALAPPDATA%\SallosIME\auto-update`。

更新源在编译时确定。GitHub Actions 使用当前仓库，打包脚本优先取 `SALLOS_IME_REPOSITORY`（格式为 `owner/repo`），其次读取 GitHub `origin`。直接运行 Cargo 仅使用编译时环境变量。未配置来源时显示本地构建提示，跳过联网。

## 开发与验证

| 位置 | 职责 |
| --- | --- |
| [crates/ime-core](crates/ime-core/src/lib.rs) | 纯 Rust 拼音组合、词库索引、组句和候选选择 |
| [crates/ime-tsf](crates/ime-tsf/src/service.rs) | x64 COM 文本服务、编辑会话、焦点检查和原生候选窗 |
| [src/main.rs](src/main.rs) · [src/desktop.rs](src/desktop.rs) | GPUI 窗口、键盘焦点、试打和隐藏窗口自检 |
| [src/desktop/software.rs](src/desktop/software.rs) · [src/update.rs](src/update.rs) | 检查计划、版本提示、下载和安装校验 |
| [packaging](packaging/Usage.md) · [release.yml](.github/workflows/release.yml) | Windows 安装、便携包和 GitHub 发布 |

```powershell
cargo fmt --all -- --check
cargo test --locked
cargo run --locked -- --smoke
.\packaging\Build.ps1 -ValidateOnly
```

`cargo test --locked` 覆盖桌面端、拼音核心与 TSF 组件。仅改拼音逻辑可先运行 `cargo test --locked -p sallos-ime-core`。`--smoke` 在隐藏的 GPUI 窗口中派发按键，验证选词、上屏、退格、取消、三个页面以及日夜布局，跳过真实联网与安装。`-ValidateOnly` 检查版本和更新源配置，可加 `-Tag v0.1.2` 核对指定标签。

### 系统输入验证

```powershell
cargo build --locked -p sallos-ime-tsf
cargo run --locked -p sallos-ime-tsf --example probe -- target\debug\sallos_ime_tsf.dll
# 以下两项需要已安装并启用的系统组件
cargo run --locked -p sallos-ime-tsf --example probe -- --check-com
cargo run --locked -p sallos-ime-tsf --example probe -- --installed --wait-focus
```

本地 DLL 探针通过 Windows 文本存储测试编辑会话，可在测试进程中接管按键订阅。`--check-com` 检查已注册的 COM 类。`--installed` 只使用 Windows 实际选中的输入服务和按键管理器，验证语言配置、线程焦点、DLL 加载与中文上屏。若系统暂未授予前台焦点，`--wait-focus` 会等待一分钟，点击自建测试框即可。探针用合成按键测试空格、Esc、翻页、序号、长句、选区替换和鼠标选词，并分别在切换 TSF 文档、同一文档的两个编辑窗口时检查候选与拼音是否消失。

## 打包与发布

遵循 [AGENTS.md](AGENTS.md) 和 [CHANGELOG.md](CHANGELOG.md)。日常使用调试构建。已分配发布标签或明确需要本地打包时，安装 Inno Setup 6，确认 Windows SDK 提供 `fxc.exe`，执行 `.\packaging\Build.ps1`。脚本会在 SDK 下查找编译器，特殊路径可用 `GPUI_FXC_PATH` 指定。

| 目录 | 内容 |
| --- | --- |
| `dist/releases/v<版本>/` | `SallosIME-Setup-<版本>-x64.exe`、`SallosIME-<版本>-win-x64.zip` 和两者的 `SHA256SUMS.txt` |
| `dist/latest/` | 当前安装包及仅包含该安装包的校验清单 |

安装向导需要管理员授权，注册系统输入组件，用户单独选择是否启用。便携版解压后可直接试打，系统输入功能需要另行注册。详见[安装与升级说明](packaging/Usage.md)。

向 GitHub 推送与根 `Cargo.toml` 对应的 `vX.Y.Z` 附注标签后，工作流会校验标签、提取变更日志、测试、打包并发布 GitHub Release。手动从分支运行工作流时只上传构建产物。
