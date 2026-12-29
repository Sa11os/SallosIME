#Requires -Version 5.1
# Development / ZIP installation. The Inno installer owns its own directory.
[CmdletBinding(SupportsShouldProcess)]
param(
    [ValidateSet('Install', 'Update', 'Rollback', 'Uninstall', 'Enable', 'Disable', 'Status')]
    [string]$Action = 'Status',
    [string]$DllPath,
    [ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedHash
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (-not [Environment]::Is64BitProcess -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
    throw 'Run this script from x64 PowerShell on Windows.'
}
$clsid = '{2D194CCF-8B69-409D-8E7F-086629E09F5A}'
$profileId = '{B80B03CF-5386-45F3-AFA4-9343E6751CCA}'
$serverKey = "SOFTWARE\Classes\CLSID\$clsid\InprocServer32"
$profileKey = "HKLM:\SOFTWARE\Microsoft\CTF\TIP\$clsid\LanguageProfile\0x00000804\$profileId"
$categoryKey = "HKLM:\SOFTWARE\Microsoft\CTF\TIP\$clsid\Category\Category\{34745C63-B2F0-4784-8B67-5E12C8701A31}\$clsid"
$dllName = 'sallos_ime_tsf.dll'
$programs = [Environment]::GetFolderPath('ProgramFiles')
$folder = Join-Path $programs 'SallosIME-dev'
$installed = Join-Path $folder $dllName
$setupDll = Join-Path $programs 'SallosIME\sallos_ime_tsf.dll'
$notice = Join-Path $folder 'NOTICE.txt'

function Get-SallosServer {
    $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($serverKey)
    if ($key) {
        try { return $key.GetValue('') } finally { $key.Dispose() }
    }
}

function Get-SallosInstallationKind([string]$Server) {
    if (-not $Server) {
        $setupKey = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{620B0AB9-17F7-4A17-9F2A-49CE8E37D168}_is1'
        if (Test-Path -LiteralPath $setupKey) { return 'Installer' }
        return 'Unregistered'
    }
    if ($Server -eq $installed) { return 'Development' }
    if ($Server -eq $setupDll) { return 'Installer' }
    return 'Other'
}

function Get-SallosStatus {
    $server = Get-SallosServer
    $kind = Get-SallosInstallationKind $server
    $present = [bool]($server -and [IO.File]::Exists($server))
    $currentHash = $null
    if ($present -and $kind -in @('Development', 'Installer')) {
        # The stream form also works in Windows PowerShell 5.1 under -WhatIf.
        $stream = [IO.File]::OpenRead($server)
        try { $currentHash = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash }
        finally { $stream.Dispose() }
    }
    [pscustomobject]@{
        InstallationKind = $kind
        Server = $server
        DllPresent = $present
        ProfileRegistered = Test-Path -LiteralPath $profileKey
        KeyboardRegistered = Test-Path -LiteralPath $categoryKey
        CurrentUserEnabled = (Get-ItemProperty -LiteralPath ($profileKey -replace '^HKLM:', 'HKCU:') -Name Enable -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Enable) -eq 1
        Sha256 = $currentHash
        BackupAvailable = $kind -eq 'Development' -and [IO.File]::Exists("$installed.previous") -and [IO.File]::Exists("$notice.previous")
        InputProfile = "0x0804:$clsid$profileId"
    }
}

function Invoke-SallosRegistration([switch]$Remove) {
    $tool = Join-Path ([Environment]::SystemDirectory) 'regsvr32.exe'
    $options = if ($Remove) { '/s /u' } else { '/s' }
    $process = Start-Process -FilePath $tool -ArgumentList ('{0} "{1}"' -f $options, $installed) -WorkingDirectory $folder -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode) { throw "regsvr32 failed with exit code $($process.ExitCode)." }
}

function Assert-SallosPath([string]$Path, [switch]$Directory) {
    $item = Get-Item -LiteralPath $Path -Force
    if ($item.PSIsContainer -ne $Directory.IsPresent -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Unexpected path type or link: $Path"
    }
    # Match Program Files protection. Reject user-owned files and write grants.
    $trusted = @('S-1-5-18', 'S-1-5-32-544', 'S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464')
    $acl = Get-Acl -LiteralPath $Path
    $sid = [Security.Principal.SecurityIdentifier]
    if ($acl.GetOwner($sid).Value -notin $trusted) { throw "Unexpected owner: $Path" }
    foreach ($rule in $acl.GetAccessRules($true, $true, $sid)) {
        if ($rule.AccessControlType -ne 'Allow' -or $rule.IdentityReference.Value -in $trusted) { continue }
        if ($rule.IdentityReference.Value -eq 'S-1-3-0' -and ($rule.PropagationFlags -band 2)) { continue }
        # Generic all/write, delete, change permissions/owner, and file write bits.
        if ([int]$rule.FileSystemRights -band 0x500D0156) { throw "Unprotected write access: $Path" }
    }
}

function Assert-SallosRegistration([string]$Hash) {
    $status = Get-SallosStatus
    if ($status.Server -ne $installed -or -not $status.ProfileRegistered -or
        -not $status.KeyboardRegistered -or $status.Sha256 -ne $Hash) {
        throw 'Failed to verify the COM server, keyboard category, Chinese profile or DLL hash.'
    }
}

function Get-SallosPayload {
    if ($Action -eq 'Rollback') {
        $source = "$installed.previous"
        $sourceNotice = "$notice.previous"
    } else {
        $source = $DllPath
        $sourceNotice = Join-Path $PSScriptRoot 'NOTICE.txt'
        if (-not (Test-Path -LiteralPath $sourceNotice -PathType Leaf)) {
            $sourceNotice = Join-Path $PSScriptRoot '..\crates\ime-core\data\NOTICE.txt'
        }
        if (-not $source) {
            $source = Join-Path $PSScriptRoot $dllName
            if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
                $source = Join-Path $PSScriptRoot "..\target\debug\$dllName"
            }
        }
        if ([IO.Path]::GetFileName($source) -ne $dllName) { throw "Expected $dllName." }
    }
    foreach ($pair in @(@($source, $installed), @($sourceNotice, $notice))) {
        $file = Get-Item -LiteralPath $pair[0]
        if ($file.PSIsContainer -or $file.Length -eq 0 -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Invalid input file: $file"
        }
        $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
        if ($pair[1] -eq $installed -and $ExpectedHash -and $ExpectedHash -ne $hash) {
            throw 'The DLL changed after the update was requested. Try again.'
        }
        [pscustomobject]@{
            Source = $file.FullName
            Path = $pair[1]
            Hash = $hash
            Backup = "$($pair[1]).previous"
        }
    }
}

