<#
.SYNOPSIS
    Automated Hybrid server & Bukkit/Paper plugin smoke-test runner (Windows PowerShell 5.1+).
.DESCRIPTION
    Launches a prebuilt Hybrid server (.jar or hybrid.exe) in -ServerDir with whatever plugins
    are placed in plugins/, measures startup time and peak RAM, exercises core admin commands
    (hybrid status, paper version, paper dumpplugins, tps, mspt, voice status), stops the server
    cleanly, and prints a structured OK / WARN / FAIL report.
.EXAMPLE
    .\plugin-test.ps1 -ServerDir "C:\Users\User\Desktop\lapp\ядро" -Jar "server.jar"
#>
param(
    [string]$ServerDir = (Split-Path -Parent $MyInvocation.MyCommand.Path),
    [string]$Jar = "server.jar",
    [int]$StartupTimeoutSec = 120,
    [int]$ShutdownTimeoutSec = 30
)

$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

$resolvedDir = (Resolve-Path -LiteralPath $ServerDir).Path
$jarPath = Join-Path $resolvedDir $Jar
$exePath = Join-Path $resolvedDir "hybrid.exe"

if (Test-Path -LiteralPath $jarPath) {
    $fileName = "java"
    $arguments = "-Xms512M -Xmx2G -jar `"$jarPath`" nogui"
    $launchDesc = "java -jar $Jar"
} elseif (Test-Path -LiteralPath $exePath) {
    $fileName = $exePath
    $arguments = ""
    $launchDesc = "hybrid.exe"
} else {
    Write-Error "Neither $jarPath nor $exePath exists in $resolvedDir."
    exit 1
}

$eulaPath = Join-Path $resolvedDir "eula.txt"
if (!(Test-Path -LiteralPath $eulaPath)) {
    Set-Content -LiteralPath $eulaPath -Value "eula=true" -Encoding UTF8
}

Write-Host "=== Hybrid Plugin Smoke Test ===" -ForegroundColor Cyan
Write-Host "ServerDir : $resolvedDir"
Write-Host "Launch    : $launchDesc"

$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $fileName
$psi.Arguments = $arguments
$psi.WorkingDirectory = $resolvedDir
$psi.UseShellExecute = $false
$psi.RedirectStandardInput = $true
$psi.RedirectStandardOutput = $true
$psi.RedirectStandardError = $true
$psi.StandardOutputEncoding = [System.Text.Encoding]::UTF8
$psi.StandardErrorEncoding = [System.Text.Encoding]::UTF8

$proc = New-Object System.Diagnostics.Process
$proc.StartInfo = $psi

$sw = [System.Diagnostics.Stopwatch]::StartNew()
[void]$proc.Start()

$captured = New-Object System.Collections.Generic.List[string]
$outTask = $proc.StandardOutput.ReadLineAsync()
$errTask = $proc.StandardError.ReadLineAsync()

$ready = $false
$peakRamMb = 0.0

function Drain-Tasks {
    param([ref]$OutT, [ref]$ErrT, [System.Collections.Generic.List[string]]$Buf, [ref]$IsReady)
    while ($null -ne $OutT.Value -and $OutT.Value.IsCompleted) {
        $line = $OutT.Value.Result
        if ($null -eq $line) {
            $OutT.Value = $null
            break
        }
        $Buf.Add($line)
        if ($line -match "Done \(([0-9.]+)s\)!") { $IsReady.Value = $true }
        $OutT.Value = $proc.StandardOutput.ReadLineAsync()
    }
    while ($null -ne $ErrT.Value -and $ErrT.Value.IsCompleted) {
        $line = $ErrT.Value.Result
        if ($null -eq $line) {
            $ErrT.Value = $null
            break
        }
        $Buf.Add($line)
        if ($line -match "Done \(([0-9.]+)s\)!") { $IsReady.Value = $true }
        $ErrT.Value = $proc.StandardError.ReadLineAsync()
    }
}

while (!$proc.HasExited -and $sw.Elapsed.TotalSeconds -lt $StartupTimeoutSec) {
    Drain-Tasks ([ref]$outTask) ([ref]$errTask) $captured ([ref]$ready)
    try {
        $proc.Refresh()
        $mb = $proc.WorkingSet64 / 1MB
        if ($mb -gt $peakRamMb) { $peakRamMb = $mb }
    } catch {}
    if ($ready) { break }
    Start-Sleep -Milliseconds 150
}

$startupSec = [Math]::Round($sw.Elapsed.TotalSeconds, 2)

if ($ready -and !$proc.HasExited) {
    $commands = @(
        "hybrid status",
        "paper version",
        "paper dumpplugins",
        "tps",
        "mspt",
        "voice status"
    )
    foreach ($cmd in $commands) {
        $proc.StandardInput.WriteLine($cmd)
        $proc.StandardInput.Flush()
        Start-Sleep -Milliseconds 600
        Drain-Tasks ([ref]$outTask) ([ref]$errTask) $captured ([ref]$ready)
    }
    $proc.StandardInput.WriteLine("stop")
    $proc.StandardInput.Flush()

    $stopSw = [System.Diagnostics.Stopwatch]::StartNew()
    while (!$proc.HasExited -and $stopSw.Elapsed.TotalSeconds -lt $ShutdownTimeoutSec) {
        Drain-Tasks ([ref]$outTask) ([ref]$errTask) $captured ([ref]$ready)
        Start-Sleep -Milliseconds 150
    }
}

if (!$proc.HasExited) {
    Write-Warning "Server did not exit within timeout; killing process."
    try { $proc.Kill() } catch {}
}
$proc.WaitForExit()
Drain-Tasks ([ref]$outTask) ([ref]$errTask) $captured ([ref]$ready)

$logFile = Join-Path $resolvedDir "plugin-test-last.log"
Set-Content -LiteralPath $logFile -Value $captured -Encoding UTF8

# Analyze output
$enabledPlugins = New-Object System.Collections.Generic.List[string]
$failedPlugins = New-Object System.Collections.Generic.List[string]
$errors = New-Object System.Collections.Generic.List[string]
$warnings = New-Object System.Collections.Generic.List[string]
$watchdogHit = $false

foreach ($l in $captured) {
    if ($l -match "Enabling ([A-Za-z0-9_\-.+]+)") {
        if (!$enabledPlugins.Contains($Matches[1])) { $enabledPlugins.Add($Matches[1]) }
    }
    if ($l -match "Could not load ([^:]+): (.+)") {
        $failedPlugins.Add("$($Matches[1]) -> $($Matches[2])")
    }
    if ($l -match "/ERROR\]|ERROR:") {
        $errors.Add($l)
    }
    if ($l -match "/WARN\]") {
        $warnings.Add($l)
    }
    if ($l -match "Watching Server|A single server tick took") {
        $watchdogHit = $true
    }
}

Write-Host ""
Write-Host "=== Summary ===" -ForegroundColor Cyan
Write-Host ("Boot status     : " + $(if ($ready) { "OK (${startupSec}s)" } else { "FAIL (did not reach Done)" })) -ForegroundColor $(if ($ready) { "Green" } else { "Red" })
Write-Host ("Exit code       : $($proc.ExitCode)")
Write-Host ("Peak RAM        : $([Math]::Round($peakRamMb, 1)) MiB")
Write-Host ("Watchdog hang   : " + $(if ($watchdogHit) { "FAIL" } else { "OK (none)" })) -ForegroundColor $(if ($watchdogHit) { "Red" } else { "Green" })
Write-Host ("Enabled plugins : $($enabledPlugins.Count)")
Write-Host ("Failed plugins  : $($failedPlugins.Count)") -ForegroundColor $(if ($failedPlugins.Count -eq 0) { "Green" } else { "Red" })
Write-Host ("Errors / Warns  : $($errors.Count) errors, $($warnings.Count) warnings")
Write-Host ("Full log saved  : $logFile")

if ($failedPlugins.Count -gt 0) {
    Write-Host ""
    Write-Host "Failed plugins:" -ForegroundColor Red
    foreach ($fp in $failedPlugins) { Write-Host "  [FAIL] $fp" -ForegroundColor Red }
}

if (!$ready -or $watchdogHit -or $failedPlugins.Count -gt 0) {
    exit 1
}
exit 0
