<#
.SYNOPSIS
  Prove the Windows NSIS installer works: install, check files/shortcuts/registry,
  run the installed binaries, then silently uninstall and check nothing remains.

.DESCRIPTION
  Runs on a Windows host. By default the installer is expected to be unsigned,
  so the Authenticode status must be NotSigned (the tagless dry-run path).
  Opt in with -SignatureMode Signed to require a valid, timestamped production
  Authenticode signature (optionally pinned by -ExpectedSignerThumbprint
  and/or -ExpectedSignerSubject), or -SignatureMode TestCertificate to verify
  an ephemeral test-certificate signature by thumbprint. A test certificate is
  never production publisher trust.

.PARAMETER Installer
  Path to subtitle-edit-<version>-windows-x64-setup.exe.

.PARAMETER SignatureMode
  NotSigned (default), Signed (production Valid signature) or TestCertificate.

.PARAMETER ExpectedSignerThumbprint
  SHA-1 thumbprint the signer certificate must have. Required with
  TestCertificate; optional with Signed.

.PARAMETER ExpectedSignerSubject
  Substring the signer certificate subject must contain (optional).

.PARAMETER SignatureOnly
  Check the PE header, version and Authenticode policy only, then exit without
  installing (useful for pre-install signature verification).

.PARAMETER Version
  Expected version. Defaults to the workspace version in Cargo.toml.

.PARAMETER InstallDir
  Directory to install into. Defaults to a fresh directory under $env:RUNNER_TEMP.
  Kept short and free of spaces because NSIS /D= must be the final, unquoted
  argument and the script installs under Program Files by default.

.EXAMPLE
  pwsh -File scripts/verify_windows_installer.ps1 -Installer .\subtitle-edit-0.1.0-windows-x64-setup.exe
#>
param(
    [Parameter(Mandatory = $true)][string]$Installer,
    [string]$Version = "",
    [string]$InstallDir = "",
    [ValidateSet("NotSigned", "Signed", "TestCertificate")]
    [string]$SignatureMode = "NotSigned",
    [string]$ExpectedSignerThumbprint = "",
    [string]$ExpectedSignerSubject = "",
    [switch]$SignatureOnly
)

$ErrorActionPreference = "Stop"

$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if (-not $Version) {
    $match = Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version = "(.+)"' | Select-Object -First 1
    if (-not $match) { throw "could not read the workspace version from Cargo.toml" }
    $Version = $match.Matches[0].Groups[1].Value
}
if (-not (Test-Path -LiteralPath $Installer)) { throw "installer not found: $Installer" }
$installerPath = (Resolve-Path -LiteralPath $Installer).Path
$item = Get-Item -LiteralPath $installerPath
if ($item.Length -le 0) { throw "installer is empty: $installerPath" }

$header = [System.IO.File]::ReadAllBytes($installerPath)
if ($header.Length -lt 2 -or $header[0] -ne 0x4D -or $header[1] -ne 0x5A) {
    throw "installer is not a PE executable (missing MZ header): $installerPath"
}

$signature = Get-AuthenticodeSignature -LiteralPath $installerPath
$signatureStatus = [string]$signature.Status
Write-Host "signature status: $signatureStatus"
if ($SignatureMode -eq "NotSigned") {
    if ($signatureStatus -ne "NotSigned") {
        throw "expected an unsigned installer (D-019), got $signatureStatus; pass -SignatureMode Signed or TestCertificate for a signed installer"
    }
} elseif ($SignatureMode -eq "Signed") {
    if ($signatureStatus -ne "Valid") {
        throw "expected a Valid production Authenticode signature, got $signatureStatus ($($signature.StatusMessage))"
    }
    if (-not $signature.SignerCertificate) { throw "signed installer has no signer certificate" }
    if ($ExpectedSignerThumbprint -and ($signature.SignerCertificate.Thumbprint -ne $ExpectedSignerThumbprint.ToUpperInvariant())) {
        throw "signer thumbprint $($signature.SignerCertificate.Thumbprint) does not match expected $($ExpectedSignerThumbprint.ToUpperInvariant())"
    }
    if ($ExpectedSignerSubject -and ($signature.SignerCertificate.Subject -notlike "*$ExpectedSignerSubject*")) {
        throw "signer subject '$($signature.SignerCertificate.Subject)' does not contain '$ExpectedSignerSubject'"
    }
    if (-not $signature.TimeStamperCertificate) {
        throw "production Authenticode signature is not timestamped"
    }
    Write-Host "signer: $($signature.SignerCertificate.Subject) [$($signature.SignerCertificate.Thumbprint)]"
    Write-Host "timestamp authority: $($signature.TimeStamperCertificate.Subject)"
} else {
    if (-not $ExpectedSignerThumbprint) {
        throw "-ExpectedSignerThumbprint is required with -SignatureMode TestCertificate"
    }
    if (-not $signature.SignerCertificate) {
        throw "expected a test-certificate signature, got $signatureStatus"
    }
    if ($signature.SignerCertificate.Thumbprint -ne $ExpectedSignerThumbprint.ToUpperInvariant()) {
        throw "test signer thumbprint $($signature.SignerCertificate.Thumbprint) does not match expected $($ExpectedSignerThumbprint.ToUpperInvariant())"
    }
    if ($ExpectedSignerSubject -and ($signature.SignerCertificate.Subject -notlike "*$ExpectedSignerSubject*")) {
        throw "signer subject '$($signature.SignerCertificate.Subject)' does not contain '$ExpectedSignerSubject'"
    }
    Write-Host "WARNING: test-certificate signature status '$signatureStatus' verified by thumbprint only; this is NOT production publisher trust"
}

