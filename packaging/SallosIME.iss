#ifndef AppVersion
  #define AppVersion "0.3.0"
#endif
#ifndef AppSource
  #define AppSource "..\target\release\sallos-ime.exe"
#endif

#ifndef TsfSource
  #define TsfSource "..\target\release\sallos_ime_tsf.dll"
#endif
#ifndef EngineSource
  #define EngineSource "..\target\release\sallos-ime-server.exe"
#endif
#define EngineHash GetSHA256OfFile(EngineSource)
#define DesktopHash GetSHA256OfFile(AppSource)
#define TsfHash GetSHA256OfFile(TsfSource)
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
CloseApplications=no
RestartApplications=no
ShowLanguageDialog=auto
LanguageDetectionMethod=uilanguage
WizardStyle=modern
SetupIconFile=SallosIME.ico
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
zhcn.UpdateBody=继续将更新现有安装，保留键盘选择、外观和更新设置。%n%n请切换到其他键盘并退出占用输入法的应用，释放后直接覆盖升级，无需重启 Windows。
en.UpdateBody=Setup will update the current installation and keep your keyboard, appearance and update settings. Switch keyboards and exit apps using SallosIME before updating. No Windows restart is required.
zhcn.AdoptBody=检测到开发版或 ZIP 安装的输入法。继续将自动切换到安装版，保留键盘选择和个性化设置。%n%n请切换到其他键盘并退出占用输入法的应用。升级成功后会清理旧开发版文件。
en.AdoptBody=Setup will migrate the development or ZIP input service and keep your keyboard and preferences. Switch keyboards and exit apps using SallosIME. Old development files are removed after migration.
zhcn.UpdateButton=立即更新(&U)
en.UpdateButton=&Update
zhcn.UnexpectedOwner=此输入法标识已指向未知位置。为保护现有组件，已停止写入。%n%1
en.UnexpectedOwner=Registration points outside the managed locations. Setup left it unchanged.%n%1
zhcn.UnsafeTarget=安装路径包含重解析点。请检查 Program Files 中的 SallosIME 目录。
en.UnsafeTarget=A reparse point was detected. Check the SallosIME folder under Program Files.

zhcn.Busy=旧版文件正在使用或无法写入。%n%1%n%n请切换到其他键盘，保存工作并退出相关应用（含 Sallos 托盘的“退出输入服务”），然后点“重试”。可在新版桌面程序的“软件更新 → 查看占用”中查询。安装程序会保留正在运行的应用。
en.Busy=This file is busy or unavailable for writing.%n%1%n%nSwitch keyboards, save your work, exit affected apps (including the Sallos input service in the system tray), then click Retry. See Software Update in the latest SallosIME desktop app to identify apps using the files.
zhcn.Pending=检测到来源未知的文件替换操作。请检查已排队的 SallosIME 更新。
en.Pending=An unknown file operation is pending. Check pending SallosIME updates.
zhcn.VerifyFailed=输入法文件或注册路径校验失败，请重新运行安装向导修复。
en.VerifyFailed=Input service verification failed. Please run Setup again to repair the installation.
zhcn.CleanupFailed=新版已安装，以下旧文件仍需清理。请退出占用它的应用并重新运行安装向导。%n%1
en.CleanupFailed=Setup finished, but this old file needs cleanup. Exit the app using it and run Setup again.%n%1

[Files]
Source: "{#EngineSource}"; DestDir: "{app}"; DestName: "sallos-ime-server.exe"; Flags: ignoreversion
Source: "{#AppSource}"; DestDir: "{app}"; DestName: "sallos-ime.exe"; Flags: ignoreversion uninsrestartdelete
; Inno pairs DllRegisterServer with DllUnregisterServer during removal.
Source: "{#TsfSource}"; DestDir: "{app}"; DestName: "sallos_ime_tsf.dll"; Flags: 64bit ignoreversion regserver uninsrestartdelete; Check: InstallServer; BeforeInstall: VerifyServerIsFree
Source: "{#NoticeSource}"; DestDir: "{app}"; DestName: "NOTICE.txt"; Flags: ignoreversion
Source: "{#ManagerSource}"; DestDir: "{app}"; Flags: ignoreversion
Source: "Usage.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{commonprograms}\Sallos的输入法"; Filename: "{app}\sallos-ime.exe"
Name: "{commondesktop}\Sallos的输入法"; Filename: "{app}\sallos-ime.exe"; WorkingDir: "{app}"; Check: NeedsDesktopShortcut

[Run]
Filename: "ms-settings:regionlanguage"; Description: "{cm:AddKeyboard}"; Flags: shellexec nowait postinstall unchecked skipifsilent runasoriginaluser
Filename: "{app}\sallos-ime.exe"; Description: "{cm:LaunchApp}"; Flags: nowait postinstall skipifsilent runasoriginaluser

[Code]
const
  SessionKey = 'SYSTEM\CurrentControlSet\Control\Session Manager';
  ServerKey = 'SOFTWARE\Classes\CLSID\{2D194CCF-8B69-409D-8E7F-086629E09F5A}\InprocServer32';
  EngineFile = '\sallos-ime-server.exe';
  DesktopFile = '\sallos-ime.exe';
  ServerFile = '\sallos_ime_tsf.dll';

