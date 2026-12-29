# Sallos的输入法 · Windows x64

当前版本在独立窗口内试打拼音。请切换到英文键盘，输入 `nihao`，按空格选择首个候选词。试打内容仅保存在当前窗口，关闭前请留意需要保留的文字。Windows 输入法列表和默认键盘保持原样。

## 安装版

从项目的 GitHub Releases 获取 `SallosIME-Setup-<版本>-x64.exe` 和 `SHA256SUMS.txt`。用 PowerShell 的 `Get-FileHash -Algorithm SHA256` 核对安装包与清单，再运行安装向导。程序安装至当前用户的 `%LOCALAPPDATA%\Programs\SallosIME`，可从开始菜单打开。

使用内置更新时，先查看版本与发布说明，再分别确认下载和启动安装程序。安装包通过 SHA-256 校验后才可启动。离线构建可手动下载新版本，退出旧窗口后运行新版安装向导。卸载请进入 Windows 设置中的“已安装的应用”，选择“Sallos的输入法”。

## 便携版

核对 `SallosIME-<版本>-win-x64.zip` 的 SHA-256 后，完整解压到独立目录并运行 `sallos-ime.exe`。若要保持便携运行，升级时请关闭旧窗口并解压新版 ZIP。内置更新下载的是安装向导。移除便携版时，关闭窗口并移除该解压目录。