$productVersion = [string]$item.VersionInfo.ProductVersion
Write-Host "file version: $($item.VersionInfo.FileVersion) / product version: $productVersion"
if ($productVersion -notlike "$Version*") {
    throw "installer product version '$productVersion' does not start with $Version"
}
Write-Host "sha256 $((Get-FileHash -Algorithm SHA256 -LiteralPath $installerPath).Hash.ToLowerInvariant())"
if ($SignatureOnly) {
    Write-Host "signature-only verification passed ($SignatureMode); skipping install"
    exit 0
}

if (-not $InstallDir) { $InstallDir = Join-Path $env:RUNNER_TEMP "subtitle-edit-install" }
if (Test-Path -LiteralPath $InstallDir) { Remove-Item -LiteralPath $InstallDir -Recurse -Force }

Write-Host "== silent install to $InstallDir"
$install = Start-Process -FilePath $installerPath -ArgumentList @("/S", "/D=$InstallDir") -Wait -PassThru
if ($install.ExitCode -ne 0) { throw "installer exited with code $($install.ExitCode)" }

$expectedFiles = @(
    "subtitle-edit-desktop.exe",
    "subtitle-edit-cli.exe",
    "LICENSE",
    "README.md",
    "subtitle-edit.ico",
    "uninstall.exe"
)
foreach ($file in $expectedFiles) {
    $path = Join-Path $InstallDir $file
    if (-not (Test-Path -LiteralPath $path)) { throw "installed file is missing: $path" }
    if ((Get-Item -LiteralPath $path).Length -le 0) { throw "installed file is empty: $path" }
}

$uninstallKey = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\ZeidexSoft.SubtitleEdit"
if (-not (Test-Path -LiteralPath $uninstallKey)) { throw "uninstall registry key was not written" }
$reg = Get-ItemProperty -LiteralPath $uninstallKey
if ($reg.DisplayName -ne "ZeidexSoft Subtitle Edit") { throw "unexpected DisplayName: $($reg.DisplayName)" }
if ($reg.DisplayVersion -ne $Version) { throw "unexpected DisplayVersion: $($reg.DisplayVersion)" }
if ($reg.Publisher -ne "ZeidexSoft") { throw "unexpected Publisher: $($reg.Publisher)" }
if ($reg.InstallLocation -ne $InstallDir) { throw "unexpected InstallLocation: $($reg.InstallLocation)" }
if ($reg.UninstallString -notlike "*$InstallDir\uninstall.exe*") {
    throw "unexpected UninstallString: $($reg.UninstallString)"
}

$startMenu = Join-Path ([Environment]::GetFolderPath("CommonPrograms")) "ZeidexSoft Subtitle Edit\Subtitle Edit.lnk"
if (-not (Test-Path -LiteralPath $startMenu)) { throw "start menu shortcut is missing: $startMenu" }

Write-Host "== run the installed binaries"
$cli = Join-Path $InstallDir "subtitle-edit-cli.exe"
$cliVersion = ((& $cli --version) | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { throw "installed CLI --version failed with exit code $LASTEXITCODE" }
Write-Host "cli: $cliVersion"
if ($cliVersion -notmatch [regex]::Escape($Version)) { throw "CLI version output '$cliVersion' does not contain $Version" }

$desktop = Join-Path $InstallDir "subtitle-edit-desktop.exe"
$desktopVersion = ((& $desktop --version) | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { throw "installed desktop --version failed with exit code $LASTEXITCODE" }
Write-Host "desktop: $desktopVersion"
if ($desktopVersion -notmatch [regex]::Escape($Version)) {
    throw "desktop version output '$desktopVersion' does not contain $Version"
}
$desktopHelp = ((& $desktop --help) | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { throw "installed desktop --help failed with exit code $LASTEXITCODE" }
if ($desktopHelp -notmatch "Usage: subtitle-edit-desktop") {
    throw "desktop --help did not print usage"
}

Write-Host "== silent uninstall"
$uninstaller = Join-Path $InstallDir "uninstall.exe"
$uninstall = Start-Process -FilePath $uninstaller -ArgumentList "/S" -Wait -PassThru
if ($uninstall.ExitCode -ne 0) { throw "uninstaller exited with code $($uninstall.ExitCode)" }

$expectedFiles = @("subtitle-edit-desktop.exe", "subtitle-edit-cli.exe", "LICENSE", "README.md", "subtitle-edit.ico", "uninstall.exe")
# NSIS copies the uninstaller to %TEMP% and returns before it finishes removing
# files, so wait until every expected file is gone (or the deadline passes).
$deadline = (Get-Date).AddSeconds(30)
do {
    $remaining = @($expectedFiles | Where-Object { Test-Path -LiteralPath (Join-Path $InstallDir $_) })
    if ($remaining.Count -eq 0) { break }
    Start-Sleep -Milliseconds 500
} while ((Get-Date) -lt $deadline)
foreach ($file in $expectedFiles) {
    if (Test-Path -LiteralPath (Join-Path $InstallDir $file)) {
        throw "uninstall left $file behind"
    }
}
if (Test-Path -LiteralPath $startMenu) { throw "uninstall did not remove the start menu shortcut" }
if (Test-Path -LiteralPath $uninstallKey) { throw "uninstall did not remove the uninstall registry key" }
if (Test-Path -LiteralPath $InstallDir) {
    $leftover = @(Get-ChildItem -LiteralPath $InstallDir -Force)
    if ($leftover.Count -gt 0) {
        throw "uninstall left files in ${InstallDir}: $($leftover.Name -join ', ')"
    }
    Remove-Item -LiteralPath $InstallDir -Force
}

Write-Host "windows installer verified: install, shortcuts, registry, versions, uninstall"
