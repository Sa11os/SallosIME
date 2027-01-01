#ifndef AppVersion
  #define AppVersion "0.6.0"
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

[Messages]
zhcn.FinishedRestartLabel=更新已准备好。请重启 Windows 并登录，以完成文件替换和输入法注册。重启前请勿重复安装或卸载。%n%n现在重启电脑吗？
en.FinishedRestartLabel=The update is staged. Restart Windows and sign back in to finish replacing files and registering the input method. Do not reinstall or uninstall before restarting.%n%nRestart now?

[CustomMessages]
zhcn.LaunchApp=立即启动 Sallos的输入法
en.LaunchApp=Launch SallosIME now

zhcn.AddKeyboard=打开语言设置，添加“Sallos的输入法”键盘
en.AddKeyboard=Open language settings to add the SallosIME keyboard
zhcn.BadPath=请使用默认的 Program Files 安装目录。
en.BadPath=Use the default Program Files installation directory.
zhcn.UpgradeTitle=更新或修复 Sallos的输入法
en.UpgradeTitle=Update or repair SallosIME
zhcn.UpdateBody=继续将更新现有安装，保留键盘选择、外观和更新设置。%n%n请切换到其他键盘并退出占用输入法的应用。如果仍有文件被占用，可选择重启后完成安装。
en.UpdateBody=Setup will update the current installation and keep your keyboard, appearance and update settings. Switch keyboards and exit apps using SallosIME before updating. If files remain in use, you can finish the update on restart.
zhcn.AdoptBody=检测到开发版输入法。继续将自动切换到安装版，保留键盘选择和个性化设置。%n%n请切换到其他键盘并退出占用输入法的应用。升级成功后会清理旧开发版文件。
en.AdoptBody=Setup will migrate the development input service and keep your keyboard and preferences. Switch keyboards and exit apps using SallosIME. Old development files are removed after migration.
zhcn.UpdateButton=立即更新(&U)
en.UpdateButton=&Update
zhcn.RestartOption=文件被占用时，重启后完成安装（默认稍后重启）
en.RestartOption=If files are in use, finish installation on restart (restart later by default)
zhcn.UnexpectedOwner=此输入法标识已指向未知位置。为保护现有组件，已停止写入。%n%1
en.UnexpectedOwner=Registration points outside the managed locations. Setup left it unchanged.%n%1
zhcn.UnsafeTarget=安装路径包含重解析点。请检查 Program Files 中的 SallosIME 目录。
en.UnsafeTarget=A reparse point was detected. Check the SallosIME folder under Program Files.

zhcn.Busy=旧版文件正在使用或无法写入。%n%1%n%n请切换到其他键盘，保存工作并退出相关应用（含 Sallos 托盘的“退出输入服务”），然后点“重试”。可在新版桌面程序的“软件更新 → 查看占用”中查询。安装程序会保留正在运行的应用。
en.Busy=This file is busy or unavailable for writing.%n%1%n%nSwitch keyboards, save your work, exit affected apps (including the Sallos input service in the system tray), then click Retry. See Software Update in the latest SallosIME desktop app to identify apps using the files.
zhcn.Locked=输入法文件正在使用
en.Locked=An input method file is in use
zhcn.LockInfo=%1%n%n保存工作并切换键盘，或让 Windows 在下次重启时完成更新。安装程序不会关闭其他应用。
en.LockInfo=%1%n%nSave your work and switch keyboards, or let Windows finish the update on the next restart. Setup will keep other applications open.
zhcn.TryAgain=重试%n退出占用文件的应用后，再次检查。
en.TryAgain=Retry%nCheck again after exiting the affected apps.
zhcn.Later=重启后完成安装%n先安装可写入的文件。完成页可以选择立即重启或稍后重启。
en.Later=Finish installation on restart%nUpdate available files now. Choose when to restart on the final page.
zhcn.AbortUpgrade=取消安装
en.AbortUpgrade=Cancel installation
zhcn.AlreadyQueued=已有输入法更新等待重启。请先重启 Windows 并登录，再检查安装版本。
en.AlreadyQueued=An update is already pending. Restart Windows and sign back in before checking the installed version.
zhcn.Pending=检测到来源未知的文件替换操作。请检查已排队的 SallosIME 更新。
en.Pending=An unknown file operation is pending. Check pending SallosIME updates.
zhcn.VerifyFailed=输入法文件或注册路径校验失败，请重新运行安装向导修复。
en.VerifyFailed=Input service verification failed. Please run Setup again to repair the installation.
zhcn.CleanupFailed=新版已安装，以下旧文件仍需清理。请退出占用它的应用并重新运行安装向导。%n%1
en.CleanupFailed=Setup finished, but this old file needs cleanup. Exit the app using it and run Setup again.%n%1

