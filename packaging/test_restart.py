"""Exercise installer decisions using Inno Pascal and disposable locked files.

The fixture has no [Files], [Run], COM hooks or restart APIs. All paths are
under TemporaryDirectory. It reads synthetic registry pairs from memory.
"""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


def between(source, a, b):
    return source[source.index(a):source.index(b, source.index(a))]


def script():
    src = Path(__file__).with_name("SallosIME.iss").read_text(encoding="utf-8-sig")
    # Only the three explicit opt-in entries can use Windows deferred replacement.
    entries = between(src, "[Files]", "[Icons]").splitlines()
    deferred = [row for row in entries if "restartreplace" in row.replace(";", " ").split()]
    assert len(deferred) == 3 and all("Check: InstallOnRestart" in row for row in deferred)
    assert len([row for row in entries if "Check: InstallNow" in row]) == 3
    assert "WizardForm.NoRadio.Checked := True" in src
    messages = between(src, "[CustomMessages]", "[Files]")
    messages = "\n".join(row.replace("en.", "", 1) for row in messages.splitlines() if row.startswith("en."))
    declarations = between(src, "[Code]", "function NeedsDesktopShortcut")
    decisions = between(src, "function CanOfferRestart", "procedure InitializeWizard")
    decisions += between(src, "function InstallNow", "function CheckPending")
    decisions += between(src, "function VerifiedComponent", "function CheckPaths")
    decisions += between(src, "procedure ReleaseFile", "procedure VerifyServerIsFree")
    decisions = decisions.replace("WizardSilent", "TestSilent")
    decisions = decisions.replace("RegQueryStringValue(HKLM64, ServerKey, '', Registered)", "MockRegistration(Registered)")
    decisions = decisions.replace("function PrepareToInstall", "function TestPrepare")
    decisions = decisions.replace(between(decisions, "Choice := TaskDialogMsgBox", "if Choice = IDNO"),
                                  "Choice := AnswerPrompt;\n      ")
    decisions = decisions.replace("MsgBox(Result, mbError, MB_RETRYCANCEL)", "IDCANCEL")
    for symbol, contents in (("TsfHash", b"dll"), ("DesktopHash", b"app"), ("EngineHash", b"engine")):
        decisions = decisions.replace("{#" + symbol + "}", hashlib.sha256(contents).hexdigest())
    assert not any(token in decisions for token in ["RegQuery", "RestartReplace(", "DeleteFile(", "RegWrite"])
    return HEADER + messages + "\n" + declarations.replace("var\n", "var\n  TestSilent, Migrating: Boolean;\n  TestLock: THandle;\n  Answer: Integer;\n", 1) + MOCKS + decisions + CASES


HEADER = r"""
[Setup]
AppName=SallosIME isolated setup tests
AppVersion=1
WizardStyle=modern
DisableWelcomePage=no
DisableDirPage=yes
DisableProgramGroupPage=yes
OutputBaseFilename=fixture
CreateAppDir=no
Uninstallable=no
PrivilegesRequired=lowest
CloseApplications=no
SetupLogging=no
[CustomMessages]
"""

MOCKS = r"""
function InstallDir: String;
begin Result := ExpandConstant('{src}\SallosIME'); end;
function DevelopmentServer: String;
begin Result := ExpandConstant('{src}\SallosIME-dev') + ServerFile; end;
function CheckPaths: String;
begin Result := ''; end;
function MockRegistration(var Registered: String): Boolean;
begin
  if Migrating then Registered := DevelopmentServer
  else Registered := InstallDir + ServerFile;
  Result := True;
end;
function AnswerPrompt: Integer;
begin
  Result := Answer;
  if Answer = IDYES then begin
    WinCloseHandle(TestLock);
    TestLock := 0;
  end;
  Answer := IDCANCEL;
end;
"""

