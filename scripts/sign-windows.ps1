param(
  [string]$File = "bin\agy-desktop.exe",
  [string]$PfxPath = $env:AGY_SIGN_PFX,
  [string]$PfxPassword = $env:AGY_SIGN_PASSWORD,
  [string]$TimestampUrl = "http://timestamp.digicert.com"
)
# Code signing is optional. Without a trusted Authenticode certificate SmartScreen will still warn
# for unsigned community builds; a self-signed certificate does not remove SmartScreen warnings.
if (-not $PfxPath -or -not (Test-Path $PfxPath)) {
  Write-Host "No code-signing certificate configured (set AGY_SIGN_PFX / AGY_SIGN_PASSWORD). Skipping signing."
  exit 0
}
$signtool = Get-Command signtool.exe -ErrorAction SilentlyContinue
if (-not $signtool) {
  Write-Error "signtool.exe not found. Install the Windows SDK or run this on a machine with Visual Studio Build Tools."
  exit 1
}
& $signtool.Source sign /fd SHA256 /tr $TimestampUrl /td SHA256 /f $PfxPath /p $PfxPassword $File
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Host "Signed $File"