function Assert-SallosRetainedPayload {
    # An installer migration can leave the development files unregistered.
    # Accept a complete pair, with at most one complete rollback pair.
    Assert-SallosPath $folder -Directory
    $files = @(Get-ChildItem -LiteralPath $folder -Force)
    $allowed = @($installed, $notice, "$installed.previous", "$notice.previous")
    if ($files.Count -notin @(2, 4) -or -not [IO.File]::Exists($installed) -or -not [IO.File]::Exists($notice)) {
        throw "Incomplete or unexpected development backup in $folder. All files were retained."
    }
    foreach ($file in $files) {
        if ($file.FullName -notin $allowed -or $file.PSIsContainer -or $file.LinkType -or $file.Length -eq 0) {
            throw "Unexpected item in development backup: $($file.FullName). All files were retained."
        }
        Assert-SallosPath $file.FullName
    }
}

function Update-SallosFiles($Payload, [switch]$Restore) {
    $id = [Guid]::NewGuid().ToString('N')
    $oldHash = (Get-FileHash -LiteralPath $installed -Algorithm SHA256).Hash
    # Reinstalling the same payload should keep the last distinct rollback pair.
    if ($oldHash -eq $Payload[0].Hash -and (Get-FileHash -LiteralPath $notice -Algorithm SHA256).Hash -eq $Payload[1].Hash) {
        $status = Get-SallosStatus
        try {
            if ($Restore -or -not $status.ProfileRegistered -or -not $status.KeyboardRegistered) { Invoke-SallosRegistration }
            Assert-SallosRegistration $oldHash
        } catch {
            if ($Restore -and (Get-SallosServer) -eq $installed) { Invoke-SallosRegistration -Remove }
            throw
        }
        Write-Host 'The current payload is already installed. Retained the previous backup.'
        return
    }
    $refresh = $false
    $committed = $false
    $moved = @()
    try {
        # Stage and verify both files before moving the live names.
        foreach ($item in $Payload) {
            $stage = "$($item.Path).stage-$id"
            [IO.File]::Copy($item.Source, $stage)
            Assert-SallosPath $stage
            if ((Get-FileHash -LiteralPath $stage -Algorithm SHA256).Hash -ne $item.Hash) {
                throw "Staging verification failed for $stage."
            }
        }
        # Renaming lets processes with a mapped DLL continue using their old image.
        foreach ($item in $Payload) {
            if ([IO.File]::Exists($item.Backup)) { [IO.File]::Move($item.Backup, "$($item.Path).retired-$id") }
            [IO.File]::Move($item.Path, $item.Backup)
            $moved += $item.Path
            [IO.File]::Move("$($item.Path).stage-$id", $item.Path)
        }
        $refresh = $true
        Invoke-SallosRegistration
        Assert-SallosRegistration $Payload[0].Hash
        $committed = $true
    } catch {
        $failure = $_
        if ($Restore -and $refresh -and (Get-SallosServer) -eq $installed) { Invoke-SallosRegistration -Remove }
        foreach ($item in $Payload) {
            $stage = "$($item.Path).stage-$id"
            $retired = "$($item.Path).retired-$id"
            if ($item.Path -in $moved) {
                if ([IO.File]::Exists($item.Path)) { [IO.File]::Move($item.Path, $stage) }
                [IO.File]::Move($item.Backup, $item.Path)
            }
            if ([IO.File]::Exists($retired)) { [IO.File]::Move($retired, $item.Backup) }
        }
        if ($refresh -and -not $Restore) {
            Invoke-SallosRegistration
            Assert-SallosRegistration $oldHash
        }
        throw $failure
    } finally {
        foreach ($item in $Payload) {
            $suffix = if ($committed) { 'retired' } else { 'stage' }
            $file = "$($item.Path).$suffix-$id"
            try { [IO.File]::Delete($file) }
            catch { Write-Warning "A running host still holds $file. Close that application and rerun cleanup." }
        }
    }
}