CASES = r"""
procedure Require(Valid: Boolean; Info: String);
begin
  if not Valid then begin
    SaveStringToFile(ExpandConstant('{src}\result.txt'), 'FAIL ' + Info, False);
    RaiseException(Info);
  end;
end;

function Pair(const Name, Dest: String): String;
begin
  Result := '\??\' + InstallDir + '\' + Name + #0 + '!\??\' + InstallDir + Dest + #0;
end;

procedure InitializeWizard;
var
  Restart: Boolean;
  Queue: String;
begin
  TestSilent := True;
  AddRestartOption;
  Require(RestartOption = nil, 'hidden in silent mode');
  TestSilent := False;
  Migrating := True;
  AddRestartOption;
  Require(RestartOption = nil, 'hidden during migration');
  Migrating := False;
  AddRestartOption;
  Require((RestartOption.Parent = WizardForm.ReadyPage) and not RestartOption.Checked,
          'visible opt-in on ready page');
  RestartOption.Checked := True;
  Require((TestPrepare(Restart) = '') and not AllowRestart, 'free files update immediately');
  TestLock := WinOpenFile(InstallDir + ServerFile, $80000000, 0, 0, 3, 0, 0);
  Require(TestLock <> THandle(-1), 'lock');
  Require(CompareText(BusyFile, InstallDir + ServerFile) = 0, 'locked DLL');
  TestSilent := True;
  Answer := IDNO;
  Require((TestPrepare(Restart) <> '') and not AllowRestart, 'silent');
  TestSilent := False;
  Migrating := True;
  Require(not CanDefer(InstallDir + ServerFile), 'migration');
  Migrating := False;
  Answer := IDCANCEL;
  Require((TestPrepare(Restart) = '') and AllowRestart and not Restart, 'ready page approval');
  RestartOption.Checked := False;
  Answer := IDCANCEL;
  Require((TestPrepare(Restart) <> '') and not AllowRestart, 'cancel');
  Answer := IDNO;
  Require((TestPrepare(Restart) = '') and AllowRestart and not Restart, 'explicit approval');
  Installing := True;
  Require(InstallOnRestart and not InstallNow, 'deferred entries');
  Installing := False;
  Answer := IDYES;
  Require((TestPrepare(Restart) = '') and not AllowRestart and (TestLock = 0), 'retry');
  Installing := True;
  Require(InstallNow and not InstallOnRestart, 'ordinary entries');
  Queue := Pair('is-1234567890.tmp', ServerFile);
  Require(CheckQueue(Queue, False) <> '', 'no duplicate scheduling');
  Require(CheckQueue(Pair('bad.tmp', ServerFile), True) <> '', 'wrong hash');
  Require(CheckQueue(Pair('..\bad.tmp', ServerFile), True) <> '', 'outside directory');
  Require(CheckQueue(Pair('is-1234567890.tmp', EngineFile), True) <> '', 'wrong target');
  Require(CheckQueue(InstallDir + ServerFile + #0 + #0, True) <> '', 'pending deletion');
  Require(CheckQueue('unrelated' + #0 + #0 + Queue, True) = '', 'queue');
  Require(VerifiedComponent(InstallDir + ServerFile), 'deferred DLL');
  Require(VerifiedComponent(InstallDir + DesktopFile), 'immediate desktop');
  Require(not VerifiedComponent(InstallDir + EngineFile), 'missing service');
  Require(CheckQueue(Queue, True) <> '', 'duplicate destination');
  Require(CheckQueue(Pair('app.tmp', DesktopFile) + Pair('engine.tmp', EngineFile), True) = '', 'additional binaries');
  Require(QueuedFiles = 7, 'all staged');
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID <> wpReady then Exit;
  Require(RestartOption.Visible and RestartOption.Enabled, 'ready page offers restart');
  Require(RestartOption.Top + RestartOption.Height <= WizardForm.ReadyPage.ClientHeight,
          'checkbox fits on ready page');
  Require(not WizardForm.ReadyMemo.Visible or
          (RestartOption.Top > WizardForm.ReadyMemo.Top + WizardForm.ReadyMemo.Height),
          'separate from ready summary');
  SaveStringToFile(ExpandConstant('{src}\result.txt'), 'PASS', False);
end;
"""


def main():
    compiler = shutil.which("ISCC.exe") or Path(os.environ["LOCALAPPDATA"]) / "Programs/Inno Setup 6/ISCC.exe"
    with tempfile.TemporaryDirectory(prefix="sallos-restart-") as temp:
        root = Path(temp)
        app = root / "SallosIME"
        app.mkdir()
        for name, contents in {"sallos_ime_tsf.dll": b"old", "sallos-ime.exe": b"app",
                               "is-1234567890.tmp": b"dll", "bad.tmp": b"bad",
                               "app.tmp": b"app", "engine.tmp": b"engine"}.items():
            (app / name).write_bytes(contents)
        (root / "check.iss").write_text(script(), encoding="utf-8-sig")
        subprocess.run([compiler, "/Q", "/O" + temp, "check.iss"], cwd=root, check=True)
        run = subprocess.run([root / "fixture.exe", "/VERYSILENT", "/NORESTART", "/SUPPRESSMSGBOXES",
                              "/LOG=" + str(root / "fixture.log")], cwd=root, timeout=30)
        result = root / "result.txt"
        if not result.exists() or result.read_bytes() != b"PASS" or run.returncode:
            raise RuntimeError(result.read_text() if result.exists() else f"Setup exit {run.returncode}")
        print("PASS: Inno locked-file decisions, queue validation and staged SHA-256 checks")


if __name__ == "__main__":
    main()