[Files]
; Only the interactive, explicitly approved branch may use restartreplace.
Source: "{#EngineSource}"; DestDir: "{app}"; DestName: "sallos-ime-server.exe"; Flags: ignoreversion; Check: InstallNow
Source: "{#AppSource}"; DestDir: "{app}"; DestName: "sallos-ime.exe"; Flags: ignoreversion uninsrestartdelete; Check: InstallNow
Source: "{#TsfSource}"; DestDir: "{app}"; DestName: "sallos_ime_tsf.dll"; Flags: 64bit ignoreversion regserver uninsrestartdelete; Check: InstallNow; BeforeInstall: VerifyServerIsFree
Source: "{#EngineSource}"; DestDir: "{app}"; DestName: "sallos-ime-server.exe"; Flags: ignoreversion restartreplace; Check: InstallOnRestart
Source: "{#AppSource}"; DestDir: "{app}"; DestName: "sallos-ime.exe"; Flags: ignoreversion restartreplace uninsrestartdelete; Check: InstallOnRestart
Source: "{#TsfSource}"; DestDir: "{app}"; DestName: "sallos_ime_tsf.dll"; Flags: 64bit ignoreversion restartreplace regserver uninsrestartdelete; Check: InstallOnRestart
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
  Updating, Installing, AllowRestart, PendingVerified: Boolean;
  RestartOption: TNewCheckBox;
  QueuedFiles: Integer;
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

function CanOfferRestart: Boolean;
var
  Registered: String;
begin
  Result := not WizardSilent
    and RegQueryStringValue(HKLM64, ServerKey, '', Registered)
    and (CompareText(Registered, InstallDir + ServerFile) = 0);
end;

procedure AddRestartOption;
begin
  if not CanOfferRestart then Exit;
  RestartOption := TNewCheckBox.Create(WizardForm);
  RestartOption.Parent := WizardForm.ReadyPage;
  RestartOption.Caption := CustomMessage('RestartOption');
  RestartOption.Checked := False;
  RestartOption.Height := ScaleY(20);
  WizardForm.ReadyMemo.Height := WizardForm.ReadyMemo.Height - RestartOption.Height - ScaleY(6);
  RestartOption.Left := WizardForm.ReadyMemo.Left;
  RestartOption.Width := WizardForm.ReadyMemo.Width;
  RestartOption.Top := WizardForm.ReadyMemo.Top + WizardForm.ReadyMemo.Height + ScaleY(6);
  RestartOption.Anchors := [akLeft, akRight, akBottom];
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
    AddRestartOption;
    WizardForm.WelcomeLabel1.Caption := CustomMessage('UpgradeTitle');
    if Migrating then
      WizardForm.WelcomeLabel2.Caption := CustomMessage('AdoptBody')
    else
      WizardForm.WelcomeLabel2.Caption := CustomMessage('UpdateBody');
  end;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID = wpFinished) and PendingVerified then begin
    WizardForm.YesRadio.Checked := False;
    WizardForm.NoRadio.Checked := True;
  end;
  if Updating and (CurPageID = wpReady) then
    WizardForm.NextButton.Caption := CustomMessage('UpdateButton');
end;

{ Check pending operations ourselves before enabling either set of entries. }
function InstallNow: Boolean;
begin
  Result := Installing and not AllowRestart;
end;

function InstallOnRestart: Boolean;
begin
  Result := Installing and AllowRestart and not WizardSilent;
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

function ComponentBit(const Path: String): Integer;
begin
  Result := 0;
  if CompareText(Path, InstallDir + ServerFile) = 0 then Result := 1
  else if CompareText(Path, InstallDir + EngineFile) = 0 then Result := 2
  else if CompareText(Path, InstallDir + DesktopFile) = 0 then Result := 4;
end;

function ExpectedHash(Bit: Integer): String;
begin
  case Bit of
    1: Result := '{#TsfHash}';
    2: Result := '{#EngineHash}';
    4: Result := '{#DesktopHash}';
  else
    Result := '';
  end;
end;

function CheckQueue(Entries: String; AcceptStaged: Boolean): String;
var
  Source, Dest: String;
  Bit: Integer;
