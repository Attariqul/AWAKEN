<#
.SYNOPSIS
    Menyelaraskan versi SemVer (MAJOR.MINOR.PATCH) dan Android versionCode pada seluruh manifest AWAKEN.

.EXAMPLE
    .\scripts\bump_version.ps1 -Bump minor -WhatIf
    .\scripts\bump_version.ps1 -Bump patch
    .\scripts\bump_version.ps1 -SetVersion 2.3.0
#>
[CmdletBinding(SupportsShouldProcess = $true, DefaultParameterSetName = 'Bump')]
param(
    [Parameter(Mandatory = $true, ParameterSetName = 'Bump')]
    [ValidateSet('major', 'minor', 'patch')]
    [string]$Bump,

    [Parameter(Mandatory = $true, ParameterSetName = 'SetVersion')]
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$SetVersion,

    [Parameter(Mandatory = $false)]
    [ValidateRange(1, 2147483647)]
    [int]$BuildNumber
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

$pubspecPath = Join-Path $repoRoot 'pubspec.yaml'
if (-not (Test-Path -LiteralPath $pubspecPath)) {
    throw "Manifest tidak ditemukan: $pubspecPath"
}

$pubspecContent = [System.IO.File]::ReadAllText($pubspecPath, $utf8NoBom)
$pubspecRx = [regex]::new('(?m)^version:\s*(\d+)\.(\d+)\.(\d+)\+(\d+)')
$pubspecMatch = $pubspecRx.Match($pubspecContent)
if (-not $pubspecMatch.Success) {
    throw "Gagal membaca versi SemVer+buildNumber dari pubspec.yaml."
}

$curMajor = [int]$pubspecMatch.Groups[1].Value
$curMinor = [int]$pubspecMatch.Groups[2].Value
$curPatch = [int]$pubspecMatch.Groups[3].Value
$curBuild = [int]$pubspecMatch.Groups[4].Value
$currentVersion = "$curMajor.$curMinor.$curPatch"

if ($PSCmdlet.ParameterSetName -eq 'Bump') {
    switch ($Bump) {
        'major' { $targetVersion = "$($curMajor + 1).0.0" }
        'minor' { $targetVersion = "$curMajor.$($curMinor + 1).0" }
        'patch' { $targetVersion = "$curMajor.$curMinor.$($curPatch + 1)" }
    }
}
else {
    $targetVersion = $SetVersion
}

if ($PSBoundParameters.ContainsKey('BuildNumber')) {
    $targetBuild = $BuildNumber
}
else {
    $targetBuild = $curBuild + 1
}

function Update-ManifestPattern {
    param(
        [Parameter(Mandatory = $true)][string]$RelativePath,
        [Parameter(Mandatory = $true)][string]$Pattern,
        [Parameter(Mandatory = $true)][string]$NewValue,
        [Parameter(Mandatory = $false)][bool]$Required = $true
    )

    $fullPath = Join-Path $repoRoot $RelativePath
    if (-not (Test-Path -LiteralPath $fullPath)) {
        if ($Required) {
            throw "Manifest wajib tidak ditemukan: $fullPath"
        }
        return $null
    }

    $content = [System.IO.File]::ReadAllText($fullPath, $utf8NoBom)
    $rx = [regex]::new($Pattern)
    $match = $rx.Match($content)
    if (-not $match.Success) {
        if ($Required) {
            throw "Pola versi tidak ditemukan pada $RelativePath"
        }
        return $null
    }

    $oldDisplay = $match.Value.Trim()
    $updated = $rx.Replace(
        $content,
        {
            param($m)
            if ($m.Groups.Count -ge 3) {
                return $m.Groups[1].Value + $NewValue + $m.Groups[2].Value
            }
            return $NewValue
        },
        1
    )

    if ($PSCmdlet.ShouldProcess($RelativePath, "Ubah versi ke $NewValue")) {
        [System.IO.File]::WriteAllText($fullPath, $updated, $utf8NoBom)
    }

    return [pscustomobject]@{
        File = $RelativePath
        From = $oldDisplay
        To   = $NewValue
    }
}

$results = New-Object System.Collections.Generic.List[object]

$r1 = Update-ManifestPattern `
    -RelativePath 'pubspec.yaml' `
    -Pattern '(?m)^(version:\s*)\d+\.\d+\.\d+\+\d+()' `
    -NewValue "$targetVersion+$targetBuild"
if ($r1) { $results.Add($r1) }

$r2 = Update-ManifestPattern `
    -RelativePath 'lib\core\constants\app_constants.dart' `
    -Pattern "(?m)(static const String appVersion\s*=\s*')[^']+(';)" `
    -NewValue $targetVersion
if ($r2) { $results.Add($r2) }

$r3 = Update-ManifestPattern `
    -RelativePath 'desktop-rust\package.json' `
    -Pattern '(?m)(^  "version":\s*")[^"]+(")' `
    -NewValue $targetVersion `
    -Required $false
if ($r3) { $results.Add($r3) }

$r4 = Update-ManifestPattern `
    -RelativePath 'desktop-rust\src-tauri\Cargo.toml' `
    -Pattern '(?s)(\[package\].*?\r?\nversion\s*=\s*")[^"]+(")' `
    -NewValue $targetVersion
if ($r4) { $results.Add($r4) }

$r5 = Update-ManifestPattern `
    -RelativePath 'desktop-rust\src-tauri\tauri.conf.json' `
    -Pattern '(?m)(^  "version":\s*")[^"]+(")' `
    -NewValue $targetVersion `
    -Required $false
if ($r5) { $results.Add($r5) }

$rSparse = Update-ManifestPattern `
    -RelativePath 'desktop-rust\src-tauri\sparse\AppxManifest.xml' `
    -Pattern '(?s)(<Identity\b[^>]*?\bVersion=")[^"]+(")' `
    -NewValue "$targetVersion.0" `
    -Required $false
if ($rSparse) { $results.Add($rSparse) }

$rWinManifest = Update-ManifestPattern `
    -RelativePath 'desktop-rust\src-tauri\assets\awaken.manifest' `
    -Pattern '(?s)(<assemblyIdentity\b[^>]*?\bversion=")[^"]+(")' `
    -NewValue "$targetVersion.0" `
    -Required $false
if ($rWinManifest) { $results.Add($rWinManifest) }

$lockPath = Join-Path $repoRoot 'desktop-rust\package-lock.json'
if (Test-Path -LiteralPath $lockPath) {
    $lockContent = [System.IO.File]::ReadAllText($lockPath, $utf8NoBom)
    $rxTop = [regex]::new('(?m)(^  "version":\s*")[^"]+(")')
    $rxPkg = [regex]::new('(?s)("packages":\s*\{\s*"":\s*\{\s*"name":\s*"awaken-desktop",\s*\r?\n\s*"version":\s*")[^"]+(")')
    if ($rxTop.IsMatch($lockContent) -and $rxPkg.IsMatch($lockContent)) {
        $updatedLock = $rxTop.Replace($lockContent, { param($m) $m.Groups[1].Value + $targetVersion + $m.Groups[2].Value }, 1)
        $updatedLock = $rxPkg.Replace($updatedLock, { param($m) $m.Groups[1].Value + $targetVersion + $m.Groups[2].Value }, 1)
        if ($PSCmdlet.ShouldProcess('desktop-rust\package-lock.json', "Ubah versi ke $targetVersion")) {
            [System.IO.File]::WriteAllText($lockPath, $updatedLock, $utf8NoBom)
        }
        $results.Add([pscustomobject]@{
            File = 'desktop-rust\package-lock.json'
            From = $currentVersion
            To   = $targetVersion
        })
    }
}

$rReadme = Update-ManifestPattern `
    -RelativePath 'README.md' `
    -Pattern '(Version-v)\d+\.\d+\.\d+(-)' `
    -NewValue $targetVersion `
    -Required $false
if ($rReadme) { $results.Add($rReadme) }

Write-Host ""
Write-Host "AWAKEN Version Bump: v$currentVersion+$curBuild -> v$targetVersion+$targetBuild" -ForegroundColor Cyan
$results | Format-Table -AutoSize
Write-Host "Langkah lanjutan:" -ForegroundColor Yellow
Write-Host "  1. Perbarui catatan rilis pada CHANGELOG.md."
Write-Host "  2. Jalankan 'cargo test --lib' di desktop-rust/src-tauri untuk menyegarkan Cargo.lock."
