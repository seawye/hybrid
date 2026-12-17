<#
.SYNOPSIS
Signs hybrid.exe in the Windows archives of a release build, before it is published.

.DESCRIPTION
The signing job of the release workflow runs this script on a Windows runner with the code
signing certificate in Certum SimplySign (SimplySign Desktop, logged in). For every
hybrid-*-windows-*.zip archive in -ArchiveDir it

  1. signs hybrid.exe in the archive with signtool (SHA-256 file digest, RFC 3161
     timestamp from Certum) and verifies the signature (signtool verify /pa),
  2. packs the archive again with the same layout and replaces the bare executable of the
     archive (hybrid-*-windows-*.exe, named like the archive) with the signed hybrid.exe,

in place. Files of a published release are never replaced: signing happens only in the
workflow, before the release, its checksums, attestations and signatures are made.

An archive whose hybrid.exe already has a valid signature is left as it is (its bare
executable is still replaced if that one is unsigned), so the script can run again after a
failure.

Steps and prerequisites: docs/development.md, "Signing the Windows build".

.PARAMETER ArchiveDir
A folder with hybrid-*-windows-*.zip archives (and their hybrid-*-windows-*.exe) to sign
in place.

.PARAMETER CertificateSubject
Part of the certificate's subject (e.g. the owner's name); exactly one matching code signing
certificate with a private key must be in the user's certificate store.

.PARAMETER Thumbprint
The certificate's SHA-1 thumbprint, instead of -CertificateSubject.

.PARAMETER Repository
The GitHub repository (owner/name), named in the signature.

.PARAMETER TimestampUrl
The RFC 3161 timestamp server.

.PARAMETER SignTool
Path to signtool.exe; by default it is searched on PATH and in the Windows SDK.

.PARAMETER WorkDir
Where the archives are unpacked and packed; by default a new folder in %TEMP%.

