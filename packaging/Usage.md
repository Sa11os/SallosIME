# Sallos的输入法 · Windows x64

安装版提供 Windows 简体中文文本服务和 GPUI 试打窗口。当前系统输入组件支持 x64 桌面应用。32 位应用、ARM64 宿主、登录界面和受保护的输入区域均在本版验证范围之外。

## 已有版本直接更新

1. 直接运行 0.1.1 或更高版本的安装包，确认 Windows 管理员授权，选择“立即更新”。同一版本可重新运行以修复安装。
2. 向导识别开发版和 ZIP 注册的系统组件，将现有键盘迁移至 `%ProgramFiles%\SallosIME`。原开发目录留作备份。已通过向导安装的版本原地更新。键盘启用选择、外观和更新设置沿用原值。
3. 若个别应用仍显示早期白绿候选框，请完全退出这些应用（包括托盘进程），然后重新打开。若多个常驻应用都还在使用旧版，可保存工作后注销 Windows 并重新登录。若系统需要在重启时替换占用中的文件，保存工作后按向导提示重启。下次升级继续运行新版安装包。
4. 卸载安装版时，使用 Windows 设置中的“已安装的应用”。升级和修复均由安装向导直接完成。

## 首次安装并启用

1. 从同一版本的发布页取得 `SallosIME-Setup-<版本>-x64.exe` 和 `SHA256SUMS.txt`。使用 PowerShell 的 `Get-FileHash -Algorithm SHA256` 核对文件。正式交付还应核对 Authenticode 发布者签名。Windows 可能阻止未签名的开发版输入组件。
2. 切换到其他键盘，关闭正在使用旧版的应用。运行安装向导并确认管理员授权。安装目录为 `%ProgramFiles%\SallosIME`。安装程序注册文本服务，保留现有默认键盘。首次安装、覆盖更新和静默安装都会在公共桌面创建“Sallos的输入法”快捷方式。若当前个人桌面已有同名、指向安装目录内 `sallos-ime.exe` 的无参数快捷方式，向导会沿用该入口。卸载时移除向导创建的快捷方式，个人快捷方式由用户管理。
3. 在 Windows 设置中进入“时间和语言 → 语言和区域 → 中文（简体，中国）→ 语言选项 → 添加键盘”，选择“Sallos的输入法”。也可在安装目录打开当前用户的 x64 PowerShell，运行 `.\Manage-Ime.ps1 -Action Enable`。两种方式任选其一。
4. 按 `Win + 空格` 选择“Sallos的输入法”，在 x64 文本编辑器中输入 `nihao` 并按空格。若切换列表未刷新，可重新打开应用或注销 Windows 账户后再登录。

## 输入与升级

- 字母组合拼音，数字键选词。方向键移动候选，`PageUp` / `PageDown` 翻页，空格提交当前候选，回车提交拼音原文，退格删除，`Esc` 取消组合。开启 Caps Lock 时按键交给应用，切窗自动清除待选拼音。
- 桌面或开始菜单中的“Sallos的输入法”打开试打、外观和更新窗口。按 `Ctrl + 2` 打开“外观”，按 `Ctrl + 3` 打开“软件更新”。“外观”可以选择日间、夜间或跟随系统，下一次开始拼音输入时系统候选窗同步配色。使用内置更新时，查看发布说明，再分别确认下载和启动安装程序。下载的安装包经 SHA-256 校验后启动。离线构建可手动运行新版安装包。
- 卸载前切换到其他键盘，从语言选项移除本键盘，或在当前用户的 PowerShell 中执行 `.\Manage-Ime.ps1 -Action Disable`。关闭使用它的应用，进入 Windows 设置的“已安装的应用”卸载“Sallos的输入法”。若系统提示重启，请重启以释放 DLL。

## ZIP 与开发版

核对 `SallosIME-<版本>-win-x64.zip` 后完整解压。直接启动 `sallos-ime.exe` 可在窗口内试打，无需管理员权限。内置更新获取安装向导，继续使用便携版时请手动解压新版 ZIP。

通过 ZIP 或源码安装系统输入服务时，在解压目录或源码的 `packaging` 目录中执行以下命令。重复执行 `Install` 会自动更新开发版。已有安装版时，请继续用安装向导更新。源码版先在项目根目录运行 `cargo build --locked -p sallos-ime-tsf`。

| 操作 | x64 PowerShell 命令 | 身份 |
| --- | --- | --- |
| 查看系统注册状态 | `.\Manage-Ime.ps1 -Action Status` | 普通用户 |
| 复制 DLL 与许可并注册 | `.\Manage-Ime.ps1 -Action Install` | 管理员 |
| 就地更新并保留上一版 | `.\Manage-Ime.ps1 -Action Update` | 管理员 |
| 切回上一版 | `.\Manage-Ime.ps1 -Action Rollback` | 管理员 |
| 启用当前用户键盘 | `.\Manage-Ime.ps1 -Action Enable` | 普通用户 |
| 移除当前用户键盘 | `.\Manage-Ime.ps1 -Action Disable` | 普通用户 |
| 注销并清理 ZIP 或开发版安装 | `.\Manage-Ime.ps1 -Action Uninstall` | 管理员 |

脚本安装到 `%ProgramFiles%\SallosIME-dev`。`Status` 中的 `Installer` 指安装版，`Development` 指开发版或 ZIP 注册版。更新使用同目录重命名保留 `.previous` 备份，完成后请重新打开使用旧版的应用。若 DLL 被占用，请注销 Windows 账户并重新登录后重试卸载。安装向导版由其卸载程序管理。词库来源与授权见同目录 `NOTICE.txt`。

源码版也可在项目根目录运行 `Install-Ime.bat update` 自动编译并请求一次 UAC 授权。已编译的开发版直接运行 `.\setup-ime.ps1 -Action Update`。升级后使用 `.\setup-ime.ps1 -Action Status` 检查 DLL、注册状态和当前用户的启用选择。如需恢复上一份 DLL 和许可，运行 `.\setup-ime.ps1 -Action Rollback`。
