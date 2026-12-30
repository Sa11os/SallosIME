#Requires -Version 5.1
[CmdletBinding()]
param(
    [switch]$ValidateOnly,
    [string]$Tag
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Get-UpdateRepository {
    $slug = $env:SALLOS_IME_REPOSITORY
    if (-not $slug -and (Get-Command git -ErrorAction SilentlyContinue)) {
        $origin = git config --default . --get remote.origin.url
        if ($origin -match '^(?:https://github\.com/|git@github\.com:|ssh://git@github\.com/)([^/]+/[^/]+)/?$') {
            $slug = $Matches[1] -replace '\.git$',''
        }
    }
    if ($slug -and ($slug -cnotmatch '\A(?=.{1,39}/)[A-Za-z0-9]+(?:-[A-Za-z0-9]+)*/(?!\.{1,2}\z)[A-Za-z0-9._-]{1,100}\z' -or $slug -match '\.git$')) {
        throw 'Invalid SALLOS_IME_REPOSITORY. Expected a GitHub owner/repository pair.'
    }
    return $slug
}

function Get-InnoCompiler {
    $candidates = @(
        (Get-Command ISCC.exe -ErrorAction SilentlyContinue | ForEach-Object { $_.Source })
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe')
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe')
    )
    $compiler = $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_ -PathType Leaf) } | Select-Object -First 1
    if (-not $compiler) { throw 'Install Inno Setup 6 or add ISCC.exe to PATH.' }
    return $compiler
}

function Set-VerifiedSignature([string]$Path, $Certificate) {
    $signature = Set-AuthenticodeSignature -LiteralPath $Path -Certificate $Certificate -HashAlgorithm SHA256
    if ($signature.Status -ne 'Valid') { throw "Signing failed for $Path. $($signature.StatusMessage)" }
    $verified = Get-AuthenticodeSignature -LiteralPath $Path
    if ($verified.Status -ne 'Valid' -or $verified.SignerCertificate.Thumbprint -ne $Certificate.Thumbprint) {
        throw "Signature verification failed for $Path."
    }
}

