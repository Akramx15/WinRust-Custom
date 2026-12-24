@echo off
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0deploy-custom-topbar.ps1"
if errorlevel 1 (
    echo.
    echo Deployment failed. Press any key to close...
    pause >nul
    exit /b 1
)