begin
  Result := '';
  while Entries <> '' do begin
    Source := PopEntry(Entries);
    Dest := PopEntry(Entries);
    Bit := ComponentBit(Dest);
    if ComponentBit(Source) <> 0 then begin
      Result := CustomMessage('Pending');
      Exit;
    end;
    if Bit <> 0 then begin
      { Never trust an arbitrary source path or delete a live replacement. }
      if (CompareText(ExtractFileDir(Source), InstallDir) <> 0)
        or (CompareText(ExtractFileExt(Source), '.tmp') <> 0)
        or (Pos(':', ExtractFileName(Source)) <> 0)
        or IsReparsePoint(Source) or DirExists(Source) then begin
        Result := CustomMessage('Pending');
        Exit;
      end;
      if not FileExists(Source) then begin
        { Older installers removed obsolete temporary files but left the pair. }
        if not IsOldSetupTemp(Source) then begin
          Result := CustomMessage('Pending');
          Exit;
        end;
      end else begin
        if not AcceptStaged then begin
          Result := CustomMessage('AlreadyQueued');
          Exit;
        end;
        if ((QueuedFiles and Bit) <> 0)
          or (CompareText(GetSHA256OfFile(Source), ExpectedHash(Bit)) <> 0) then begin
          Result := CustomMessage('VerifyFailed');
          Exit;
        end;
        QueuedFiles := QueuedFiles or Bit;
      end;
    end;
  end;
end;

function CheckPending(const ValueName: String): String;
var
  Entries: String;
begin
  Result := '';
  if not RegValueExists(HKLM64, SessionKey, ValueName) then Exit;
  if not RegQueryMultiStringValue(HKLM64, SessionKey, ValueName, Entries) then
    Result := CustomMessage('Pending')
  else
    Result := CheckQueue(Entries, InstallOnRestart);
end;

function VerifiedComponent(const Path: String): Boolean;
var
  Bit: Integer;
begin
  Bit := ComponentBit(Path);
  Result := (Bit <> 0) and ((QueuedFiles and Bit) <> 0);
  if not Result then
    Result := (Bit <> 0) and FileExists(Path)
      and (CompareText(GetSHA256OfFile(Path), ExpectedHash(Bit)) = 0);
end;

function CheckPaths: String;
var
  Registered, Target, Dev: String;
begin
  Result := '';
  QueuedFiles := 0;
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
    Result := CheckPending('PendingFileRenameOperations');
  if Result = '' then
    Result := CheckPending('PendingFileRenameOperations2');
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
  if not AllowRestart then begin
    Result := InstallDir + EngineFile;
    if not TryExclusive(Result, Handle) then Exit;
    ReleaseFile(Handle);
    Result := InstallDir + ServerFile;
    if not TryExclusive(Result, Handle) then Exit;
    ReleaseFile(Handle);
    Result := InstallDir + '\sallos-ime.exe';
    if not TryExclusive(Result, Handle) then Exit;
    ReleaseFile(Handle);
  end;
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

function CanDefer(const Busy: String): Boolean;
var
  Attr: Cardinal;
begin
  { In-place repair only. A development migration still needs to change COM
    ownership before its old files can be safely removed. }
  Attr := WinFileAttributes(Busy);
  Result := CanOfferRestart and not AllowRestart and (ComponentBit(Busy) <> 0)
    and (Attr <> $FFFFFFFF) and ((Attr and $411) = 0);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Busy: String;
  Choice: Integer;
begin
  AllowRestart := False;
  repeat
    ReleaseDevelopment;
    Result := CheckPaths;
    if Result <> '' then Exit;
    Busy := BusyFile;
    if Busy = '' then Exit;
    ReleaseDevelopment;
    Result := FmtMessage(CustomMessage('Busy'), [Busy]);
    if WizardSilent then Exit;
    if CanDefer(Busy) then begin
      if (RestartOption <> nil) and RestartOption.Checked then
        Choice := IDNO
      else
        Choice := TaskDialogMsgBox(CustomMessage('Locked'),
          FmtMessage(CustomMessage('LockInfo'), [Busy]), mbConfirmation,
          MB_YESNOCANCEL, [CustomMessage('TryAgain'), CustomMessage('Later'),
          CustomMessage('AbortUpgrade')], 0);
      if Choice = IDNO then begin
        AllowRestart := True;
        Log('SallosIME: user allowed replacement of locked files at restart.');
      end else if Choice <> IDYES then Exit;
    end else if MsgBox(Result, mbError, MB_RETRYCANCEL) <> IDRETRY then Exit;
  until False;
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
    or not VerifiedComponent(InstallDir + DesktopFile)
    or not VerifiedComponent(InstallDir + EngineFile)
    or not VerifiedComponent(Target) then
    RaiseException(CustomMessage('VerifyFailed'));
  PendingVerified := QueuedFiles <> 0;
  if PendingVerified then
    Log('SallosIME: verified staged files. Restart and sign in to complete the update.');
  CleanPair('.previous');
  CleanPair('');
  RemoveDir(ExtractFileDir(DevelopmentServer));
end;

procedure DeinitializeSetup;
begin
  ReleaseDevelopment;
end;
