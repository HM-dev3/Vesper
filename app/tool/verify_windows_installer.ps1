param(
  [string]$Version = '1.0.0'
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$ReleaseDir = Join-Path $RepoRoot 'app/build/windows/x64/runner/Release'
$IssPath = Join-Path $RepoRoot 'installer/windows/vesper_sandbox.iss'
$OutputDir = Join-Path $RepoRoot 'dist/windows/sandbox'
$Setup = Join-Path $OutputDir 'Vesper-Sandbox-x64.exe'
$SandboxDir = Join-Path $env:LOCALAPPDATA 'VesperSandbox'

function Find-Iscc {
  $candidates = @(
    (Join-Path $env:LOCALAPPDATA 'Programs/Inno Setup 6/ISCC.exe'),
    (Join-Path $env:ProgramFiles 'Inno Setup 6/ISCC.exe'),
    (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6/ISCC.exe')
  )
  foreach ($candidate in $candidates) {
    if ($candidate -and (Test-Path $candidate)) { return $candidate }
  }
  return $null
}

$iscc = Find-Iscc
if (-not $iscc) { throw 'ISCC.exe was not found.' }
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
& $iscc "/DAppVersion=$Version" $IssPath | Out-Host
if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE" }

if (Test-Path $SandboxDir) { Remove-Item $SandboxDir -Recurse -Force }
$installer = Start-Process -FilePath $Setup -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', "/DIR=$SandboxDir" -Wait -PassThru
if ($installer.ExitCode -ne 0) { throw "sandbox install failed with exit code $($installer.ExitCode)" }
Start-Sleep -Seconds 1

$checked = @('vesper.exe', 'vpn_core.dll', 'sing-box.exe', 'wintun.dll', 'adblock.srs', 'vesper_cleanup.ps1', 'vesper_install.ps1', 'data/flutter_assets/AssetManifest.bin')
foreach ($relative in $checked) {
  $path = Join-Path $SandboxDir $relative
  if (-not (Test-Path $path)) { throw "sandbox is missing $relative" }
}
foreach ($relative in @('vesper.exe', 'vpn_core.dll', 'sing-box.exe', 'wintun.dll', 'adblock.srs')) {
  $source = (Get-FileHash (Join-Path $ReleaseDir $relative) -Algorithm SHA256).Hash
  $installed = (Get-FileHash (Join-Path $SandboxDir $relative) -Algorithm SHA256).Hash
  if ($source -ne $installed) { throw "payload mismatch for $relative" }
  Write-Host "payload verified: $relative $installed"
}

$uninstaller = Join-Path $SandboxDir 'unins000.exe'
if (-not (Test-Path $uninstaller)) { throw 'the uninstaller was not installed' }
$uninstall = Start-Process -FilePath $uninstaller -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru
if ($uninstall.ExitCode -ne 0) { throw "sandbox uninstall failed with exit code $($uninstall.ExitCode)" }
for ($attempt = 0; $attempt -lt 20; $attempt++) {
  if (-not (Test-Path $SandboxDir)) { break }
  Start-Sleep -Milliseconds 500
}
if (Test-Path $SandboxDir) {
  $leftovers = (Get-ChildItem $SandboxDir -Recurse -ErrorAction SilentlyContinue | Measure-Object).Count
  throw "the sandbox directory was not removed ($leftovers leftovers)"
}
Write-Host 'sandbox install, payload hash parity and silent uninstall verified'
