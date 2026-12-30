$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
New-Item -ItemType Directory -Force build | Out-Null
$api = 'build/api.jar'
if (!(Test-Path $api)) {
  curl.exe -fsSL --retry 2 'https://hub.spigotmc.org/nexus/content/repositories/snapshots/org/spigotmc/spigot-api/1.21.8-R0.1-SNAPSHOT/spigot-api-1.21.8-R0.1-20250930.150928-11-shaded.jar' -o $api
  if ($LASTEXITCODE) { throw 'Spigot API download failed' }
}
if ((Get-FileHash $api).Hash -ne 'B7156EAB567772F9FDAC0BF696B209111790C3F69149AB9A742E3DD030EC4B10') { throw 'Unexpected Spigot API SHA-256' }
$src = (Get-ChildItem src -Filter '*.java').FullName
javac --release 21 -encoding UTF-8 -proc:none -cp $api -d build/classes $src
if ($LASTEXITCODE) { throw 'Compilation failed' }
javac --release 21 -encoding UTF-8 -proc:none -cp "build/classes;$api" -d build/tests test/Checks.java
if ($LASTEXITCODE) { throw 'Test compilation failed' }
java -ea -cp "build/classes;build/tests;$api" stolby.Checks
if ($LASTEXITCODE) { throw 'Checks failed' }
jar cf build/Stolby.jar -C build/classes . -C resources .
if ($LASTEXITCODE) { throw 'Packaging failed' }