var
  Updating, Installing: Boolean;
  DevHandle, BackupHandle, DevEngine, DevApp: THandle;

function WinOpenFile(FileName: String; Access, Share, Security, Creation, Flags, Template: Cardinal): THandle;
  external 'CreateFileW@kernel32.dll stdcall';

function WinCloseHandle(Handle: THandle): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';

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

{ Only the TSF DLL has a dedicated pending-operation check below. Inno's
  general scan runs before PrepareToInstall and cannot distinguish an old
  SallosIME temporary file from an unrelated pending operation. }
function InstallServer: Boolean;
begin
  Result := Installing;
end;

function PopEntry(var Entries: String): String;
var
  N: Integer;
begin
  N := Pos(#0, Entries);
  if N = 0 then
    N := Length(Entries) + 1;
  Result := Copy(Entries, 1, N - 1);
  Delete(Entries, 1, N);
  if Copy(Result, 1, 2) = '*1' then
    Delete(Result, 1, 2);
  if Copy(Result, 1, 1) = '!' then
    Delete(Result, 1, 1);
  if Copy(Result, 1, 4) = '\??\' then
    Delete(Result, 1, 4);
end;

function IsOldSetupTemp(const FileName: String): Boolean;
var
  Name: String;
  I: Integer;
begin
  Name := Uppercase(ExtractFileName(FileName));
  Result := False;
  if (CompareText(FileName, InstallDir + '\' + Name) <> 0) or
    (Length(Name) <> 17) or (Copy(Name, 1, 3) <> 'IS-') or (Copy(Name, 14, 4) <> '.TMP') then
    Exit;
  for I := 4 to 13 do
    if Pos(Name[I], '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ') = 0 then
      Exit;
  Result := not IsReparsePoint(FileName) and not DirExists(FileName);
end;

function CheckPending(const ValueName: String; Clean: Boolean): String;
var
  Entries, Source, Dest, Target: String;
begin
  Result := '';
  if not RegValueExists(HKLM64, SessionKey, ValueName) then
    Exit;
  if not RegQueryMultiStringValue(HKLM64, SessionKey, ValueName, Entries) then begin
    Result := CustomMessage('Pending');
    Exit;
  end;
  Target := InstallDir + ServerFile;
  while Entries <> '' do begin
    Source := PopEntry(Entries);
    Dest := PopEntry(Entries);
    if (CompareText(Source, Target) = 0) or
       ((CompareText(Dest, Target) = 0) and not IsOldSetupTemp(Source)) then begin
      Result := CustomMessage('Pending');
      Exit;
    end;
    { Retire only the old setup's exact source after successful registration.
      Never rewrite the system-wide queue or touch another product's files. }
    if Clean and (CompareText(Dest, Target) = 0) and FileExists(Source) then begin
      if not DeleteFile(Source) then begin
        Result := FmtMessage(CustomMessage('CleanupFailed'), [Source]);
        Exit;
      end;
    end;
  end;
end;

function CheckPaths: String;
var
  Registered, Target, Dev: String;
begin
  Result := '';
  Target := InstallDir;
  Dev := ExtractFileDir(DevelopmentServer);
  if CompareText(ExpandConstant('{app}'), Target) <> 0 then
    Result := CustomMessage('BadPath')
  else if IsReparsePoint(ExpandConstant('{autopf64}')) or IsReparsePoint(Target)
    or IsReparsePoint(Target + EngineFile) or IsReparsePoint(Dev + EngineFile) or IsReparsePoint(Dev + DesktopFile)
    or IsReparsePoint(Target + ServerFile) or IsReparsePoint(Target + '\sallos-ime.exe')
    or IsReparsePoint(Target + '\NOTICE.txt') or IsReparsePoint(Target + '\Manage-Ime.ps1')
    or IsReparsePoint(Target + '\Usage.md') or IsReparsePoint(Dev)
    or IsReparsePoint(DevelopmentServer) or IsReparsePoint(DevelopmentServer + '.previous')
    or IsReparsePoint(Dev + '\NOTICE.txt') or IsReparsePoint(Dev + '\NOTICE.txt.previous') then
    Result := CustomMessage('UnsafeTarget')
  else if RegValueExists(HKLM64, ServerKey, '') then begin
    if not RegQueryStringValue(HKLM64, ServerKey, '', Registered) or
      ((CompareText(Registered, DevelopmentServer) <> 0) and
       (CompareText(Registered, Target + ServerFile) <> 0)) then
      Result := FmtMessage(CustomMessage('UnexpectedOwner'), [Registered]);
  end;
  if Result = '' then
    Result := CheckPending('PendingFileRenameOperations', False);
  if Result = '' then
    Result := CheckPending('PendingFileRenameOperations2', False);
end;

procedure ReleaseFile(var Handle: THandle);
begin
  if Handle <> 0 then begin
    WinCloseHandle(Handle);
    Handle := 0;
  end;
end;

procedure ReleaseDevelopment;
begin
  ReleaseFile(DevEngine);
  ReleaseFile(DevApp);
  ReleaseFile(DevHandle);
  ReleaseFile(BackupHandle);
end;

function TryExclusive(const Path: String; var Handle: THandle): Boolean;
begin
  Result := not DirExists(Path);
  if FileExists(Path) then begin
    { GENERIC_WRITE, no sharing, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT. }
    Handle := WinOpenFile(Path, $40000000, 0, 0, 3, $00200000, 0);
    Result := Handle <> THandle(-1);
    if not Result then
      Handle := 0;
  end;
end;

function BusyFile: String;
var
  Handle: THandle;
begin
  ReleaseDevelopment;
  Handle := 0;
  Result := InstallDir + EngineFile;
  if not TryExclusive(Result, Handle) then Exit;
  ReleaseFile(Handle);
  Result := InstallDir + ServerFile;
  if not TryExclusive(Result, Handle) then Exit;
  ReleaseFile(Handle);
  Result := InstallDir + '\sallos-ime.exe';
  if not TryExclusive(Result, Handle) then Exit;
  ReleaseFile(Handle);
  { Keep unmapped developer builds locked until the machine registration
    points to the new DLL, closing the reactivation window during migration. }
  Result := ExtractFileDir(DevelopmentServer) + EngineFile;
  if not TryExclusive(Result, DevEngine) then Exit;
  Result := ExtractFileDir(DevelopmentServer) + DesktopFile;
  if not TryExclusive(Result, DevApp) then Exit;
  Result := DevelopmentServer;
  if not TryExclusive(Result, DevHandle) then Exit;
  Result := DevelopmentServer + '.previous';
  if not TryExclusive(Result, BackupHandle) then Exit;
  Result := '';
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Busy: String;
begin
  repeat
    ReleaseDevelopment;
    Result := CheckPaths;
    if Result <> '' then Exit;
    Busy := BusyFile;
    if Busy = '' then Exit;
    ReleaseDevelopment;
    Result := FmtMessage(CustomMessage('Busy'), [Busy]);
    if WizardSilent then Exit;
  until MsgBox(Result, mbError, MB_RETRYCANCEL) <> IDRETRY;
end;

procedure VerifyServerIsFree;
var
  Handle: THandle;
  Problem: String;
begin
  Problem := CheckPaths;
  if Problem <> '' then RaiseException(Problem);
  Handle := 0;
  if not TryExclusive(InstallDir + ServerFile, Handle) then
    RaiseException(FmtMessage(CustomMessage('Busy'), [InstallDir + ServerFile]));
  ReleaseFile(Handle);
end;

procedure CleanPair(const Suffix: String);
var
  Dll, Notice: String;
begin
  Dll := DevelopmentServer + Suffix;
  Notice := ExtractFileDir(DevelopmentServer) + '\NOTICE.txt' + Suffix;
  if not FileExists(Dll) then Exit;
  if Suffix = '' then begin
    if FileExists(ExtractFileDir(Dll) + EngineFile) and not DeleteFile(ExtractFileDir(Dll) + EngineFile) then
      RaiseException(FmtMessage(CustomMessage('CleanupFailed'), [ExtractFileDir(Dll) + EngineFile]));
    if FileExists(ExtractFileDir(Dll) + DesktopFile) and not DeleteFile(ExtractFileDir(Dll) + DesktopFile) then
      RaiseException(FmtMessage(CustomMessage('CleanupFailed'), [ExtractFileDir(Dll) + DesktopFile]));
  end;
  if not DeleteFile(Dll) then
    RaiseException(FmtMessage(CustomMessage('CleanupFailed'), [Dll]));
  if FileExists(Notice) and not DeleteFile(Notice) then
    RaiseException(FmtMessage(CustomMessage('CleanupFailed'), [Notice]));
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Problem, Registered, Target: String;
begin
  if CurStep = ssInstall then
    Installing := True;
  if CurStep <> ssPostInstall then Exit;
  ReleaseDevelopment;
  Target := InstallDir + ServerFile;
  Problem := CheckPaths;
  if Problem <> '' then RaiseException(Problem);
  if not RegQueryStringValue(HKLM64, ServerKey, '', Registered)
    or (CompareText(Registered, Target) <> 0)
    or (CompareText(GetSHA256OfFile(InstallDir + DesktopFile), '{#DesktopHash}') <> 0)
    or (CompareText(GetSHA256OfFile(InstallDir + EngineFile), '{#EngineHash}') <> 0)
    or (CompareText(GetSHA256OfFile(Target), '{#TsfHash}') <> 0) then
    RaiseException(CustomMessage('VerifyFailed'));
  Problem := CheckPending('PendingFileRenameOperations', True);
  if Problem = '' then
    Problem := CheckPending('PendingFileRenameOperations2', True);
  if Problem <> '' then RaiseException(Problem);
  CleanPair('.previous');
  CleanPair('');
  RemoveDir(ExtractFileDir(DevelopmentServer));
end;

procedure DeinitializeSetup;
begin
  ReleaseDevelopment;
end;
