param(
    [Parameter(Mandatory=$true)][string]$BinaryDir,
    [Parameter(Mandatory=$true)][string]$Layer,
    [Parameter(Mandatory=$true)][string]$Destination
)
$ErrorActionPreference = 'Stop'
$BinaryDir = (Resolve-Path -LiteralPath $BinaryDir).Path
$Layer = (Resolve-Path -LiteralPath $Layer).Path
if ((Get-FileHash -LiteralPath $Layer).Hash -notin @('681D8B5B9828279822D0B61092FED7E24140D72A71C58F55A499347BE2F6C8A1', '3A961B22553AEDB0FD8E5F2D6071C62DF753370698C4CC8B5C3D408B9CBBA7E2')) {
    throw 'Expected pinned Hybrid Bukkit Layer 0.1.46 (7c5831c) or legacy 0.1.43 for x86_64 Windows.'
}
if ((Test-Path -LiteralPath $Destination) -and (Get-ChildItem -LiteralPath $Destination -Force)) {
    throw 'Use a new or empty directory. No existing server will be overwritten.'
}
$plugin = Join-Path $PSScriptRoot 'build/Stolby.jar'
if (!(Test-Path $plugin)) { throw 'Run build.ps1 first.' }
$plugins = Join-Path $Destination 'plugins'
New-Item -ItemType Directory -Force -Path (Join-Path $plugins 'Stolby') | Out-Null
Copy-Item -LiteralPath "$BinaryDir/hybrid.exe","$BinaryDir/THIRD-PARTY-LICENSES","$PSScriptRoot/../../LICENSE","$PSScriptRoot/../../NOTICE" -Destination $Destination
Copy-Item "$PSScriptRoot/server/*" -Recurse -Destination $Destination
Copy-Item -LiteralPath $plugin -Destination $plugins
Copy-Item -LiteralPath "$PSScriptRoot/resources/config.yml" -Destination "$plugins/Stolby"
tar.exe -xf $Layer -C $plugins
if ($LASTEXITCODE) { throw 'Cannot extract the layer.' }
Copy-Item -LiteralPath "$PSScriptRoot/openbukkit.toml" -Destination "$plugins/openbukkit/config.toml"
$practice = Join-Path $Destination 'practice'
New-Item -ItemType Directory -Force -Path $practice | Out-Null
Copy-Item -LiteralPath "$PSScriptRoot/test/smoke.py","$PSScriptRoot/test/targets.py" -Destination $practice
