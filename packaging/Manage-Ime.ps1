#Requires -Version 5.1
# Development / ZIP installation. The Inno installer owns its own directory.
[CmdletBinding(SupportsShouldProcess)]
param(
    [ValidateSet('Install', 'Update', 'Uninstall', 'Enable', 'Disable', 'Status')]
    [string]$Action = 'Status',
    [string]$DllPath,
    [ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedHash,
    [ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$EngineHash,
    [ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$DesktopHash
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
$engine = Join-Path $folder 'sallos-ime-server.exe'
$desktop = Join-Path $folder 'sallos-ime.exe'
$managedFiles = @($installed, $notice, $engine, $desktop)

function Get-SallosImageHash([string]$Path) {
    if (-not [IO.File]::Exists($Path)) { return }
    $stream = [IO.File]::OpenRead($Path)
    try { return (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash }
    finally { $stream.Dispose() }
}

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
    $currentEngineHash = $null
    $currentDesktopHash = $null
    if ($present -and $kind -in @('Development', 'Installer')) {
        $dir = Split-Path -Parent $server
        $currentEngineHash = Get-SallosImageHash (Join-Path $dir 'sallos-ime-server.exe')
        $currentDesktopHash = Get-SallosImageHash (Join-Path $dir 'sallos-ime.exe')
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
        EngineSha256 = $currentEngineHash
        DesktopSha256 = $currentDesktopHash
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
    $dir = Split-Path -Parent (Get-Item -LiteralPath $source).FullName
    foreach ($pair in @(@($source, $installed), @($sourceNotice, $notice), @((Join-Path $dir 'sallos-ime-server.exe'), $engine), @((Join-Path $dir 'sallos-ime.exe'), $desktop))) {
        $file = Get-Item -LiteralPath $pair[0]
        if ($file.PSIsContainer -or $file.Length -eq 0 -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Invalid input file: $file"
        }
        $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
        if (($pair[1] -eq $engine -and $EngineHash -and $EngineHash -ne $hash) -or
            ($pair[1] -eq $desktop -and $DesktopHash -and $DesktopHash -ne $hash)) {
            throw 'An executable changed after the update was requested.'
        }
        if ($pair[1] -eq $installed -and $ExpectedHash -and $ExpectedHash -ne $hash) {
            throw 'The DLL changed after the update was requested. Try again.'
        }
        [pscustomobject]@{
            Source = $file.FullName
            Path = $pair[1]
            Hash = $hash
            Original = $null
            Incoming = $null
        }
    }
}

function Get-SallosObsoleteFiles {
    # Legacy updates used both .previous and GUID-named staging/retired files.
    if (-not [IO.Directory]::Exists($folder)) { return }
    foreach ($file in (Get-ChildItem -LiteralPath $folder -Force)) {
        if ($file.Name -match '^(sallos_ime_tsf\.dll|NOTICE\.txt)\.(previous|(retired|stage)-[a-f0-9]{32})$') {
            Assert-SallosPath $file.FullName
            $file.FullName
        }
    }
}

function Assert-SallosRetainedPayload {
    Assert-SallosPath $folder -Directory
    $allowed = $managedFiles + @(Get-SallosObsoleteFiles)
    if (-not [IO.File]::Exists($installed) -or -not [IO.File]::Exists($notice)) {
        throw "Incomplete development installation in $folder. All files were retained."
    }
    foreach ($file in (Get-ChildItem -LiteralPath $folder -Force)) {
        if ($file.FullName -notin $allowed -or $file.PSIsContainer -or $file.LinkType) {
            throw "Unexpected item in development installation: $($file.FullName). All files were retained."
        }
        Assert-SallosPath $file.FullName
    }
}

function Open-SallosExclusive([string]$Path) {
    # Windows may keep the image mapped briefly after the host closes.
    for ($attempt = 0; $attempt -le 3; $attempt++) {
        try {
            return [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
        } catch {
            if ($attempt -eq 3) {
                throw "Exclusive access failed for $Path. Switch to another keyboard, close applications using SallosIME and retry. $($_.Exception.Message)"
            }
            Start-Sleep -Milliseconds 100
        }
    }
}

function Write-SallosPayload($Payload, [switch]$Restore) {
    # Keep all files exclusive through writes and verification. The previous
    # bytes live only in memory. No live DLL is renamed out from under a host.
    $streams = @{}
    $changed = @()
    try {
        foreach ($item in $Payload) {
            $streams[$item.Path] = Open-SallosExclusive $item.Path
        }
        foreach ($item in $Payload) {
            $stream = $streams[$item.Path]
            if (-not $Restore) {
                $copy = [IO.MemoryStream]::new()
                try {
                    $stream.CopyTo($copy)
                    $item.Original = $copy.ToArray()
                } finally { $copy.Dispose() }
            }
            $bytes = if ($Restore) { ,$item.Original } else { ,$item.Incoming }
            $stream.Position = 0
            $changed += $item
            $stream.Write($bytes, 0, $bytes.Length)
            $stream.SetLength($bytes.Length)
            $stream.Flush($true)
            if (-not $Restore) {
                $stream.Position = 0
                if ((Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne $item.Hash) {
                    throw "Copied file failed SHA-256 verification: $($item.Path)"
                }
            }
        }
    } catch {
        if (-not $Restore) {
            foreach ($item in $changed) {
                $stream = $streams[$item.Path]
                $stream.Position = 0
                $stream.Write($item.Original, 0, $item.Original.Length)
                $stream.SetLength($item.Original.Length)
                $stream.Flush($true)
            }
        }
        throw
    } finally {
        foreach ($stream in $streams.Values) { $stream.Dispose() }
    }
}

function Update-SallosFiles($Payload, [switch]$Restore) {
    foreach ($item in $Payload) {
        $item.Incoming = [IO.File]::ReadAllBytes($item.Source)
        $check = [IO.MemoryStream]::new($item.Incoming)
        try {
            if ((Get-FileHash -InputStream $check -Algorithm SHA256).Hash -ne $item.Hash) {
                throw 'The payload changed during the update. Retry setup.'
            }
        } finally { $check.Dispose() }
    }
    $oldHash = (Get-FileHash -LiteralPath $installed -Algorithm SHA256).Hash
    Write-SallosPayload $Payload
    try {
        Invoke-SallosRegistration
        Assert-SallosRegistration $Payload[0].Hash
    } catch {
        $failure = $_
        if ($Restore -and (Get-SallosServer) -eq $installed) { Invoke-SallosRegistration -Remove }
        Write-SallosPayload $Payload -Restore
        if (-not $Restore) {
            Invoke-SallosRegistration
            Assert-SallosRegistration $oldHash
        }
        throw $failure
    }
    foreach ($old in (Get-SallosObsoleteFiles)) {
        [IO.File]::Delete($old)
    }
}

function Remove-SallosFiles {
    foreach ($path in ($managedFiles + @(Get-SallosObsoleteFiles))) {
        if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path }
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
$restoreRegistration = $Action -eq 'Install' -and $kind -eq 'Unregistered' -and (Test-Path -LiteralPath $folder)
$operation = if ($restoreRegistration) { 'Restore development registration' } else { $Action }
if (-not $PSCmdlet.ShouldProcess($installed, $operation)) { return }

$user = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $user.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Machine changes require an elevated x64 PowerShell session.'
}

if ($restoreRegistration) {
    Assert-SallosRetainedPayload
} elseif (Test-Path -LiteralPath $folder) {
    Assert-SallosPath $folder -Directory
    foreach ($file in $managedFiles) {
        if (Test-Path -LiteralPath $file) { Assert-SallosPath $file }
    }
}
if ([IO.File]::Exists($setupDll)) {
    throw 'An installer-managed DLL remains in Program Files. Finish removing it before changing the development copy.'
}
foreach ($path in ($managedFiles + @(Get-SallosObsoleteFiles))) {
    if ([IO.File]::Exists($path)) { (Open-SallosExclusive $path).Dispose() }
}
if ($restoreRegistration -or $Action -eq 'Update') {
    if (-not $restoreRegistration -and ($existing -ne $installed -or -not [IO.File]::Exists($installed) -or -not [IO.File]::Exists($notice))) {
        throw 'A complete SallosIME development installation is required.'
    }
    $payload = @(Get-SallosPayload)
    $lock = [IO.FileStream]::new((Join-Path $folder '.update.lock'), [IO.FileMode]::CreateNew, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None, 4096, [IO.FileOptions]::DeleteOnClose)
    try {
        if ((Get-SallosServer) -ne $existing) { throw 'The registered server changed. Retry setup.' }
        $wasEnabled = (Get-SallosStatus).CurrentUserEnabled
        # Pre-Server installations contain only the DLL and NOTICE. Reserve
        # new protected paths, and roll back only files created by this update.
        $created = @()
        try {
            foreach ($extra in @($engine,$desktop)) {
                if (-not [IO.File]::Exists($extra)) {
                    [IO.File]::Open($extra, [IO.FileMode]::CreateNew, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None).Dispose()
                    $created += $extra
                    Assert-SallosPath $extra
                }
            }
            Update-SallosFiles $payload -Restore:$restoreRegistration
        } catch {
            foreach ($added in $created) { [IO.File]::Delete($added) }
            throw
        }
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
