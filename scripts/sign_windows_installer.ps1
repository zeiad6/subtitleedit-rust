<#
.SYNOPSIS
  Authenticode-sign the Windows NSIS installer with a production or ephemeral
  test code-signing certificate (D-019).

.DESCRIPTION
  Signs a PE installer with SHA-256 Authenticode and an RFC 3161 timestamp
  server, then verifies the resulting signature with Get-AuthenticodeSignature.

  Three key sources are supported and exactly one must be chosen:
    * -CertificateThumbprint <sha1>  use a code-signing certificate already in
      Cert:\CurrentUser\My (for example an HSM-backed or pre-provisioned
      certificate on a protected runner);
    * -PfxPath <file>                import an owner-held PFX into
      Cert:\CurrentUser\My for this run and remove it afterwards. The password
      is read from WINDOWS_SIGNING_PFX_PASSWORD (never pass it on the command
      line in CI);
    * -TestCertificate               create an ephemeral self-signed
      code-signing certificate, sign, and remove it afterwards. A test
      certificate proves the signing mechanics only. It is NOT a production
      publisher identity and is NOT trusted by SmartScreen or other machines.

  Timestamping defaults to http://timestamp.digicert.com. Pass -TimestampUrl ""
  only for a local test-certificate smoke test without network access; a
  production signature must be timestamped.

  This script never prints private keys or passwords.

.PARAMETER Installer
  Path to subtitle-edit-<version>-windows-x64-setup.exe.

.PARAMETER CertificateThumbprint
  SHA-1 thumbprint of a code-signing certificate in Cert:\CurrentUser\My.

.PARAMETER PfxPath
  Path to a password-protected PKCS#12 code-signing certificate.

.PARAMETER TimestampUrl
  RFC 3161 timestamp server URL (default: http://timestamp.digicert.com).

.PARAMETER NoTimestamp
  Skip timestamping. Allowed only with -TestCertificate for an offline local
  smoke test; production and PFX/thumbprint signing must be timestamped.

.PARAMETER TestCertificate
  Create and use an ephemeral self-signed test certificate.

.PARAMETER KeepTestCertificate
  Keep the ephemeral test certificate in Cert:\CurrentUser\My (prints its
  thumbprint) so verify_windows_installer.ps1 -SignatureMode TestCertificate
  can check the signer. Never use this for production keys.

.EXAMPLE
  pwsh -File scripts/sign_windows_installer.ps1 -Installer .\setup.exe -CertificateThumbprint ABC...

.EXAMPLE
  pwsh -File scripts/sign_windows_installer.ps1 -Installer .\setup.exe -TestCertificate
#>
param(
    [Parameter(Mandatory = $true)][string]$Installer,
    [string]$CertificateThumbprint = "",
    [string]$PfxPath = "",
    [string]$TimestampUrl = "http://timestamp.digicert.com",
    [switch]$NoTimestamp,
    [switch]$TestCertificate,
    [switch]$KeepTestCertificate
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $Installer)) { throw "installer not found: $Installer" }
$installerPath = (Resolve-Path -LiteralPath $Installer).Path
$item = Get-Item -LiteralPath $installerPath
if ($item.Length -le 0) { throw "installer is empty: $installerPath" }
$header = [System.IO.File]::ReadAllBytes($installerPath)
if ($header.Length -lt 2 -or $header[0] -ne 0x4D -or $header[1] -ne 0x5A) {
    throw "installer is not a PE executable (missing MZ header): $installerPath"
}

if (-not $CertificateThumbprint -and -not $PfxPath -and -not $TestCertificate) {
    throw "choose one signing source: -CertificateThumbprint, -PfxPath or -TestCertificate"
}
$selected = 0
if ($CertificateThumbprint) { $selected++ }
if ($PfxPath) { $selected++ }
if ($TestCertificate) { $selected++ }
if ($selected -ne 1) { throw "choose exactly one of -CertificateThumbprint, -PfxPath or -TestCertificate" }
if ($NoTimestamp -and -not $TestCertificate) { throw "-NoTimestamp is allowed only with -TestCertificate; production signatures must be timestamped" }
if ($NoTimestamp) { $TimestampUrl = "" }

$beforeHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $installerPath).Hash.ToLowerInvariant()
Write-Host "signing $installerPath"
Write-Host "sha256 before signing: $beforeHash"

