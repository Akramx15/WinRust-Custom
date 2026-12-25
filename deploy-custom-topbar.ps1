[CmdletBinding()]
param(
    [switch]$RestoreStock,
    [switch]$NoPause
)

$ErrorActionPreference = 'Stop'

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)

if (-not $isAdmin) {
    $argsList = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"")
    if ($RestoreStock) { $argsList += '-RestoreStock' }
    if (-not $NoPause) { $argsList += '-NoPause' }
    $proc = Start-Process -FilePath 'powershell.exe' -Verb RunAs -Wait -PassThru -ArgumentList $argsList
    exit $proc.ExitCode
}

$customExe = Join-Path $PSScriptRoot 'target\release\topbar.exe'
$targetDir = 'C:\Program Files\topbar'
$targetExe = Join-Path $targetDir 'topbar.exe'
$backupExe = Join-Path $targetDir 'topbar.exe.stock.bak'
$customExpExe = Join-Path $PSScriptRoot 'target\release\rust-explorer.exe'
$expDir = 'C:\Program Files\rust-explorer'
$expExe = Join-Path $expDir 'rust-explorer.exe'
$expBackupExe = Join-Path $expDir 'rust-explorer.exe.stock.bak'
$winRustData = Join-Path $env:ProgramData 'WinRust'

if (-not (Test-Path -LiteralPath $targetDir)) {
    throw "WinRust topbar directory not found: $targetDir"
}

if ($RestoreStock) {
    if (-not (Test-Path -LiteralPath $backupExe)) {
        throw "Stock backup not found: $backupExe"
    }
    Write-Host '==> Restoring stock WinRust topbar.exe...'
    Stop-Process -Name 'topbar' -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 600
    Copy-Item -LiteralPath $backupExe -Destination $targetExe -Force
    if ((Test-Path -LiteralPath $expDir) -and (Test-Path -LiteralPath $expBackupExe)) {
        Write-Host '==> Restoring stock WinRust rust-explorer.exe...'
        Stop-Process -Name 'rust-explorer' -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 600
        Copy-Item -LiteralPath $expBackupExe -Destination $expExe -Force
    }
    Enable-ScheduledTask -TaskName 'WinRust-update' -ErrorAction SilentlyContinue | Out-Null
    & schtasks.exe /run /tn 'topbar' 2>$null | Out-Null
    Start-Sleep -Milliseconds 1200
    $p = Get-Process -Name 'topbar' -ErrorAction SilentlyContinue
    Write-Host "Restored stock topbar. Running count: $(@($p).Count)"
    if (-not $NoPause) { Start-Sleep -Seconds 2 }
    exit 0
}

if (-not (Test-Path -LiteralPath $customExe)) {
    throw "Custom topbar.exe not built yet: $customExe"
}

if ((Test-Path -LiteralPath $targetExe) -and -not (Test-Path -LiteralPath $backupExe)) {
    Write-Host "==> Backing up stock topbar.exe -> $backupExe"
    Copy-Item -LiteralPath $targetExe -Destination $backupExe -Force
}

Write-Host '==> Stopping running topbar.exe...'
Stop-Process -Name 'topbar' -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 700

Write-Host "==> Installing custom topbar.exe -> $targetExe"
Copy-Item -LiteralPath $customExe -Destination $targetExe -Force

$expDeployed = $false
if ((Test-Path -LiteralPath $expDir) -and (Test-Path -LiteralPath $customExpExe)) {
    if ((Test-Path -LiteralPath $expExe) -and -not (Test-Path -LiteralPath $expBackupExe)) {
        Write-Host "==> Backing up stock rust-explorer.exe -> $expBackupExe"
        Copy-Item -LiteralPath $expExe -Destination $expBackupExe -Force
    }
    Write-Host '==> Stopping running rust-explorer.exe...'
    Stop-Process -Name 'rust-explorer' -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 700
    Write-Host "==> Installing custom rust-explorer.exe -> $expExe"
    Copy-Item -LiteralPath $customExpExe -Destination $expExe -Force
    $expDeployed = $true
}

New-Item -ItemType Directory -Path $winRustData -Force | Out-Null
[System.IO.File]::WriteAllText((Join-Path $winRustData 'side.txt'), 'top', [System.Text.Encoding]::ASCII)
[System.IO.File]::WriteAllText((Join-Path $winRustData 'autohide.txt'), '0', [System.Text.Encoding]::ASCII)

$updTask = Get-ScheduledTask -TaskName 'WinRust-update' -ErrorAction SilentlyContinue
if ($updTask) {
    Disable-ScheduledTask -TaskName 'WinRust-update' -ErrorAction SilentlyContinue | Out-Null
    Write-Host '==> Disabled WinRust-update task so auto-updates do not overwrite custom binaries'
}

Write-Host '==> Starting custom topbar.exe via scheduled task...'
& schtasks.exe /run /tn 'topbar' 2>$null | Out-Null
Start-Sleep -Milliseconds 1500
$running = Get-Process -Name 'topbar' -ErrorAction SilentlyContinue
if (-not $running) {
    Start-Process -FilePath $targetExe -WorkingDirectory $targetDir
    Start-Sleep -Milliseconds 1200
    $running = Get-Process -Name 'topbar' -ErrorAction SilentlyContinue
}

if (-not $running) {
    throw 'topbar.exe failed to start after deployment.'
}

if ($expDeployed) {
    Write-Host '==> Waiting for rs-shell to respawn desktop (rust-explorer.exe --desktop non-elevated)...'
    $expProc = $null
    for ($i = 0; $i -lt 12; $i++) {
        $expProc = Get-Process -Name 'rust-explorer' -ErrorAction SilentlyContinue
        if ($expProc) { break }
        Start-Sleep -Seconds 1
    }
    if ($expProc) {
        Write-Host ("Desktop respawned cleanly! (PID: {0})" -f ($expProc.Id -join ', '))
    } else {
        Write-Host 'Note: rs-shell will respawn rust-explorer.exe automatically within a few seconds.'
    }
}

Write-Host ("Custom TopBar deployed and running! (PID: {0})" -f ($running.Id -join ', '))
if (-not $NoPause) {
    Start-Sleep -Seconds 2
}