function Remove-SallosFiles {
    foreach ($path in @($installed, $notice, "$installed.previous", "$notice.previous")) {
        if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path }
    }
    foreach ($file in (Get-ChildItem -LiteralPath $folder -File -Force)) {
        if ($file.Name -match '^(sallos_ime_tsf\.dll|NOTICE\.txt)\.(retired|stage)-[a-f0-9]{32}$') {
            Assert-SallosPath $file.FullName
            Remove-Item -LiteralPath $file.FullName
        }
    }
    if (-not (Get-ChildItem -LiteralPath $folder -Force)) { [IO.Directory]::Delete($folder) }
}

function Set-SallosEnabled([bool]$Enabled) {
    # Current user only. Never set ILOT_DEFPROFILE, ILOT_DEFUSER or ILOT_CLEANINSTALL.
    if (-not ('SallosIME.InputProfiles' -as [type])) {
        Add-Type -Namespace SallosIME -Name InputProfiles -MemberDefinition @"
[System.Runtime.InteropServices.DefaultDllImportSearchPaths(System.Runtime.InteropServices.DllImportSearchPath.System32)]
[System.Runtime.InteropServices.DllImport("input.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode, ExactSpelling = true)]
public static extern bool InstallLayoutOrTip(string profiles, uint flags);
"@
    }
    $flags = if ($Enabled) { 0 } else { 1 }
    if (-not [SallosIME.InputProfiles]::InstallLayoutOrTip("0x0804:$clsid$profileId", $flags)) {
        throw 'Windows failed to change the SallosIME input profile.'
    }
}

if ($Action -eq 'Status') { Get-SallosStatus; return }
$existing = Get-SallosServer
$kind = Get-SallosInstallationKind $existing
if ($Action -in @('Enable', 'Disable')) {
    if (-not $PSCmdlet.ShouldProcess("SallosIME x64 $clsid", $Action)) { return }
    if ($Action -eq 'Enable' -and (-not $existing -or -not (Test-Path -LiteralPath $existing -PathType Leaf))) {
        throw 'Install the SallosIME text service first.'
    }
    Set-SallosEnabled ($Action -eq 'Enable')
    Get-SallosStatus
    return
}
if ($kind -eq 'Installer') {
    throw 'This copy is managed by Windows Setup. Run the latest SallosIME-Setup-<version>-x64.exe directly to update. For removal use Windows Settings > Installed apps.'
}
if ($kind -eq 'Other') { throw "Unrecognized SallosIME registration: $existing. Check its source before proceeding." }
if ($Action -eq 'Install' -and $kind -eq 'Development') { $Action = 'Update' }
$restoreBackup = $Action -eq 'Install' -and $kind -eq 'Unregistered' -and (Test-Path -LiteralPath $folder)
$operation = if ($restoreBackup) { 'Restore development registration' } else { $Action }
if (-not $PSCmdlet.ShouldProcess($installed, $operation)) { return }

$user = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $user.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Machine changes require an elevated x64 PowerShell session.'
}

if ($restoreBackup) {
    Assert-SallosRetainedPayload
} elseif (Test-Path -LiteralPath $folder) {
    Assert-SallosPath $folder -Directory
    foreach ($file in @($installed, $notice, "$installed.previous", "$notice.previous")) {
        if (Test-Path -LiteralPath $file) { Assert-SallosPath $file }
    }
}
if ($restoreBackup -or $Action -in @('Update', 'Rollback')) {
    if (-not $restoreBackup -and ($existing -ne $installed -or -not [IO.File]::Exists($installed) -or -not [IO.File]::Exists($notice))) {
        throw 'A complete SallosIME development installation is required.'
    }
    $payload = @(Get-SallosPayload)
    $lock = [IO.FileStream]::new((Join-Path $folder '.update.lock'), [IO.FileMode]::CreateNew, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None, 4096, [IO.FileOptions]::DeleteOnClose)
    try {
        if ((Get-SallosServer) -ne $existing) { throw 'The registered server changed. Retry setup.' }
        $wasEnabled = (Get-SallosStatus).CurrentUserEnabled
        try { Update-SallosFiles $payload -Restore:$restoreBackup }
        finally {
            $current = Get-SallosStatus
            if ($current.Server -eq $installed -and $current.ProfileRegistered -and $current.CurrentUserEnabled -ne $wasEnabled) {
                Set-SallosEnabled $wasEnabled
            }
        }
    } finally { $lock.Dispose() }
} elseif ($Action -eq 'Install') {
    if ($existing -or (Test-Path -LiteralPath $folder)) {
        throw "An installation already exists. Use Update or check $folder."
    }
    $payload = @(Get-SallosPayload)
    New-Item -ItemType Directory -Path $folder | Out-Null
    Assert-SallosPath $folder -Directory
    try {
        foreach ($item in $payload) {
            [IO.File]::Copy($item.Source, $item.Path)
            Assert-SallosPath $item.Path
            if ((Get-FileHash -LiteralPath $item.Path -Algorithm SHA256).Hash -ne $item.Hash) {
                throw "Copied file failed SHA-256 verification: $($item.Path)"
            }
        }
        Invoke-SallosRegistration
        Assert-SallosRegistration $payload[0].Hash
    } catch {
        if ((Get-SallosServer) -eq $installed) { Invoke-SallosRegistration -Remove }
        Remove-SallosFiles
        throw
    }
} else {
    if (-not (Test-Path -LiteralPath $folder)) {
        if ($existing) { throw "Missing $installed. Restore the matching DLL before unregistering." }
        Get-SallosStatus
        return
    }
    if ($existing) {
        Invoke-SallosRegistration -Remove
        if (Get-SallosServer) { throw 'COM registration remains. Files were retained.' }
    }
    Remove-SallosFiles
}
Get-SallosStatus
