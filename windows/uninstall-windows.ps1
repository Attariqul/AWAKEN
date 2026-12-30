<#
.SYNOPSIS
    Rollback / uninstall AWAKEN Desktop (Windows) secara idempoten.
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$desktopDir = Join-Path $repoRoot 'desktop-rust'
$exePath = Join-Path $desktopDir 'target\release\awaken-desktop.exe'
$sparseScript = Join-Path $desktopDir 'sparse\register_sparse_identity.ps1'

Write-Host '==> [1/3] Memulihkan taskbar Windows...' -ForegroundColor Cyan
if (Test-Path -LiteralPath $exePath) {
    & $exePath --restore-taskbar
}

Write-Host '==> [2/3] Menghapus registrasi Sparse MSIX jika ada...' -ForegroundColor Cyan
if (Test-Path -LiteralPath $sparseScript) {
    & $sparseScript -Unregister
}

Write-Host '==> [3/3] Menghapus shortcut Start Menu AWAKEN...' -ForegroundColor Cyan
$startMenuDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
foreach ($name in @('AWAKEN.lnk', 'AWAKEN File Explorer.lnk')) {
    $lnkPath = Join-Path $startMenuDir $name
    if (Test-Path -LiteralPath $lnkPath) {
        Remove-Item -LiteralPath $lnkPath -Force
    }
}

Write-Host 'Selesai! Taskbar Windows & konfigurasi telah dikembalikan.' -ForegroundColor Green
