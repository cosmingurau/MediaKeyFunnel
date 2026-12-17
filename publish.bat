@echo off
setlocal EnableExtensions
cd /d "%~dp0"
title Media Key Funnel - publish to GitHub
set "REPO=https://github.com/cosmingurau/MediaKeyFunnel.git"

if not exist "package.json" (
  echo Put this file in the project folder, next to package.json.
  goto :fail
)
where git >nul 2>&1
if errorlevel 1 (
  echo Git is not installed or not on the PATH. Get it from https://git-scm.com
  goto :fail
)

set "VER="
for /f "usebackq delims=" %%v in (`powershell -NoProfile -Command "(Get-Content -Raw 'package.json' | ConvertFrom-Json).version"`) do set "VER=%%v"
if not defined VER (
  echo Could not read the version from package.json.
  goto :fail
)

rem --- a plain extracted folder is linked to the repository first; its files are kept as they are
if exist ".git" goto :linked
echo.
echo  This folder is not linked to your GitHub repository yet. Linking it now...
git init || goto :fail
git remote add origin %REPO% || goto :fail
git fetch origin || goto :fail
git reset --mixed origin/main || goto :fail
git branch -M main || goto :fail
git branch --set-upstream-to=origin/main main >nul 2>&1
:linked

echo.
echo  Publish Media Key Funnel %VER% to GitHub
echo  ----------------------------------------
echo  Changes compared with what is on GitHub now:
echo.
git status --short
echo.
set "OK="
set /p "OK= Type Y and press Enter to upload and release version %VER%, anything else cancels: "
if /i not "%OK%"=="Y" goto :end

rem --- stop early if this version was already tagged, before anything is uploaded
git rev-parse -q --verify "refs/tags/v%VER%" >nul 2>&1
if not errorlevel 1 goto :tagexists
git ls-remote --exit-code --tags origin "refs/tags/v%VER%" >nul 2>&1
if errorlevel 128 goto :fail
if not errorlevel 1 goto :tagexists

git add -A
git commit -m "Release %VER%"
for /f %%i in ('git status --porcelain') do goto :dirty

git push origin main
if errorlevel 1 goto :fail

git tag v%VER%
git push origin v%VER%
if errorlevel 1 goto :fail

echo.
echo  Done. GitHub is now building version %VER% (about 5 to 10 minutes).
echo  Progress:  https://github.com/cosmingurau/MediaKeyFunnel/actions
echo  The release appears as a DRAFT here, test it, then click the pencil and Publish release:
echo  https://github.com/cosmingurau/MediaKeyFunnel/releases
goto :end

:tagexists
echo.
echo  The tag v%VER% already exists, so nothing was uploaded.
echo  For a new release, raise the version first: npm run bump x.y.z
goto :fail

:dirty
echo.
echo  The commit did not go through, so nothing was uploaded. Look at the messages above.
goto :fail

:fail
echo.
echo  Something went wrong, see the messages above.

:end
echo.
pause
