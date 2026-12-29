#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef AppSource
  #define AppSource "..\target\release\sallos-ime.exe"
#endif

#ifndef TsfSource
  #define TsfSource "..\target\release\sallos_ime_tsf.dll"
#endif
#ifndef ManagerSource
  #define ManagerSource "Manage-Ime.ps1"
#endif
#ifndef NoticeSource
  #define NoticeSource "..\crates\ime-core\data\NOTICE.txt"
#endif

[Setup]
AppId={{620B0AB9-17F7-4A17-9F2A-49CE8E37D168}
AppName=Sallos的输入法
AppVersion={#AppVersion}
AppVerName=Sallos的输入法 {#AppVersion}
AppPublisher=Sallos
DefaultDirName={autopf64}\SallosIME
UsePreviousAppDir=no
PrivilegesRequired=admin
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableWelcomePage=no
#if VER >= 0x06030000
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
#else
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
#endif
CloseApplications=yes
CloseApplicationsFilter=sallos-ime.exe
RestartApplications=no
ShowLanguageDialog=auto
LanguageDetectionMethod=uilanguage
WizardStyle=modern
UninstallDisplayIcon={app}\sallos-ime.exe
Compression=lzma2
SolidCompression=yes
OutputDir=..\dist\releases\v{#AppVersion}
OutputBaseFilename=SallosIME-Setup-{#AppVersion}-x64

[Languages]
Name: "zhcn"; MessagesFile: "ChineseSimplified.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
zhcn.LaunchApp=立即启动 Sallos的输入法
en.LaunchApp=Launch SallosIME now

zhcn.AddKeyboard=打开语言设置，添加“Sallos的输入法”键盘
en.AddKeyboard=Open language settings to add the SallosIME keyboard
zhcn.BadPath=请使用默认的 Program Files 安装目录。
en.BadPath=Use the default Program Files installation directory.
zhcn.Conflict=已注册了其他目录中的 SallosIME。请先从原安装目录卸载。
en.Conflict=SallosIME is already registered in another location. Uninstall that copy first.

[Files]
Source: "{#AppSource}"; DestDir: "{app}"; DestName: "sallos-ime.exe"; Flags: ignoreversion
; Inno pairs DllRegisterServer with DllUnregisterServer during removal.
Source: "{#TsfSource}"; DestDir: "{app}"; DestName: "sallos_ime_tsf.dll"; Flags: 64bit ignoreversion regserver uninsrestartdelete
Source: "{#NoticeSource}"; DestDir: "{app}"; DestName: "NOTICE.txt"; Flags: ignoreversion
Source: "{#ManagerSource}"; DestDir: "{app}"; Flags: ignoreversion
Source: "Usage.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{commonprograms}\Sallos的输入法"; Filename: "{app}\sallos-ime.exe"

[Run]
Filename: "ms-settings:regionlanguage"; Description: "{cm:AddKeyboard}"; Flags: shellexec nowait postinstall unchecked skipifsilent runasoriginaluser
Filename: "{app}\sallos-ime.exe"; Description: "{cm:LaunchApp}"; Flags: nowait postinstall skipifsilent

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Registered, Target: String;
begin
  Result := '';
  Target := ExpandConstant('{autopf64}\SallosIME');
  if CompareText(ExpandConstant('{app}'), Target) <> 0 then
    Result := CustomMessage('BadPath')
  else if RegQueryStringValue(HKLM64, 'SOFTWARE\Classes\CLSID\{2D194CCF-8B69-409D-8E7F-086629E09F5A}\InprocServer32', '', Registered)
    and (CompareText(Registered, Target + '\sallos_ime_tsf.dll') <> 0) then
    Result := CustomMessage('Conflict');
end;
