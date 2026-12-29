#ifndef AppVersion
  #define AppVersion "0.1.2"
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
VersionInfoVersion={#AppVersion}.0
VersionInfoTextVersion={#AppVersion}
SetupMutex=Global\SallosIME-620B0AB9-17F7-4A17-9F2A-49CE8E37D168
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
Name: "zhcn"; MessagesFile: "compiler:Default.isl,ChineseSimplified.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
zhcn.LaunchApp=立即启动 Sallos的输入法
en.LaunchApp=Launch SallosIME now

zhcn.AddKeyboard=打开语言设置，添加“Sallos的输入法”键盘
en.AddKeyboard=Open language settings to add the SallosIME keyboard
zhcn.BadPath=请使用默认的 Program Files 安装目录。
en.BadPath=Use the default Program Files installation directory.
zhcn.UpgradeTitle=更新或修复 Sallos的输入法
en.UpgradeTitle=Update or repair SallosIME
zhcn.UpdateBody=继续将更新现有安装，保留键盘选择、外观和更新设置。%n%n若使用中的应用仍在运行旧版输入法，请在更新后重新打开这些应用。
en.UpdateBody=Setup will update the current installation and keep your keyboard, appearance and update settings. Reopen apps using the previous input method after the update.
zhcn.AdoptBody=检测到开发版或 ZIP 安装的输入法。继续将自动切换到安装版，保留键盘选择和个性化设置。%n%n更新后，请重新打开正在使用输入法的应用。
en.AdoptBody=Setup will migrate the development or ZIP input service and keep your keyboard and preferences. Reopen apps using the old version after the update.
zhcn.UpdateButton=立即更新(&U)
en.UpdateButton=&Update
zhcn.UnexpectedOwner=此输入法标识已指向未知位置。为保护现有组件，已停止写入。%n%1
en.UnexpectedOwner=Registration points outside the managed locations. Setup left it unchanged.%n%1
zhcn.UnsafeTarget=安装路径包含重解析点。请检查 Program Files 中的 SallosIME 目录。
en.UnsafeTarget=A reparse point was detected. Check the SallosIME folder under Program Files.

[Files]
Source: "{#AppSource}"; DestDir: "{app}"; DestName: "sallos-ime.exe"; Flags: ignoreversion restartreplace uninsrestartdelete
; Inno pairs DllRegisterServer with DllUnregisterServer during removal.
Source: "{#TsfSource}"; DestDir: "{app}"; DestName: "sallos_ime_tsf.dll"; Flags: 64bit ignoreversion regserver restartreplace uninsrestartdelete
Source: "{#NoticeSource}"; DestDir: "{app}"; DestName: "NOTICE.txt"; Flags: ignoreversion
Source: "{#ManagerSource}"; DestDir: "{app}"; Flags: ignoreversion
Source: "Usage.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{commonprograms}\Sallos的输入法"; Filename: "{app}\sallos-ime.exe"
Name: "{commondesktop}\Sallos的输入法"; Filename: "{app}\sallos-ime.exe"; WorkingDir: "{app}"; Check: NeedsDesktopShortcut

[Run]
Filename: "ms-settings:regionlanguage"; Description: "{cm:AddKeyboard}"; Flags: shellexec nowait postinstall unchecked skipifsilent runasoriginaluser
Filename: "{app}\sallos-ime.exe"; Description: "{cm:LaunchApp}"; Flags: nowait postinstall skipifsilent

[Code]
const
  ServerKey = 'SOFTWARE\Classes\CLSID\{2D194CCF-8B69-409D-8E7F-086629E09F5A}\InprocServer32';
  ServerFile = '\sallos_ime_tsf.dll';

var
  Updating: Boolean;

function WinFileAttributes(FileName: String): Cardinal;
  external 'GetFileAttributesW@kernel32.dll stdcall';

function IsReparsePoint(const FileName: String): Boolean;
var
  Attr: Cardinal;
begin
  Attr := WinFileAttributes(FileName);
  Result := (Attr <> $FFFFFFFF) and ((Attr and $400) <> 0);
end;

function NeedsDesktopShortcut: Boolean;
var
  PersonalLink: String;
  Shell, Shortcut: Variant;
begin
  Result := True;
  { Only inspect a user-created link. Inno owns the common shortcut. }
  try
    PersonalLink := ExpandConstant('{userdesktop}\Sallos的输入法.lnk');
    if FileExists(PersonalLink) and not IsReparsePoint(PersonalLink) then begin
      Shell := CreateOleObject('WScript.Shell');
      Shortcut := Shell.CreateShortcut(PersonalLink);
      if (CompareText(Shortcut.TargetPath, ExpandConstant('{app}\sallos-ime.exe')) = 0)
        and (Shortcut.Arguments = '') then
        Result := False;
    end;
  except
    Log('SallosIME: unable to inspect personal shortcut, creating the common shortcut.');
  end;
end;

function InstallDir: String;
begin
  Result := ExpandConstant('{autopf64}\SallosIME');
end;

function DevelopmentServer: String;
begin
  Result := ExpandConstant('{autopf64}\SallosIME-dev') + ServerFile;
end;

procedure InitializeWizard;
var
  Registered: String;
  Migrating: Boolean;
begin
  RegQueryStringValue(HKLM64, ServerKey, '', Registered);
  Migrating := CompareText(Registered, DevelopmentServer) = 0;
  Updating := Migrating or (CompareText(Registered, InstallDir + ServerFile) = 0)
    or FileExists(InstallDir + '\sallos-ime.exe');
  if Updating then begin
    WizardForm.WelcomeLabel1.Caption := CustomMessage('UpgradeTitle');
    if Migrating then
      WizardForm.WelcomeLabel2.Caption := CustomMessage('AdoptBody')
    else
      WizardForm.WelcomeLabel2.Caption := CustomMessage('UpdateBody');
  end;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if Updating and (CurPageID = wpReady) then
    WizardForm.NextButton.Caption := CustomMessage('UpdateButton');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Registered, Target: String;
begin
  Result := '';
  Target := InstallDir;
  if CompareText(ExpandConstant('{app}'), Target) <> 0 then
    Result := CustomMessage('BadPath')
  else if IsReparsePoint(Target) or IsReparsePoint(Target + ServerFile)
    or IsReparsePoint(Target + '\sallos-ime.exe') then
    Result := CustomMessage('UnsafeTarget')
  else if RegQueryStringValue(HKLM64, ServerKey, '', Registered) then begin
    { The x64 server repeats this ownership check. Never invoke the old DLL.
      Keep the same CLSID, keyboard profile and AppId for the whole upgrade. }
    if CompareText(Registered, DevelopmentServer) = 0 then
      Log('SallosIME: migrating development keyboard to Setup')
    else if CompareText(Registered, Target + ServerFile) = 0 then
      Log('SallosIME: updating or repairing Setup installation')
    else
      Result := FmtMessage(CustomMessage('UnexpectedOwner'), [Registered]);
  end;
end;
