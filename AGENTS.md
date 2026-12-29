# SallosIME 开发与发布约束

适用于本仓库及子目录。产品中文名为「Sallos的输入法」，英文名为 `SallosIME`，主分支为 `master`。目标平台为 Windows x64，桌面端采用 Rust 2024 和 GPUI。

## 1. 架构与输入隐私

- `crates/ime-core` 负责组合串、词表和候选。核心保持纯 Rust，独立于 GPUI、网络、文件系统和平台 API。宿主负责已上屏文本，界面负责焦点、渲染与操作反馈。键盘和鼠标复用同一选词逻辑。
- `crates/ime-tsf` 负责 Windows x64 系统输入、注册、组合、取消、提交和原生候选窗。仅通过 TSF 按键管理器和编辑会话接收按键、写入已选文字。候选保持在内存与浮窗内，切换文档、控件、线程或输入服务时清空。提交前核对原文档、焦点及组合代次。密码、只读和受保护区域交还宿主。
- 桌面端使用 GPUI。系统输入组件与试打共享核心和日间、夜间、跟随系统偏好，优先保持宿主线程轻量。桌面端独立管理更新、外观偏好和试打文本。词库改动同步更新生成步骤、来源及许可，发布包保留 NOTICE.txt。
- 禁止在日志、崩溃报告、更新请求和测试夹具中记录真实按键、拼音、候选、上屏文本或剪贴板内容。测试采用合成样例。默认本地处理，输入路径与联网逻辑隔离。
- 输入处理和 GPUI 渲染线程保持轻量。网络、安装包读写与哈希校验在后台运行。更新功能故障时保持试打可用。

## 2. 版本与变更日志

- 唯一发布版本源为根 [Cargo.toml](Cargo.toml) 的 `package.version`。界面使用 `env!("CARGO_PKG_VERSION")`，打包脚本读取 Cargo 元数据。核心是私有工作区成员，版本独立于桌面产品。
- 遵循 SemVer。修复、界面细节、性能或打包修正递增 PATCH。新增用户功能递增 MINOR 并清零 PATCH。破坏兼容性或进入 1.0 里程碑递增 MAJOR 并清零次级版本。
- 平时提交按需求开发，准备发版或用户明确要求本地打包时才分配版本。首次发布可使用已预留的 `0.1.0`。同一待发版本允许连续调试，已经发布的版本和标签保持唯一，禁止重用、移动或覆盖。
- 每次分配版本同步更新根 `Cargo.toml`、`Cargo.lock`、[SallosIME.iss](packaging/SallosIME.iss) 的 `#define AppVersion` 和 [CHANGELOG.md](CHANGELOG.md)。变更日志使用 `## [X.Y.Z] - YYYY-MM-DD`，按新增、优化、修复记录用户能感知的变化。

## 3. 提交前验证

1. 执行 `cargo fmt --all -- --check` 和 `cargo test --locked`，保持桌面与核心测试同时通过。
2. 窗口、输入或更新页改动追加 `cargo run --locked -- --smoke`。需要界面验收时另测中文字体、窗口缩放、焦点、点击与键盘联动。自检使用隐藏窗口和合成输入，跳过更新请求和系统安装。
3. 打包、版本或发布配置改动追加 `.\packaging\Build.ps1 -ValidateOnly`，检查版本、标签、清单与更新端资源名一致。汇报时区分调试构建、自检、实际打包、安装升级和线上发布。
4. TSF 变更先编译调试版 DLL，运行 README 中的独立宿主测试。安装或变更系统服务时保留原有默认键盘及恢复路径。安装后检查实际 DLL 哈希、COM 注册、启用状态，执行 `--installed --wait-focus` 验证正常按键路由、焦点切换和上屏。分别报告本地订阅、系统激活和真实软件手测结果。
5. 未分配标签的常规开发只做调试构建。仅在已分配发版标签或用户明确要求本地打包时使用 [Build.ps1](packaging/Build.ps1) 进行 Release 构建。

## 4. `tag` 快捷发版

用户单独发送 `tag` 或要求为本次、上次提交打发布标签时，按以下流程执行。

1. 检查 `git status`、`master`、`origin`、最近的 `v*` 标签和其后的提交及工作区变更。明确目标提交，保留无关修改。确认远端对应本项目。
2. 根据第 2 节确定版本，更新版本文件与日志。已预分配且符合规则的版本沿用一次。通过第 3 节校验及 `.\packaging\Build.ps1 -ValidateOnly -Tag vX.Y.Z`，提交本次发版文件。
3. 为目标提交创建附注标签 `git tag -a vX.Y.Z -m "SallosIME vX.Y.Z"`。用户指定本地范围时止于本地。完整发版使用 `git push --atomic origin master vX.Y.Z` 推送主分支与本次标签。缺少远端时报告本地进度和所需仓库地址。
4. 核对 [GitHub Actions](.github/workflows/release.yml) 的测试、打包与 Release 状态，检查发布页三项附件。汇报版本、提交哈希、发布链接和验证结果。

## 5. 打包与更新

- `target/` 仅放 Cargo 产物。安装包、便携 ZIP 和校验清单由 `packaging/Build.ps1` 统一管理，写入 `dist/releases/v<版本>/`。`dist/latest/` 仅保留最新安装包和对应清单。测试临时文件使用系统临时目录，退出时清理。构建产物、下载缓存和本地数据均排除于提交。
- Inno Setup 6 使用本项目固定 AppId，管理员授权后安装到 `%ProgramFiles%\SallosIME`。注册 x64 TSF 组件与当前用户启用键盘分开处理，桌面端以普通用户身份运行。开发版脚本安装到 `%ProgramFiles%\SallosIME-dev`，更新保留上一版，按注册路径区分安装来源。便携 ZIP 包含桌面程序、输入组件、`Manage-Ime.ps1`、`NOTICE.txt` 和 `Usage.md`，逐项核对哈希。正式分发前核实 Authenticode 签名和证书来源。
- GitHub Actions 从 `github.repository` 注入更新源。本地打包优先使用 `SALLOS_IME_REPOSITORY`，再从 GitHub `origin` 推导。缺少合法来源时采用离线模式或拒绝无效参数。禁止借用其他项目的更新地址、安装标识和数据目录。
- 默认在启动时及每 24 小时检查正式版，失败后 1 小时重试。保留检查开关、手动查询、版本说明与取消下载。下载与执行安装须分别由用户触发。
- 更新请求限 HTTPS 和已配置的 GitHub 发布仓库，逐次检查下载跳转目标。核对 `SallosIME-Setup-<版本>-x64.exe` 与同版本 `SHA256SUMS.txt`，通过校验后保存，执行前再次校验。缺失清单、校验失败、预发布版或降级均应停止升级。
- 调整安装、升级或卸载行为时同步 [README.md](README.md) 与 [Usage.md](packaging/Usage.md)。保留 AppId、CLSID 和语言配置标识。安装包直接接管规范开发目录并支持同版本修复、原地升级和占用时延迟替换。禁止执行旧注册路径中的程序或在升级前注销用户键盘。正式交付前在隔离的 Windows 环境验证首次安装、开发版迁移、覆盖升级、卸载与便携启动。
