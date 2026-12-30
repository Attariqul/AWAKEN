<#
.SYNOPSIS
    Membangun dan memasang AWAKEN Desktop (Windows) secara idempoten.

.EXAMPLE
    .\windows\install-windows.ps1 -CreateShortcuts -Launch
    .\windows\install-windows.ps1 -RegisterSparse -CreateShortcuts
#>
[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [switch]$RegisterSparse,
    [switch]$CreateShortcuts,
    [switch]$Launch
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$desktopDir = Join-Path $repoRoot 'desktop-rust'
$exePath = Join-Path $desktopDir 'target\release\awaken-desktop.exe'
$sparseScript = Join-Path $desktopDir 'sparse\register_sparse_identity.ps1'

if (-not $SkipBuild) {
    Write-Host '==> [1/4] Membangun AWAKEN Desktop (Rust release)...' -ForegroundColor Cyan
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw 'cargo tidak ditemukan. Instal Rust Toolchain dan MSVC Build Tools terlebih dahulu.'
    }
    Push-Location $desktopDir
    try {
        cargo build --release
    }
    finally {
        Pop-Location
    }
}

if (-not (Test-Path -LiteralPath $exePath)) {
    throw "Binary rilis tidak ditemukan: $exePath"
}

if ($RegisterSparse) {
    Write-Host '==> [2/4] Mendaftarkan identitas Sparse MSIX (Drive D:)...' -ForegroundColor Cyan
    & $sparseScript -ExternalLocation (Split-Path -Parent $exePath) -EnsureSelfSignedCert
}
else {
    Write-Host '==> [2/4] Lewati registrasi Sparse MSIX (gunakan -RegisterSparse untuk mengaktifkan).' -ForegroundColor DarkGray
}

if ($CreateShortcuts) {
    Write-Host '==> [3/4] Membuat shortcut Start Menu...' -ForegroundColor Cyan
    $startMenuDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
    $wsh = New-Object -ComObject WScript.Shell
    $iconPath = Join-Path $desktopDir 'icons\icon.ico'

    $mainLnk = $wsh.CreateShortcut((Join-Path $startMenuDir 'AWAKEN.lnk'))
    $mainLnk.TargetPath = $exePath
    $mainLnk.Arguments = '--background'
    $mainLnk.WorkingDirectory = Split-Path -Parent $exePath
    if (Test-Path -LiteralPath $iconPath) { $mainLnk.IconLocation = $iconPath }
    $mainLnk.Save()

    $expLnk = $wsh.CreateShortcut((Join-Path $startMenuDir 'AWAKEN File Explorer.lnk'))
    $expLnk.TargetPath = $exePath
    $expLnk.Arguments = '--explorer'
    $expLnk.WorkingDirectory = Split-Path -Parent $exePath
    if (Test-Path -LiteralPath $iconPath) { $expLnk.IconLocation = $iconPath }
    $expLnk.Save()
}
else {
    Write-Host '==> [3/4] Lewati pembuatan shortcut (gunakan -CreateShortcuts untuk mengaktifkan).' -ForegroundColor DarkGray
}

if ($Launch) {
    Write-Host '==> [4/4] Menjalankan AWAKEN Desktop di latar belakang...' -ForegroundColor Cyan
    Start-Process -FilePath $exePath -ArgumentList '--background'
}
else {
    Write-Host '==> [4/4] Selesai. Jalankan dengan: .\windows\install-windows.ps1 -Launch' -ForegroundColor Green
}

Write-Host "Rollback kapan saja: .\windows\uninstall-windows.ps1" -ForegroundColor Yellow
