@echo off
cd /d "%~dp0"
where cargo >nul 2>nul || (echo Rust is not installed. Get it from https://rustup.rs and run this again. & exit /b 1)
call npm install || exit /b 1
call npm run dist || exit /b 1
echo.
echo Done. The versioned setup and portable exes are in the dist folder.