function Test-PortableZip([string]$Path, [string[]]$Members) {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($Path)
    try {
        if ($archive.Entries.Count -ne $Members.Count) { throw 'Unexpected ZIP contents.' }
        foreach ($item in $Members) {
            $entry = $archive.GetEntry([IO.Path]::GetFileName($item))
            if (-not $entry) { throw "File missing from ZIP: $item" }
            $stream = $entry.Open()
            try {
                $expected = (Get-FileHash -LiteralPath $item -Algorithm SHA256).Hash
                if ((Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne $expected) {
                    throw "ZIP verification failed: $item"
                }
            } finally { $stream.Dispose() }
        }
    } finally { $archive.Dispose() }
}

$root = Split-Path -Parent $PSScriptRoot
$originalRepo = $env:SALLOS_IME_REPOSITORY
$originalFxc = $env:GPUI_FXC_PATH
Push-Location -LiteralPath $root
try {
    $metadata = cargo metadata --offline --locked --no-deps --format-version 1
    if ($LASTEXITCODE) { throw 'Failed to read Cargo metadata.' }
    $meta = $metadata | ConvertFrom-Json
    $version = ($meta.packages | Where-Object { $_.name -eq 'sallos-ime' }).version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "Invalid release version: $version" }
    if ($Tag -and $Tag -cne "v$version") { throw "Expected tag v$version, got $Tag." }

    $iss = Join-Path $PSScriptRoot 'SallosIME.iss'
    $usage = Join-Path $PSScriptRoot 'Usage.md'
    $notice = Join-Path $root 'crates\ime-core\data\NOTICE.txt'
    $manager = Join-Path $PSScriptRoot 'Manage-Ime.ps1'
    foreach ($required in @($usage, $notice, $manager)) {
        if (-not (Test-Path -LiteralPath $required -PathType Leaf) -or (Get-Item -LiteralPath $required).Length -eq 0) {
            throw "Required release file missing or empty: $required"
        }
    }
    $fallback = Select-String -LiteralPath $iss -Pattern '^\s*#define AppVersion "([^"]+)"'
    if (-not $fallback -or $fallback.Matches[0].Groups[1].Value -ne $version) {
        throw "Synchronize AppVersion in SallosIME.iss with Cargo version $version."
    }
    $repository = Get-UpdateRepository
    $thumbprint = $env:SALLOS_IME_SIGNING_THUMBPRINT
    if ($thumbprint -and $thumbprint -notmatch '\A[a-f0-9]{40}\z') {
        throw 'SALLOS_IME_SIGNING_THUMBPRINT must be a 40-character certificate thumbprint.'
    }
    $sourceText = [IO.File]::ReadAllText($iss)
    foreach ($component in @('sallos-ime-server.exe','sallos-ime.exe','sallos_ime_tsf.dll','SallosIME.ico')) {
        if (-not $sourceText.Contains($component)) { throw "Missing installer component: $component" }
    }
    if (-not (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'SallosIME.ico') -PathType Leaf)) { throw 'Missing icon.' }
    if (-not ($meta.packages | Where-Object { $_.name -eq 'sallos-ime-server' })) { throw 'Missing input service package.' }
    if ($ValidateOnly) { return $version }

    if ($thumbprint) {
        $certificate = Get-ChildItem -Path 'Cert:\CurrentUser\My' -CodeSigningCert |
            Where-Object { $_.Thumbprint -eq $thumbprint -and $_.HasPrivateKey } |
            Select-Object -First 1
        if (-not $certificate) { throw 'Requested code signing certificate with private key is unavailable.' }
    } else {
        Write-Warning 'Unsigned developer build. Windows can block unsigned input methods.'
    }
    $iscc = Get-InnoCompiler
    if (-not $env:GPUI_FXC_PATH) {
        $sdk = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
        $env:GPUI_FXC_PATH = Get-ChildItem -Path "$sdk\*\x64\fxc.exe" -File -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
    }
    $env:SALLOS_IME_REPOSITORY = $repository
    if (-not $repository) { Write-Warning 'Building offline. Set SALLOS_IME_REPOSITORY to enable updates.' }

    $triple = 'x86_64-pc-windows-msvc'
    & cargo build --release --locked --target $triple --package sallos-ime --package sallos-ime-tsf --package sallos-ime-server
    if ($LASTEXITCODE) { throw 'Release build failed.' }
    $exe = Join-Path $meta.target_directory "$triple\release\sallos-ime.exe"
    $engine = Join-Path $meta.target_directory "$triple\release\sallos-ime-server.exe"
    $dll = Join-Path $meta.target_directory "$triple\release\sallos_ime_tsf.dll"
    $releaseDir = Join-Path $root "dist\releases\v$version"
    $setupName = "SallosIME-Setup-$version-x64.exe"
    $setup = Join-Path $releaseDir $setupName
    $zip = Join-Path $releaseDir "SallosIME-$version-win-x64.zip"
    [void][IO.Directory]::CreateDirectory($releaseDir)
    # Sign private copies only. Cargo artifacts and tracked scripts stay unchanged.
    $stage = Join-Path ([IO.Path]::GetTempPath()) ("SallosIME-" + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $stage | Out-Null
    $staged = @()
    try {
        foreach ($source in @($exe, $dll, $manager, $engine)) {
            $dest = Join-Path $stage ([IO.Path]::GetFileName($source))
            [IO.File]::Copy($source, $dest)
            $staged += $dest
            if ($thumbprint) { Set-VerifiedSignature -Path $dest -Certificate $certificate }
        }
        & $iscc "/DAppVersion=$version" "/DAppSource=$($staged[0])" "/DTsfSource=$($staged[1])" "/DManagerSource=$($staged[2])" "/DEngineSource=$($staged[3])" "/DNoticeSource=$notice" "/O$releaseDir" $iss
        if ($LASTEXITCODE -or -not (Test-Path -LiteralPath $setup -PathType Leaf)) {
            throw 'Inno Setup installer build failed.'
        }
        if ($thumbprint) { Set-VerifiedSignature -Path $setup -Certificate $certificate }
        $members = $staged + @($notice, $usage)
        Compress-Archive -LiteralPath $members -DestinationPath $zip -CompressionLevel Optimal -Force
        Test-PortableZip -Path $zip -Members $members
    } finally {
        foreach ($file in $staged) { [IO.File]::Delete($file) }
        [IO.Directory]::Delete($stage)
    }
    $sums = foreach ($file in @($setup, $zip)) {
        "$((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash)  $([IO.Path]::GetFileName($file))"
    }
    $sums | Set-Content -LiteralPath (Join-Path $releaseDir 'SHA256SUMS.txt') -Encoding Ascii

    $latest = Join-Path $root 'dist\latest'
    [void][IO.Directory]::CreateDirectory($latest)
    Copy-Item -LiteralPath $setup -Destination $latest -Force
    $sums[0] | Set-Content -LiteralPath (Join-Path $latest 'SHA256SUMS.txt') -Encoding Ascii
    Get-ChildItem -LiteralPath $latest -File | Where-Object {
        $_.Name -match '^SallosIME-Setup-\d+\.\d+\.\d+-x64\.exe$' -and $_.Name -ne $setupName
    } | ForEach-Object { Remove-Item -LiteralPath $_.FullName }
    Write-Host "SallosIME v$version ready in $releaseDir"
    $sums
} finally {
    $env:SALLOS_IME_REPOSITORY = $originalRepo
    $env:GPUI_FXC_PATH = $originalFxc
    Pop-Location
}
