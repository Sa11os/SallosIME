#Requires -Version 5.1
# Elevate machine changes once. The calling user owns the keyboard selection.
[CmdletBinding(SupportsShouldProcess)]
param([ValidateSet('Install','Update','Rollback','Uninstall','Status')][string]$Action = 'Install')
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$manage = Join-Path $PSScriptRoot 'packaging\Manage-Ime.ps1'
$ps = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe'
$expected = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'SallosIME-dev\sallos_ime_tsf.dll'
$old = & $manage -Action Status
if ($Action -eq 'Status') { $old; return }
if ($old.Server -and $old.Server -ne $expected) {
    throw 'Another installer owns this text service. Use its uninstaller first.'
}
if (-not $PSCmdlet.ShouldProcess($expected, $Action)) { return }
if ($Action -eq 'Install' -and $old.Server) { throw 'Use -Action Update for an existing development copy.' }
if ($Action -in @('Update','Rollback') -and (-not $old.DllPresent -or $old.Server -ne $expected)) {
    throw 'Install a development copy first.'
}

$arguments = '-NoProfile -NonInteractive -File "{0}" -Action {1}' -f $manage, $Action
if ($Action -ne 'Uninstall') {
    $source = if ($Action -eq 'Rollback') { "$expected.previous" } else { Join-Path $PSScriptRoot 'target\debug\sallos_ime_tsf.dll' }
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw "Missing DLL: $source" }
    $hash = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
    $arguments += " -ExpectedHash $hash"
}

try {
    if ($Action -eq 'Uninstall' -and $old.CurrentUserEnabled) {
        & $manage -Action Disable | Out-Null
    }
    $child = Start-Process -FilePath $ps -ArgumentList $arguments -Verb RunAs -WindowStyle Hidden -WorkingDirectory ([Environment]::SystemDirectory) -Wait -PassThru
    if ($child.ExitCode -ne 0) {
        throw "Administrative $Action failed (exit $($child.ExitCode)). Check -Action Status and close hosts using the DLL."
    }
    $status = & $manage -Action Status
    if ($Action -eq 'Uninstall') {
        if ($status.Server -or $status.ProfileRegistered -or $status.KeyboardRegistered) { throw 'Registration still present.' }
        Write-Host 'SallosIME development service removed.'
        return
    }
    if ($status.Sha256 -ne $hash -or $status.Server -ne $expected -or -not $status.ProfileRegistered -or -not $status.KeyboardRegistered) {
        throw 'The expected DLL, keyboard category and profile could not be verified.'
    }
    if ($Action -eq 'Install') { & $manage -Action Enable | Out-Null }
    Write-Host "SallosIME $Action complete. Reopen applications to load the new DLL."
} finally {
    # Restore a changed preference after registration, failure or UAC cancellation.
    if ($old.Server -eq $expected) {
        $current = & $manage -Action Status
        if ($current.Server -eq $expected -and $current.ProfileRegistered -and $current.CurrentUserEnabled -ne $old.CurrentUserEnabled) {
            $selection = if ($old.CurrentUserEnabled) { 'Enable' } else { 'Disable' }
            & $manage -Action $selection | Out-Null
        }
    }
}
& $manage -Action Status
