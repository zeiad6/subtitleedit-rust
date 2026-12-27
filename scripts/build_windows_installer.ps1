<#
.SYNOPSIS
  Build the unsigned Windows x64 installer (NSIS) for ZeidexSoft Subtitle Edit.

.DESCRIPTION
  Expects the release binaries in -SourceDir, runs makensis on
  packaging/windows/subtitle-edit.nsi with the version and paths injected via
  /D defines, and prints the result path and SHA-256. Nothing is signed: the
  installer has no Authenticode signature (D-019).

.PARAMETER Version
  Package version. Defaults to the workspace version in Cargo.toml.

.PARAMETER SourceDir
  Directory holding subtitle-edit-desktop.exe and subtitle-edit-cli.exe.
  Defaults to target\release.

.PARAMETER OutputDir
  Directory for the installer. Defaults to dist.

.PARAMETER MakeNsis
  Path to makensis.exe. Defaults to the PATH lookup, then the usual NSIS
  install locations.

.EXAMPLE
  pwsh -File scripts/build_windows_installer.ps1
#>
param(
    [string]$Version = "",
    [string]$SourceDir = "",
    [string]$OutputDir = "",
    [string]$MakeNsis = ""
)

$ErrorActionPreference = "Stop"

$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if (-not $Version) {
    $match = Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version = "(.+)"' | Select-Object -First 1
    if (-not $match) { throw "could not read the workspace version from Cargo.toml" }
    $Version = $match.Matches[0].Groups[1].Value
}
if (-not $SourceDir) { $SourceDir = Join-Path $root "target\release" }
if (-not $OutputDir) { $OutputDir = Join-Path $root "dist" }
$SourceDir = (Resolve-Path $SourceDir).Path
if (-not (Test-Path $OutputDir)) { New-Item -ItemType Directory -Path $OutputDir | Out-Null }
$OutputDir = (Resolve-Path $OutputDir).Path

foreach ($binary in @("subtitle-edit-desktop.exe", "subtitle-edit-cli.exe")) {
    $path = Join-Path $SourceDir $binary
    if (-not (Test-Path $path)) { throw "missing release binary: $path" }
    if ((Get-Item $path).Length -le 0) { throw "release binary is empty: $path" }
}

if (-not $MakeNsis) {
    $command = Get-Command "makensis.exe" -ErrorAction SilentlyContinue
    if (-not $command) {
        $candidates = @(
            (Join-Path ${env:ProgramFiles(x86)} "NSIS\makensis.exe"),
            (Join-Path $env:ProgramFiles "NSIS\makensis.exe"),
            "C:\Program Files (x86)\NSIS\makensis.exe"
        )
        $MakeNsis = $candidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    } else {
        $MakeNsis = $command.Source
    }
}
if (-not $MakeNsis -or -not (Test-Path $MakeNsis)) {
    throw "makensis.exe was not found; install NSIS (choco install nsis -y) or pass -MakeNsis"
}

$script = Join-Path $root "packaging\windows\subtitle-edit.nsi"
& $MakeNsis -V3 "-DVERSION=$Version" "-DSRCDIR=$SourceDir" "-DOUTDIR=$OutputDir" "-DROOTDIR=$root" $script
if ($LASTEXITCODE -ne 0) { throw "makensis failed with exit code $LASTEXITCODE" }

$output = Join-Path $OutputDir "subtitle-edit-$Version-windows-x64-setup.exe"
if (-not (Test-Path $output)) { throw "installer was not produced: $output" }
$info = Get-Item $output
Write-Host "built $output ($($info.Length) bytes)"
Write-Host "sha256 $((Get-FileHash -Algorithm SHA256 $output).Hash.ToLowerInvariant())"
