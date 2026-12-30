$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$api = '../stolby/build/api.jar'
if (!(Test-Path $api)) { & ../stolby/build.ps1; Set-Location $PSScriptRoot }
if ((Get-FileHash $api).Hash -ne 'B7156EAB567772F9FDAC0BF696B209111790C3F69149AB9A742E3DD030EC4B10') { throw 'Unexpected Spigot API SHA-256' }
New-Item -ItemType Directory -Force build | Out-Null
javac --release 21 -encoding UTF-8 -proc:none -cp $api -d build Probe.java
if ($LASTEXITCODE) { throw 'Probe compilation failed' }
jar cf build/Probe.jar -C build Probe.class plugin.yml
if ($LASTEXITCODE) { throw 'Probe packaging failed' }
