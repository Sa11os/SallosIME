# Sallos的输入法 · SallosIME

SallosIME 是面向 Windows x64 的中文拼音输入法。轻量 TSF DLL 在当前输入框处理按键、候选窗和上屏，独立的 `sallos-ime-server.exe` 负责候选排序、个人记忆、词库、统计和托盘，GPUI 桌面端提供试打与管理。关掉设置窗口后仍能输入。

本页说明当前开发分支。下方下载地址指向已发布版本。0.2.0 及更早的系统组件没有独立 Server，单独打开新桌面程序不会替换已安装的 DLL。请使用同一构建的桌面、Server 和 TSF 组件。「输入设置」顶部会提示当前系统键盘是否来自本目录。

**[下载 Windows x64 最新版](https://github.com/Sa11os/SallosIME/releases/latest)** · [安装与升级](packaging/Usage.md) · [更新日志](CHANGELOG.md) · [反馈问题](https://github.com/Sa11os/SallosIME/issues)

- **Windows x64 安装版**　下载 `SallosIME-Setup-<版本>-x64.exe`。支持直接升级和同版本修复，安装后可从 Windows 的“已安装的应用”卸载。
- **校验**　从同一发布页下载 `SHA256SUMS.txt`，运行安装包前请核对来源、文件名和 SHA-256。当前构建未签名。

## 在其他软件里输入中文

1. 安装后，打开 Windows 设置 → 时间和语言 → 语言和区域 → 中文（简体，中国）→ 语言选项 → 添加键盘，选择「Sallos的输入法」。已有用户升级会保留启用或停用选择。
2. 在 x64 桌面应用中点进可编辑文本框，按 `Win + 空格` 选择 **Sallos的输入法**，关闭大写锁定。
3. 输入 `nihaoshijie`，按空格得到「你好世界」。继续输入 `srf`，按 `1` 得到「输入法」。输入 `shi` 可翻页挑选同音字。
4. 测试切窗时，输入 `nihao`，保留候选，切到另一窗口。候选应消失，两边正文保持原样，切回后可开始新的拼音。

| 操作 | 效果 |
| --- | --- |
| 字母、`v`、`'` | 全拼、简拼或混合输入，`v` 表示 ü，单引号分隔音节，例如 `xi'an` 选「西安」 |
| 空格、`1` 至 `5`、鼠标点击 | 确认高亮词、按页内序号选词或直接点选。选择前缀词后可继续转换剩余拼音 |
| 方向键、`-` / `=`、`PageUp` / `PageDown` | 移动高亮或切换候选页，每页最多五项 |
| `Tab` | 有待选拼音时在普通和逐字模式之间切换。逐字模式保留后续拼音，方便选生僻字和姓名 |
| Enter、Backspace / Delete、Esc | 提交拼音原文、删除末尾拼音、取消当前组合。没有待选拼音时交给当前应用处理 |
| Caps Lock、应用快捷键 | 开启大写锁定时按键交给应用。Ctrl、Alt 和 Windows 键组合沿用应用或系统行为 |

系统组件面向支持 TSF 的 x64 桌面文本框。密码、只读和受保护区域会跳过输入处理。32 位应用、ARM64 原生宿主、安全桌面和仅支持系统候选界面的场景尚未覆盖。开发 DLL 未签名，部分应用可能限制加载。详情见[微软输入法要求](https://learn.microsoft.com/en-us/windows/apps/develop/input/input-method-editors)。

## 姓名、常用词和简拼

1. 一次输入一个姓名的完整拼音。以合成示例 `hejingxuan` 为例，按 `Tab` 切到「逐字」，依次选择「赫」「竟」「萱」。找不到时使用 `=` 或 `PageDown` 翻页。无需反复输入每个字的拼音。
2. 连续选完最后一个字且应用确认写入后，服务把整组字和读音记为一个词。下次可用 `hejingxuan`、`hjx` 或 `hjingx`。日常选词会根据使用次数和近期使用情况逐渐前移。同音竞争时可手动置顶。
3. 打开「姓名与记忆」，输入姓名后按 Enter 跳到空白的全拼框，填好后再按 Enter 保存并置顶。特殊读音用空格分开音节。可按汉字、拼音或首字母搜索，也可只看组词和置顶项，支持编辑、更改置顶、遗忘。手动置顶不增加学习次数。
4. 切换控件、取消、改写或提交拼音原文会打断组词。服务不会把两次独立输入自动拼成新姓名。逐次上屏的前缀由应用保留，Esc 仅取消剩余拼音。

## 桌面管理与隐私

服务运行时右键通知区域的「拼」图标，选「打开设置」。也可从桌面程序的任务栏右键菜单进入。托盘还可直接打开记忆、词库和统计。选择「退出输入服务」会先保存配置，下一次启动桌面程序或从本版 TSF 开始中文输入时会按需重启同目录的服务。

| 快捷键 | 页面与操作 |
| --- | --- |
| `Ctrl + 1` | 拼音试打。默认不写入记忆，开启「试打学习」后可在试打区练习组词。试打不计入系统速度和字数 |
| `Ctrl + 2`、`Ctrl + 3` | 外观、软件更新 |
| `Ctrl + 4` | 姓名与记忆。个人词最多 16,000 条，容量满时优先保留置顶和经常使用的词 |
| `Ctrl + 5` | 词库管理。按关键词搜索已安装、精选或 GitHub 目录，按需添加、启用、停用、导出或移除 |
| `Ctrl + 6` | 输入统计。分别查看系统输入和拼音试打。切回窗口时自动刷新，也可以手动刷新 |
| `Ctrl + 7` | 输入设置。选择记忆强度、隐私模式、自动学习和统计开关，导出与还原备份，清除学习或统计 |
| `Ctrl + 8` | AI 整理。配置 OpenAI 兼容服务，审查姓名、记忆与高频词，调整扩展词库权重 |
| `Ctrl + 9` | 账户同步。登录自部署服务、查看最近同步状态、处理冲突或退出 |

**按软件学习** 默认关闭。开启「输入设置 → 自动学习」和「按软件学习」后，服务根据当前程序里已确认的选词动态调整候选。程序名摘要用于分组，程序同名时共享偏好。手动置顶优先，隐私模式停用个性化排序。可单独清空软件偏好，保留通用记忆。

**AI 整理** 默认不联网。填写服务 URL、模型名及可选密钥，支持 HTTPS 和本机 HTTP。服务配置由 Windows 当前用户加密保存，不进入个人备份。测试连接只发送测试消息。每批最多选 20 条，预览目标地址和数据后点「确认发送」。分类发送编号、词语和已有拼音，调权额外发送当前权重和学习次数。服务商可能保留请求，包含他人姓名时请先确认可以分享。隐私模式暂停 AI 请求。

AI 只能建议分类或调整已启用扩展词库的非置顶词权重。对比前后值和理由，逐项采纳，点「保存所选」再确认。分类不会删除词条，个人调权不修改原始词库，每次变化最多 150，可恢复全部原始权重。完整个人备份含分类、个人调权与按软件学习的分数，明文导出后请妥善保管。

**本机数据**。默认开启自动学习与统计，试打学习默认关闭。隐私模式会暂停两类记录并隐藏个人候选。单独关闭自动学习时仅保留置顶个人词参与排序，统计开关独立。查看、清除历史资料可用管理页。数据以当前 Windows 用户为单位，本机个人词与词库使用 Windows DPAPI 保护，位于 `%LOCALAPPDATA%\SallosIME`。不会收集应用正文、剪贴板、未确认拼音或键盘流水。只在普通可编辑区域处理 TSF 传入的按键。

**统计口径**。系统确认的汉字计入字数。平均速度按有计时样本的汉字数除以组合内有效输入分钟数计算，跳过超过 5 秒的停顿。每字用键只统计拼音字母。保留累计值、最近 90 个输入日和最多 16,000 条确认词频。高频表显示前 30 项。自动拼出的整句不作为新词存入词频表。

试打区单独统计确认的汉字，显示今日字数、累计字数和确认次数。关闭试打学习后仍可统计，服务只接收字数。原文、标点、换行和取消不增加计数，删除正文不扣减累计值。关闭「输入统计」或开启隐私模式会暂停两类统计。若界面提示正在使用独立的试打资料，可在「输入统计」点「查看系统统计」，打开已注册键盘对应的桌面程序。

**备份**。在「输入设置 → 导出全部」保存个人词、使用权重、统计、开关、词库及启用状态、仓库源、外观和自动更新偏好。导出的是**明文 JSON**，便于跨电脑迁移，请保存在可信位置。选择「从备份还原」后先预览，确认才替换。正常还原前自动保留一份本机加密副本，可用「还原前副本」撤回。词库集合可独立导入导出。完整备份不包含软件、系统键盘注册、试打正文或下载缓存。

**扩展词库**。精选中附带「机器人与运动控制」「软件工程与编程」。点击添加后在「已安装」启用。GitHub 目录在点击「获取目录」时下载，搜索词留在本机。默认源 `Sa11os/SallosIME` 需先在默认分支发布目录，也可改成别的公开 `owner/repo`。详见[词库规范和维护步骤](dictionaries/README.md)、[词库维护 Skill](skills/sallos-ime-dictionaries/SKILL.md)。

## 账户同步与自部署

按 `Ctrl + 9` 进入「账户同步」。默认地址为 `https://ime.sa11os.cn`，仅限已有账户登录。地址栏可直接编辑，点击「恢复默认地址」可切回默认服务。已登录时先退出当前账户再切换服务器。同步默认关闭，登录或注册后开始传输。

使用自建服务时按以下步骤操作。

1. 按 [Docker 部署指南](sync-server/README.md) 启动 Rust 服务，临时开启注册。默认仅监听宿主机的 `127.0.0.1:8787`。远程设备使用受信任的 HTTPS 地址。
2. 在资料最完整的电脑按 `Ctrl + 9`，填写服务器根地址、用户名和专用长密码，点「注册并同步」。关闭服务端注册后，在其他设备选择「登录并同步」。请妥善保存密码，服务器无法代为解密。
3. 托盘输入服务在登录和启动时同步，随后每分钟检查一次。关掉桌面窗口后仍可同步。可点「立即同步」手动触发。离线时继续使用本机资料，恢复连接后自动重试。隐私模式暂停同步。退出登录会清除本机同步会话，保留已同步的个人资料。

**同步内容**包括自定义词库和启用状态、记忆和置顶、分类、学习次数、分软件偏好、个人权重、词库源、学习与统计开关、统计数据、外观、自动更新偏好、AI 地址和模型。内置词库跟随软件版本。本机专用的 API 密钥、输入服务注册、试打正文、剪贴板、原始按键与临时组合均排除在同步范围外。AI 地址变化时请在新地址重新填写密钥。

**版本冲突**。服务器为空时自动上传，本机为默认配置时自动下载。首次连接双方已有不同资料，或两端修改了同一项且无法自动合并时，先在「输入设置」导出备份，再在「账户同步」确认保留哪一端。已有共同版本时，独立改动自动合并，学习与统计次数按增量累计。应用远端更改前保存一份本机加密副本，可在「输入设置 → 同步前副本」预览并恢复个人数据和偏好。后续同步会传播本机的清理和还原操作。

## 试打与外观

双击桌面的 **Sallos的输入法**，或在开始菜单搜索同名程序。也可以运行 `%ProgramFiles%\SallosIME\sallos-ime.exe`。在侧栏选择「拼音试打」「外观」或「软件更新」，也可按 `Ctrl + 1 / 2 / 3` 切页。试打区自带拼音引擎，建议配合英文键盘或点击示例使用。离开试打页或窗口失焦时清空待选拼音，已确认的试打文字保留到关窗。

试打时，Backspace 和 Delete 优先删除末尾拼音，没有待选拼音时删除末尾文字或换行。Enter 在有拼音时提交拼音原文，没有拼音时换行。

「外观」提供日间、夜间和跟随系统。点击预览卡片或用左右方向键切换，按 Esc 返回。桌面立即应用配色，系统候选窗从下一次拼音组合开始读取同一项偏好。偏好保存在 `%LOCALAPPDATA%\SallosIME\appearance`。

**旧应用还在显示白绿候选框？** 按 `Ctrl + 3` 打开「软件更新」，点「查看占用」查询正在使用旧组件的应用。切换到其他键盘，保存工作并完全退出相关应用（包括托盘进程），再重新打开。

拼音、候选与上屏均在本地处理。内置[词库快照](crates/ime-core/data/README.md)含 20,925 个单字与 138,954 个多字符词条，支持连续组句、多音字与前缀选词。词库使用 jieba 与 pypinyin 等数据，随包提供[第三方声明](crates/ime-core/data/NOTICE.txt)。

## 开发版安装与维护

需要 Windows x64、Rust stable（MSVC）、Visual Studio C++ 构建工具和 Windows SDK。双击 [start.bat](start.bat) 或依次运行 `cargo build --locked -p sallos-ime-server` 和 `cargo run --locked` 打开桌面端。首次构建会下载并编译依赖。

| 在仓库根目录执行 | 作用 |
| --- | --- |
| `.\Install-Ime.bat install` | 编译并请求管理员授权，安装到 `%ProgramFiles%\SallosIME-dev`，为当前用户启用可选键盘，保留默认键盘 |
| `.\Install-Ime.bat status` | 检查 COM 路径、三个程序文件的哈希、语言配置、键盘类别、当前用户启用状态 |
| `.\Install-Ime.bat update` | 编译并更新开发版，在同一目录替换 DLL、Server、桌面程序和词库声明，保留键盘启用状态 |
| `.\Install-Ime.bat uninstall` | 先切换到其他键盘、关闭使用中的应用，再执行移除 |

从开发版或安装版升级到 0.4.0 时，运行 `SallosIME-Setup-0.4.0-x64.exe`。向导在原位置覆盖安装或将开发版迁移到 `%ProgramFiles%\SallosIME`，同版本可重复运行修复。升级保留键盘选择、外观和更新设置。

如果出现文件占用提示，请先保存工作并切换到其他键盘。可在桌面程序的「软件更新 → 查看占用」中查询相关应用。退出这些应用，右键通知区域的「拼」选择「退出输入服务」，关掉桌面窗口，然后点「重试」。安装向导会等旧组件释放后再更新，成功后即可使用，无需重启 Windows。

开发版重复执行 `Install-Ime.bat install` 会自动更新。安装向导接管后会清理受管的旧开发组件。请用新版安装包继续更新，移除安装版请从 Windows“已安装的应用”操作。

如果安装目录已有新版 Server 和 DLL，从源码启动的调试程序会使用独立的记忆、统计和词库。要维护系统键盘，请打开安装目录的桌面端。两边可用完整备份迁移，外观和更新开关共用。

## 软件更新

点击侧栏「软件更新」或左下角版本号打开更新页。配置了 GitHub 更新源的构建默认在启动时检查最新正式版，运行期间每 24 小时检查一次，失败后 1 小时重试。可以关闭自动检查，随时手动查询。GitHub API 请求受限时，客户端会尝试同一仓库的 Latest 发布页。

发现新版后可查看发布说明，选择「下载安装包」。程序核对同版本 `SHA256SUMS.txt`，点击「安装并退出服务」时再校验一次。安装包保存在 `%LOCALAPPDATA%\SallosIME\Updates`，检查开关保存在 `%LOCALAPPDATA%\SallosIME\auto-update`。

更新源在编译时确定。GitHub Actions 使用当前仓库，打包脚本优先取 `SALLOS_IME_REPOSITORY`（格式为 `owner/repo`），其次读取 GitHub `origin`。直接运行 Cargo 仅使用编译时环境变量。未配置来源时显示本地构建提示，跳过联网。

## 开发与验证

| 位置 | 职责 |
| --- | --- |
| [crates/ime-core](crates/ime-core/src/lib.rs) | 纯 Rust 拼音组合、词库索引、组句和候选选择 |
| [crates/ime-wire](crates/ime-wire/src/lib.rs) · [crates/ime-ipc](crates/ime-ipc/src/lib.rs) | 按键动作、命名管道、身份核对、超时和上屏确认 |
| [crates/ime-server](crates/ime-server/src/worker.rs) | 组合隔离、共享词库索引、个性化、加密存储与托盘。详见[架构与故障处理](docs/architecture.md) |
| [crates/ime-tsf](crates/ime-tsf/src/service.rs) | x64 COM 文本服务、编辑会话、焦点检查和原生候选窗 |
| [src/main.rs](src/main.rs) · [src/desktop.rs](src/desktop.rs) | GPUI 窗口、键盘焦点、试打和隐藏窗口自检 |
| [src/desktop/manage.rs](src/desktop/manage.rs) · [src/dictionaries.rs](src/dictionaries.rs) | 后台管理请求、导入导出和公开词库下载 |
| [src/desktop/software.rs](src/desktop/software.rs) · [src/update.rs](src/update.rs) | 检查计划、版本提示、下载和安装校验 |
| [packaging](packaging/Usage.md) · [release.yml](.github/workflows/release.yml) | Windows 安装、更新和 GitHub 发布 |

日常开发按变更选择相应命令。下列调试自检使用合成样例。参阅[Windows x64 开发版验证记录](docs/verification.md)。

```powershell
cargo fmt --all -- --check
cargo test --locked -p sallos-ime-core --test adaptive
cargo test --locked -p sallos-ime-server --test catalog --test personal
cargo test --locked -p sallos-ime-server --test service
python -X utf8 skills/sallos-ime-dictionaries/scripts/catalog.py --check
cargo build --locked -p sallos-ime -p sallos-ime-server -p sallos-ime-tsf
cargo run --locked -- --smoke
cargo run --locked -- --check-backup
cargo run --locked -p sallos-ime-server -- --check-tray
.\packaging\Build.ps1 -ValidateOnly
```

`--smoke` 在隐藏的 GPUI 窗口中验证八个页面、不同尺寸和配色、选词与取消。`--check-backup` 用临时配置验证个人词编辑、简拼、统计隔离、单包和集合导出、完整恢复及撤回。`--check-tray` 验证 Windows 图标注册、菜单和设置命令并移除测试图标。调试构建还可用 `--preview` 打开临时验收窗口。以上模式不安装系统输入法。全量 `cargo test --locked` 留给明确要求的全量检查或 CI。`-ValidateOnly` 检查版本、更新源及打包配置，可加 `-Tag v0.4.0` 核对指定标签。

### 系统输入验证

```powershell
cargo build --locked -p sallos-ime-tsf -p sallos-ime-server
cargo run --locked -p sallos-ime-tsf --example probe -- target\debug\sallos_ime_tsf.dll
# 以下两项需要已安装并启用的系统组件
cargo run --locked -p sallos-ime-tsf --example probe -- --check-com
cargo run --locked -p sallos-ime-tsf --example probe -- --installed --wait-focus
```

本地 DLL 探针只用临时数据，启动同目录的调试版 Server，通过 Windows 文本存储测试编辑会话，可在测试进程中接管按键订阅。`--check-com` 检查已注册的 COM 类。请在独立验收账户中使用 `--installed`，或先在本机启用隐私模式，避免把合成测试词计入个人资料。此模式只使用 Windows 实际选中的输入服务和按键管理器，验证语言配置、线程焦点、DLL 加载与中文上屏。若系统暂未授予前台焦点，`--wait-focus` 会等待一分钟，点击自建测试框即可。探针用合成按键测试空格、Esc、翻页、序号、长句、选区替换和鼠标选词，并分别在切换 TSF 文档、同一文档的两个编辑窗口时检查候选与拼音是否消失。

## 打包与发布

遵循 [AGENTS.md](AGENTS.md) 和 [CHANGELOG.md](CHANGELOG.md)。日常使用调试构建。已分配发布标签或明确需要本地打包时，安装 Inno Setup 6，确认 Windows SDK 提供 `fxc.exe`，执行 `.\packaging\Build.ps1`。脚本会在 SDK 下查找编译器，特殊路径可用 `GPUI_FXC_PATH` 指定。

| 目录 | 内容 |
| --- | --- |
| `dist/releases/v<版本>/` | `SallosIME-Setup-<版本>-x64.exe` 和对应的 `SHA256SUMS.txt` |
| `dist/latest/` | 当前安装包及仅包含该安装包的校验清单 |

GitHub Release 仅发布此安装包和校验清单。清单只有一行，依次为安装包的 SHA-256、两个空格和完整文件名。安装向导需要管理员授权，注册系统输入组件，用户单独选择是否启用。详见[安装与升级说明](packaging/Usage.md)。

向 GitHub 推送与根 `Cargo.toml` 对应的 `vX.Y.Z` 附注标签后，工作流会校验标签、提取变更日志、测试、打包并发布 GitHub Release。手动从分支运行工作流时只上传构建产物。