.EXAMPLE
.\scripts\release\sign-windows.ps1 -ArchiveDir dist -CertificateSubject 'Open Source Developer'
#>
# Write-Host on purpose: an interactive script with coloured messages, no pipeline output.
[Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSAvoidUsingWriteHost', '')]
[CmdletBinding(DefaultParameterSetName = 'Subject')]
param(
    [Parameter(Mandatory = $true)]
    [string] $ArchiveDir,

    [Parameter(Mandatory = $true, ParameterSetName = 'Subject')]
    [string] $CertificateSubject,

    [Parameter(Mandatory = $true, ParameterSetName = 'Thumbprint')]
    [string] $Thumbprint,

    [string] $Repository = 'seawye/hybrid',

    [string] $TimestampUrl = 'http://time.certum.pl',

    [string] $SignTool,

    [string] $WorkDir
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Write-Step([string] $Message) {
    Write-Host "==> $Message" -ForegroundColor Cyan
}

function Exit-WithFix([string] $Problem, [string] $Fix) {
    Write-Host "ERROR: $Problem" -ForegroundColor Red
    Write-Host "  Fix: $Fix" -ForegroundColor Yellow
    exit 1
}

# Runs a native program and fails on a non-zero exit code.
function Invoke-Native([string] $Program, [string[]] $Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$([IO.Path]::GetFileName($Program)) failed (exit code $LASTEXITCODE): $($Arguments -join ' ')"
    }
}

function Find-SignTool([string] $SignTool) {
    if ($SignTool) {
        if (Test-Path -LiteralPath $SignTool) { return (Resolve-Path -LiteralPath $SignTool).Path }
        Exit-WithFix "signtool not found at $SignTool." 'Pass the full path to signtool.exe with -SignTool, or leave it out to search the Windows SDK.'
    }
    $onPath = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($onPath) { return $onPath.Source }
    $arch = if ([Environment]::Is64BitOperatingSystem) { 'x64' } else { 'x86' }
    $kits = @(${env:ProgramFiles(x86)}, $env:ProgramFiles) | Where-Object { $_ } |
        ForEach-Object { Join-Path $_ 'Windows Kits\10\bin' } | Where-Object { Test-Path -LiteralPath $_ }
    $found = $kits | ForEach-Object { Get-ChildItem -LiteralPath $_ -Directory -ErrorAction SilentlyContinue } |
        Where-Object { $_.Name -match '^\d+(\.\d+)+$' } |
        Sort-Object { [version] $_.Name } -Descending |
        ForEach-Object { Join-Path $_.FullName "$arch\signtool.exe" } |
        Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    if ($found) { return $found }
    Exit-WithFix 'signtool.exe (Windows SDK) not found.' 'Install the Windows SDK with "Windows SDK Signing Tools for Desktop Apps" (winget install Microsoft.WindowsSDK.10.0.26100, or the Visual Studio Installer), or pass -SignTool <path>.'
}

function Find-Certificate([string] $CertificateSubject, [string] $Thumbprint) {
    $codeSigning = '1.3.6.1.5.5.7.3.3'
    $all = @(Get-ChildItem Cert:\CurrentUser\My | Where-Object {
        $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date) -and
        ($_.EnhancedKeyUsageList | Where-Object { $_.ObjectId -eq $codeSigning })
    })
    if ($Thumbprint) {
        $wanted = ($Thumbprint -replace '\s', '').ToUpperInvariant()
        $match = @($all | Where-Object { $_.Thumbprint -eq $wanted })
        $what = "with the thumbprint $wanted"
    }
    else {
        $match = @($all | Where-Object { $_.Subject -like "*$CertificateSubject*" })
        $what = "whose subject contains '$CertificateSubject'"
    }
    if ($match.Count -eq 0) {
        $known = ($all | ForEach-Object { "    $($_.Thumbprint)  $($_.Subject)" }) -join "`n"
        if (-not $known) { $known = '    (none)' }
        Write-Host "Valid code signing certificates in Cert:\CurrentUser\My:`n$known"
        Exit-WithFix "No valid code signing certificate $what." 'Start SimplySign Desktop and log in (token code from the SimplySign app); the certificate then appears in the store. Otherwise check -CertificateSubject / -Thumbprint against the list above.'
    }
    if ($match.Count -gt 1) {
        $known = ($match | ForEach-Object { "    $($_.Thumbprint)  $($_.Subject)  (valid until $($_.NotAfter.ToString('yyyy-MM-dd')))" }) -join "`n"
        Write-Host "Matching certificates:`n$known"
        Exit-WithFix "More than one code signing certificate $what." 'Pick one with -Thumbprint <thumbprint> from the list above.'
    }
    $match[0]
}

# --- Prerequisites ---------------------------------------------------------------------------

# Windows PowerShell 5.1 has no $IsWindows (and runs only on Windows).
if ($PSVersionTable.PSEdition -eq 'Core' -and -not $IsWindows) {
    Exit-WithFix 'This script runs only on Windows.' 'Run it in PowerShell on the Windows PC with SimplySign Desktop.'
}

Write-Step 'Checking prerequisites'
if (-not (Test-Path -LiteralPath $ArchiveDir -PathType Container)) { Exit-WithFix "Folder $ArchiveDir not found." 'Pass the folder holding the Windows zip archives.' }
$signtoolExe = Find-SignTool $SignTool
Write-Host "  signtool:    $signtoolExe"
if (-not (Get-Process -Name 'SimplySign*' -ErrorAction SilentlyContinue)) {
    Exit-WithFix 'SimplySign Desktop is not running.' 'Start SimplySign Desktop and log in with your e-mail and the token code from the SimplySign app.'
}
$certificate = Find-Certificate $CertificateSubject $Thumbprint
Write-Host "  certificate: $($certificate.Subject)"
Write-Host "               thumbprint $($certificate.Thumbprint), valid until $($certificate.NotAfter.ToString('yyyy-MM-dd'))"

# --- Unpack ----------------------------------------------------------------------------------

if (-not $WorkDir) {
    $WorkDir = Join-Path ([IO.Path]::GetTempPath()) 'hybrid-sign-local'
}
if (Test-Path -LiteralPath $WorkDir) { Remove-Item -LiteralPath $WorkDir -Recurse -Force }
$unpack = Join-Path $WorkDir 'unpack'
$out = Join-Path $WorkDir 'signed'
New-Item -ItemType Directory -Path $unpack, $out -Force | Out-Null

