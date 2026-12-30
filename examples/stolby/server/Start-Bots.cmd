@echo off
cd /d "%~dp0"
python -B practice\targets.py
if errorlevel 1 pause
