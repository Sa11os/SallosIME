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
$notice = Join-Path $folder 'NOTICE.txt'

function Get-SallosServer {
    $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($serverKey)
    if ($key) {
        try { return $key.GetValue('') } finally { $key.Dispose() }
    }
}

function Get-SallosStatus {
    $server = Get-SallosServer
    $currentHash = if (-not $WhatIfPreference -and $server -eq $installed -and [IO.File]::Exists($installed)) { (Get-FileHash -LiteralPath $installed -Algorithm SHA256).Hash }
    [pscustomobject]@{
        Server = $server
        DllPresent = [bool]($server -and (Test-Path -LiteralPath $server -PathType Leaf))
        ProfileRegistered = Test-Path -LiteralPath $profileKey
        KeyboardRegistered = Test-Path -LiteralPath $categoryKey
        CurrentUserEnabled = (Get-ItemProperty -LiteralPath ($profileKey -replace '^HKLM:', 'HKCU:') -Name Enable -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Enable) -eq 1
        Sha256 = $currentHash
        BackupAvailable = [IO.File]::Exists("$installed.previous") -and [IO.File]::Exists("$notice.previous")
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

function Update-SallosFiles($Payload) {
    $id = [Guid]::NewGuid().ToString('N')
    $oldHash = (Get-FileHash -LiteralPath $installed -Algorithm SHA256).Hash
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
        foreach ($item in $Payload) {
            $stage = "$($item.Path).stage-$id"
            $retired = "$($item.Path).retired-$id"
            if ($item.Path -in $moved) {
                if ([IO.File]::Exists($item.Path)) { [IO.File]::Move($item.Path, $stage) }
                [IO.File]::Move($item.Backup, $item.Path)
            }
            if ([IO.File]::Exists($retired)) { [IO.File]::Move($retired, $item.Backup) }
        }
        if ($refresh) {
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

if ($Action -eq 'Status') { Get-SallosStatus; return }
if (-not $PSCmdlet.ShouldProcess("SallosIME x64 $clsid", $Action)) { return }
$existing = Get-SallosServer
if ($Action -in @('Enable', 'Disable')) {
    if ($Action -eq 'Enable' -and (-not $existing -or -not (Test-Path -LiteralPath $existing -PathType Leaf))) {
        throw 'Install the SallosIME text service first.'
    }
    # Current user only. Never set ILOT_DEFPROFILE, ILOT_DEFUSER or ILOT_CLEANINSTALL.
    if (-not ('SallosIME.InputProfiles' -as [type])) {
        Add-Type -Namespace SallosIME -Name InputProfiles -MemberDefinition @"
[System.Runtime.InteropServices.DefaultDllImportSearchPaths(System.Runtime.InteropServices.DllImportSearchPath.System32)]
[System.Runtime.InteropServices.DllImport("input.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode, ExactSpelling = true)]
public static extern bool InstallLayoutOrTip(string profiles, uint flags);
"@
    }
    $flags = if ($Action -eq 'Disable') { 1 } else { 0 }
    if (-not [SallosIME.InputProfiles]::InstallLayoutOrTip("0x0804:$clsid$profileId", $flags)) {
        throw "Windows failed to $Action the SallosIME input profile."
    }
    Get-SallosStatus
    return
}

$user = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $user.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Machine changes require an elevated x64 PowerShell session.'
}
if ($existing -and $existing -ne $installed) {
    throw "Another installation owns the text service: $existing. Use its uninstaller first."
}

if (Test-Path -LiteralPath $folder) {
    Assert-SallosPath $folder -Directory
    foreach ($file in @($installed, $notice, "$installed.previous", "$notice.previous")) {
        if (Test-Path -LiteralPath $file) { Assert-SallosPath $file }
    }
}
if ($Action -in @('Update', 'Rollback')) {
    if ($existing -ne $installed -or -not [IO.File]::Exists($installed) -or -not [IO.File]::Exists($notice)) {
        throw 'A complete SallosIME development installation is required.'
    }
    $payload = @(Get-SallosPayload)
    $lock = [IO.FileStream]::new((Join-Path $folder '.update.lock'), [IO.FileMode]::CreateNew, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None, 4096, [IO.FileOptions]::DeleteOnClose)
    try { Update-SallosFiles $payload } finally { $lock.Dispose() }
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