$zips = @(Get-ChildItem -LiteralPath $ArchiveDir -Filter 'hybrid-*-windows-*.zip')
if ($zips.Count -eq 0) { Exit-WithFix "No hybrid-*-windows-*.zip in $ArchiveDir." 'Pass the folder holding the Windows zip archives.' }

# --- Sign and pack ---------------------------------------------------------------------------

# Puts the signed hybrid.exe of an archive under the name of its bare executable into $Out
# and returns its path.
function Copy-SignedExe([string] $Exe, [string] $Bare, [string] $Out) {
    $signedExe = Join-Path $Out ([IO.Path]::GetFileName($Bare))
    Copy-Item -LiteralPath $Exe -Destination $signedExe
    Write-Host "  bare executable replaced with the signed one: $signedExe"
    $signedExe
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
$changed = @()
foreach ($zip in $zips) {
    Write-Step "Signing $($zip.Name)"
    $dir = Join-Path $unpack $zip.BaseName
    [IO.Compression.ZipFile]::ExtractToDirectory($zip.FullName, $dir)
    # The layout of package.sh: one folder named like the archive holding hybrid.exe.
    $roots = @(Get-ChildItem -LiteralPath $dir -Force)
    if ($roots.Count -ne 1 -or -not $roots[0].PSIsContainer) { throw "$($zip.Name): expected one top-level folder." }
    $file = if ($zip.Name -like 'hybrid-embed-*') { 'hybrid.dll' } else { 'hybrid.exe' }
    $exe = Join-Path $roots[0].FullName $file
    if (-not (Test-Path -LiteralPath $exe)) { throw "$($zip.Name): $($roots[0].Name)\$file not found." }

    # The bare executable of the archive (package.sh), if the release has one.
    $bare = Join-Path $zip.DirectoryName "$($zip.BaseName).exe"
    if ((Get-AuthenticodeSignature -LiteralPath $exe).Status -eq 'Valid') {
        Write-Host "  $file is already signed; archive left as it is."
        if ((Test-Path -LiteralPath $bare) -and (Get-AuthenticodeSignature -LiteralPath $bare).Status -ne 'Valid') {
            $changed += Copy-SignedExe $exe $bare $out
        }
        continue
    }
    # The timestamp server and the cloud key answer over the network: a failed signing (signtool
    # leaves the file unchanged then) is tried again.
    for ($try = 1; ; $try++) {
        try {
            Invoke-Native $signtoolExe @('sign', '/sha1', $certificate.Thumbprint, '/fd', 'sha256',
                '/tr', $TimestampUrl, '/td', 'sha256', '/d', 'Hybrid', '/du', "https://github.com/$Repository", $exe)
            break
        } catch {
            if ($try -ge 4) { throw }
            Write-Host "  $($_.Exception.Message); trying again in $(20 * $try) s"
            Start-Sleep -Seconds (20 * $try)
        }
    }
    Invoke-Native $signtoolExe @('verify', '/pa', '/v', $exe)

    # Entries are written one by one with '/' as separator: CreateFromDirectory of Windows
    # PowerShell 5.1 (.NET Framework) writes '\', which the ZIP format does not allow and which
    # unzip on Linux and macOS turns into file names with backslashes.
    $signed = Join-Path $out $zip.Name
    $base = $dir.TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar
    $archive = [IO.Compression.ZipFile]::Open($signed, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($file in @(Get-ChildItem -LiteralPath $roots[0].FullName -Recurse -File -Force)) {
            $name = $file.FullName.Substring($base.Length).Replace('\', '/')
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $file.FullName, $name,
                [IO.Compression.CompressionLevel]::Optimal) | Out-Null
        }
    } finally {
        $archive.Dispose()
    }
    $changed += $signed
    Write-Host "  signed, verified and packed: $signed"
    if (Test-Path -LiteralPath $bare) { $changed += Copy-SignedExe $exe $bare $out }
}

foreach ($signed in $changed) { Copy-Item -LiteralPath $signed -Destination (Join-Path $ArchiveDir ([IO.Path]::GetFileName($signed))) -Force }
Write-Step "Done: $($changed.Count) file(s) in $ArchiveDir signed and verified"
