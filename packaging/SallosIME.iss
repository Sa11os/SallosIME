#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef AppSource
  #define AppSource "..\target\release\sallos-ime.exe"
#endif

[Setup]
AppId={{620B0AB9-17F7-4A17-9F2A-49CE8E37D168}
AppName=Sallos的输入法
AppVersion={#AppVersion}
AppVerName=Sallos的输入法 {#AppVersion}
AppPublisher=Sallos
DefaultDirName={localappdata}\Programs\SallosIME
PrivilegesRequired=lowest
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableWelcomePage=no
#if VER >= 0x06030000
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#else
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
#endif
CloseApplications=yes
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

[Files]
Source: "{#AppSource}"; DestDir: "{app}"; DestName: "sallos-ime.exe"; Flags: ignoreversion
Source: "Usage.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Sallos的输入法"; Filename: "{app}\sallos-ime.exe"

[Run]
Filename: "{app}\sallos-ime.exe"; Description: "{cm:LaunchApp}"; Flags: nowait postinstall skipifsilent
