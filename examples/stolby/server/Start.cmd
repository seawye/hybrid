@echo off
setlocal
cd /d "%~dp0"
chcp 65001 >nul
if exist "%ProgramFiles%\Java\jdk-25.0.5\bin\server\jvm.dll" set "JAVA_HOME=%ProgramFiles%\Java\jdk-25.0.5"
if not exist "%JAVA_HOME%\bin\server\jvm.dll" (
  echo Set JAVA_HOME to a 64-bit JDK 25 installation.
  pause
  exit /b 1
)
set "PATH=%JAVA_HOME%\bin;%PATH%"
if not exist "plugins\openbukkit\openbukkit_jvm.dll" goto missing
if not exist "plugins\Stolby.jar" goto missing
if not exist "hybrid.exe" goto missing
echo Hybrid / Stolby / Java Edition 26.4.1
echo Type stop to save and close.
hybrid.exe
if errorlevel 1 pause
exit /b
:missing
echo Missing Hybrid, Bukkit layer or Stolby.jar. Check the server folder.
pause
exit /b 1
