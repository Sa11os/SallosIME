#Requires -Version 5.1
# Elevate machine changes once. The calling user owns the keyboard selection.
[CmdletBinding(SupportsShouldProcess)]
param(
    [ValidateSet('Install','Update','Uninstall','Status')][string]$Action = 'Install',
    [switch]$Build
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$manage = Join-Path $PSScriptRoot 'packaging\Manage-Ime.ps1'
$ps = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe'
$expected = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'SallosIME-dev\sallos_ime_tsf.dll'
$old = & $manage -Action Status
if ($Action -eq 'Status') { $old; return }
if ($old.InstallationKind -eq 'Installer') {
    throw 'This copy is managed by Windows Setup. Run the latest SallosIME-Setup-<version>-x64.exe directly to update. For removal use Windows Settings > Installed apps.'
}
if ($old.InstallationKind -eq 'Other') { throw "Unrecognized SallosIME registration: $($old.Server)." }
if ($old.InstallationKind -eq 'Development' -and $Action -eq 'Install') { $Action = 'Update' }
if (-not $PSCmdlet.ShouldProcess($expected, $Action)) { return }
if ($Action -eq 'Update' -and (-not $old.DllPresent -or $old.Server -ne $expected)) {
    throw 'Install a development copy first.'
}

if ($Build -and $Action -in @('Install','Update')) {
    Push-Location -LiteralPath $PSScriptRoot
    try {
        & cargo build --locked -p sallos-ime-tsf -p sallos-ime-server -p sallos-ime
        if ($LASTEXITCODE) { throw 'SallosIME development build failed.' }
    } finally { Pop-Location }
}

$arguments = '-NoProfile -NonInteractive -File "{0}" -Action {1}' -f $manage, $Action
if ($Action -ne 'Uninstall') {
    $source = Join-Path $PSScriptRoot 'target\debug\sallos_ime_tsf.dll'
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw "Missing DLL: $source" }
    $hash = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
    $engineHash = (Get-FileHash -LiteralPath (Join-Path $PSScriptRoot 'target\debug\sallos-ime-server.exe') -Algorithm SHA256).Hash
    $desktopHash = (Get-FileHash -LiteralPath (Join-Path $PSScriptRoot 'target\debug\sallos-ime.exe') -Algorithm SHA256).Hash
    $arguments += " -ExpectedHash $hash -EngineHash $engineHash -DesktopHash $desktopHash"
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
    if ($status.Sha256 -ne $hash -or $status.EngineSha256 -ne $engineHash -or $status.DesktopSha256 -ne $desktopHash -or $status.Server -ne $expected -or -not $status.ProfileRegistered -or -not $status.KeyboardRegistered) {
        throw 'The expected DLL, keyboard category and profile could not be verified.'
    }
    if ($Action -eq 'Install') { & $manage -Action Enable | Out-Null }
    Write-Host "SallosIME $Action complete."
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