$cert = $null
$removeAfter = $false
$isTest = [bool]$TestCertificate

if ($TestCertificate) {
    $isTest = $true
    $cert = New-SelfSignedCertificate `
        -Type CodeSigningCert `
        -Subject "CN=Subtitle Edit TEST CERTIFICATE (NOT PRODUCTION TRUST)" `
        -CertStoreLocation "Cert:\CurrentUser\My" `
        -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 `
        -NotAfter (Get-Date).AddDays(2)
    $removeAfter = -not $KeepTestCertificate
    Write-Host "WARNING: using an ephemeral self-signed TEST certificate; this is NOT production publisher trust"
} elseif ($PfxPath) {
    if (-not (Test-Path -LiteralPath $PfxPath)) { throw "PFX not found: $PfxPath" }
    $passwordText = $env:WINDOWS_SIGNING_PFX_PASSWORD
    if (-not $passwordText) { throw "WINDOWS_SIGNING_PFX_PASSWORD must be set for -PfxPath" }
    $secure = ConvertTo-SecureString -String $passwordText -AsPlainText -Force
    $cert = Import-PfxCertificate -FilePath ((Resolve-Path -LiteralPath $PfxPath).Path) -CertStoreLocation "Cert:\CurrentUser\My" -Password $secure
    if ($cert.HasPrivateKey -eq $false) { throw "imported certificate has no private key" }
    $removeAfter = $true
} else {
    $storePath = "Cert:\CurrentUser\My\$($CertificateThumbprint.ToUpperInvariant())"
    if (-not (Test-Path -LiteralPath $storePath)) {
        throw "code-signing certificate $CertificateThumbprint was not found in Cert:\CurrentUser\My"
    }
    $cert = Get-Item -LiteralPath $storePath
    if ($cert.HasPrivateKey -eq $false) { throw "certificate $CertificateThumbprint has no private key in this profile" }
}

try {
    Write-Host "signer subject: $($cert.Subject)"
    Write-Host "signer thumbprint: $($cert.Thumbprint)"
    if ($cert.Subject -match "TEST CERTIFICATE") { $isTest = $true }

    $signParams = @{
        LiteralPath  = $installerPath
        Certificate  = $cert
        HashAlgorithm = "SHA256"
    }
    if ($TimestampUrl) { $signParams.TimestampServer = $TimestampUrl }
    $signResult = Set-AuthenticodeSignature @signParams
    if (-not $signResult -or -not $signResult.SignerCertificate) {
        throw "Set-AuthenticodeSignature did not produce a signer certificate (status $([string]$signResult.Status)): $($signResult.StatusMessage)"
    }
    if ($signResult.SignerCertificate.Thumbprint -ne $cert.Thumbprint) {
        throw "signed installer thumbprint $($signResult.SignerCertificate.Thumbprint) does not match selected $($cert.Thumbprint)"
    }

    $verify = Get-AuthenticodeSignature -LiteralPath $installerPath
    $status = [string]$verify.Status
    Write-Host "signature status: $status"
    if ($verify.TimeStamperCertificate) {
        Write-Host "timestamped by: $($verify.TimeStamperCertificate.Subject)"
    } elseif ($TimestampUrl) {
        throw "signature has no timestamp certificate even though a timestamp server was requested"
    } else {
        Write-Host "WARNING: no timestamp was requested (test-certificate smoke test only)"
    }
    if ($isTest) {
        if ($status -eq "NotSigned") { throw "test certificate signature was not applied" }
        Write-Host "WARNING: test-certificate status '$status' is expected to be untrusted on other machines; do not claim production trust"
    } else {
        if ($status -ne "Valid") {
            throw "production Authenticode verification failed: $status ($($verify.StatusMessage))"
        }
    }
    $afterHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $installerPath).Hash.ToLowerInvariant()
    Write-Host "sha256 after signing: $afterHash"
    if ($afterHash -eq $beforeHash) { throw "installer bytes did not change after signing" }
    Write-Host "signed $installerPath ($($item.Length) bytes)"
} finally {
    if ($removeAfter -and $cert) {
        Remove-Item -LiteralPath "Cert:\CurrentUser\My\$($cert.Thumbprint)" -Force -ErrorAction SilentlyContinue
    }
}
