@echo off
setlocal
cd /d "%USERPROFILE%"
set "APP=%~dp0Changeker.exe"
for %%F in ("%~dp0Changeker-v*.exe") do if exist "%%~fF" set "APP=%%~fF"
if not exist "%APP%" (
  echo Changeker.exe is missing. Build the project first.
  pause
  exit /b 1
)
"%APP%" %*
if errorlevel 1 pause
endlocal
