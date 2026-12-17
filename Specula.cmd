@echo off
setlocal
cd /d "%~dp0"
echo.
echo  Specula - mode developpement ^(npm run app^)
echo  Les changements UI passent par Vite. Ne pas ouvrir target\release\specula.exe.
echo.
npm run app
exit /b %ERRORLEVEL%
