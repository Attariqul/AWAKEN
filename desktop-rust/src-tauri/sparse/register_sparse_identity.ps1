<#
.SYNOPSIS
    Mendaftarkan Sparse MSIX Package Identity untuk AWAKEN Desktop (WinRT UserNotificationListener)
    tanpa memindahkan binary awaken-desktop.exe atau database data\awaken.db dari Drive D:.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File .\register_sparse_identity.ps1
    powershell -NoProfile -ExecutionPolicy Bypass -File .\register_sparse_identity.ps1 -Relaunch
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $false)]
    [string]$ExternalLocation,

    [Parameter(Mandatory = $false)]
    [switch]$EnsureSelfSignedCert,

    [Parameter(Mandatory = $false)]
    [switch]$Relaunch,

    [Parameter(Mandatory = $false)]
    [switch]$Unregister
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$sparseDir = $PSScriptRoot
$srcTauriDir = Split-Path -Parent $sparseDir
$manifestPath = Join-Path $sparseDir 'AppxManifest.xml'
$packageName = 'Nerium.AWAKEN.Desktop'
$certSubject = 'CN=AWAKEN Local'

if ($Unregister) {
    $existing = Get-AppxPackage -Name $packageName -ErrorAction SilentlyContinue
    if ($existing) {
        foreach ($pkg in $existing) {
            Remove-AppxPackage -Package $pkg.PackageFullName
            Write-Host "Identitas Sparse MSIX dihapus: $($pkg.PackageFullName)" -ForegroundColor Yellow
        }
    }
    else {
        Write-Host "Paket Sparse '$packageName' belum terdaftar." -ForegroundColor DarkGray
    }
    exit 0
}

if (-not (Test-Path -LiteralPath $manifestPath)) {
    throw "AppxManifest.xml tidak ditemukan di: $manifestPath"
}

if ([string]::IsNullOrWhiteSpace($ExternalLocation)) {
    $releaseDir = Join-Path $srcTauriDir 'target\release'
    $debugDir = Join-Path $srcTauriDir 'target\debug'
    if (Test-Path -LiteralPath (Join-Path $releaseDir 'awaken-desktop.exe')) {
        $ExternalLocation = $releaseDir
    }
    elseif (Test-Path -LiteralPath (Join-Path $debugDir 'awaken-desktop.exe')) {
        $ExternalLocation = $debugDir
    }
    else {
        $ExternalLocation = $releaseDir
    }
}

$ExternalLocation = [System.IO.Path]::GetFullPath($ExternalLocation)
if (-not (Test-Path -LiteralPath $ExternalLocation)) {
    New-Item -ItemType Directory -Path $ExternalLocation -Force | Out-Null
}

# Pastikan aset visual tersedia di folder sparse\Assets (diambil dari icons\icon.png pada Drive D:)
$assetsDir = Join-Path $sparseDir 'Assets'
if (-not (Test-Path -LiteralPath $assetsDir)) {
    New-Item -ItemType Directory -Path $assetsDir -Force | Out-Null
}
$sourceIcon = Join-Path $srcTauriDir 'icons\icon.png'
foreach ($logoName in @('Square44x44Logo.png', 'Square150x150Logo.png')) {
    $destLogo = Join-Path $assetsDir $logoName
    if ((-not (Test-Path -LiteralPath $destLogo)) -and (Test-Path -LiteralPath $sourceIcon)) {
        Copy-Item -LiteralPath $sourceIcon -Destination $destLogo -Force
    }
}

if ($EnsureSelfSignedCert) {
    $existingCert = Get-ChildItem -Path Cert:\CurrentUser\My -ErrorAction SilentlyContinue |
        Where-Object { $_.Subject -eq $certSubject } |
        Select-Object -First 1
    if (-not $existingCert) {
        $certOutDir = Join-Path $sparseDir 'cert'
        if (-not (Test-Path -LiteralPath $certOutDir)) {
            New-Item -ItemType Directory -Path $certOutDir -Force | Out-Null
        }
        $cert = New-SelfSignedCertificate `
            -Type Custom `
            -Subject $certSubject `
            -KeyUsage DigitalSignature `
            -FriendlyName 'AWAKEN Local Sparse MSIX' `
            -CertStoreLocation 'Cert:\CurrentUser\My' `
            -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
        $cerPath = Join-Path $certOutDir 'awaken-local.cer'
        Export-Certificate -Cert $cert -FilePath $cerPath -Force | Out-Null
        Write-Host "Sertifikat lokal dibuat & disimpan di Drive D:: $cerPath" -ForegroundColor Cyan
    }
}

# Hapus registrasi lama jika lokasi berubah agar ExternalLocation selalu sinkron
$oldPkgs = Get-AppxPackage -Name $packageName -ErrorAction SilentlyContinue
if ($oldPkgs) {
    foreach ($old in $oldPkgs) {
        Remove-AppxPackage -Package $old.PackageFullName -ErrorAction SilentlyContinue
    }
}

Add-AppxPackage -Register $manifestPath -ExternalLocation $ExternalLocation

$registered = Get-AppxPackage -Name $packageName -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $registered) {
    throw "Registrasi Sparse MSIX gagal memverifikasi paket '$packageName'."
}

$aumid = "$($registered.PackageFamilyName)!AwakenDesktop"
Write-Host "Sparse MSIX terdaftar sukses!" -ForegroundColor Green
Write-Host "  PackageFullName   : $($registered.PackageFullName)"
Write-Host "  PackageFamilyName : $($registered.PackageFamilyName)"
Write-Host "  AUMID             : $aumid"
Write-Host "  ExternalLocation  : $ExternalLocation"

if ($Relaunch) {
    Start-Process -FilePath 'explorer.exe' -ArgumentList "shell:AppsFolder\$aumid"
}
