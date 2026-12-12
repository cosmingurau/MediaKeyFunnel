@echo off
cd /d "%~dp0"
call npm install || exit /b 1
call npm run dist || exit /b 1
echo.
echo Done: dist\MediaKeyFunnel-Setup.exe and dist\MediaKeyFunnel-Portable.exe
