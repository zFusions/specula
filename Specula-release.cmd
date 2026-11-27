@echo off
setlocal
cd /d "%~dp0"
set "EXE=%~dp0target\release\specula.exe"
if not exist "%EXE%" (
  echo Binaire release absent. Lance: npm run preview:app
  pause
  exit /b 1
)
echo.
echo  ATTENTION: version RELEASE — interface figee au dernier « npm run build ».
echo  Pour voir les modifs en cours: Specula.cmd ou « npm run app ».
echo.
start "" "%EXE%"
exit /b 0