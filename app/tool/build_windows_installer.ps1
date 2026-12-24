param(
  [string]$Version = '1.0.0',
  [switch]$Rebuild
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$ReleaseDir = Join-Path $RepoRoot 'app/build/windows/x64/runner/Release'
$SymbolsDir = Join-Path $RepoRoot "dist/symbols/$Version/windows"
$DistDir = Join-Path $RepoRoot "dist/releases/v$Version/windows"
$IssPath = Join-Path $RepoRoot 'installer/windows/vesper.iss'
$PortableZip = Join-Path $DistDir "Vesper-$Version-windows-x64-portable.zip"

function Find-Iscc {
  $candidates = @(
    (Join-Path $env:LOCALAPPDATA 'Programs/Inno Setup 6/ISCC.exe'),
    (Join-Path $env:ProgramFiles 'Inno Setup 6/ISCC.exe'),
    (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6/ISCC.exe')
  )
  foreach ($candidate in $candidates) {
    if ($candidate -and (Test-Path $candidate)) { return $candidate }
  }
  $command = Get-Command ISCC.exe -ErrorAction SilentlyContinue
  if ($command) { return $command.Source }
  return $null
}

function Install-InnoViaWinget {
  $winget = Get-Command winget.exe -ErrorAction SilentlyContinue
  if (-not $winget) { return $false }
  Write-Host 'Installing Inno Setup via winget (current user)...'
  & $winget.Source install --id JRSoftware.InnoSetup -e --scope user --silent --accept-package-agreements --accept-source-agreements | Out-Host
  return (Find-Iscc) -ne $null
}

if ($Rebuild -or -not (Test-Path (Join-Path $ReleaseDir 'vesper.exe'))) {
  Get-Process vesper -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Seconds 1
  $flutterCommand = Get-Command flutter -ErrorAction SilentlyContinue
  if ($flutterCommand) {
    $flutter = $flutterCommand.Source
  } else {
    $flutterPath = 'D:\flutter\flutter\bin\flutter.bat'
    if (-not (Test-Path $flutterPath)) { throw 'flutter was not found on PATH; build the Windows release first.' }
    $flutter = $flutterPath
  }
  Push-Location (Join-Path $RepoRoot 'app')
  try {
    New-Item -ItemType Directory -Force -Path $SymbolsDir | Out-Null
    & $flutter build windows --release --obfuscate "--split-debug-info=$SymbolsDir"
    if ($LASTEXITCODE -ne 0) { throw "flutter build windows failed with exit code $LASTEXITCODE" }
  } finally {
    Pop-Location
  }
}

foreach ($required in @('vesper.exe', 'vpn_core.dll', 'sing-box.exe', 'wintun.dll', 'adblock.srs', 'direct-ru.srs', 'direct-ir.srs', 'data/flutter_assets', 'data/app.so')) {
  if (-not (Test-Path (Join-Path $ReleaseDir $required))) {
    throw "the release bundle is incomplete: $required is missing"
  }
}

$engineHash = (Get-FileHash (Join-Path $ReleaseDir 'sing-box.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
if ($engineHash -ne '221a7ecb4e3caa723f77976ed4e085d625f54d776d1425492aeef4a90cb814d6') {
  throw "sing-box.exe checksum mismatch: $engineHash"
}
$wintunHash = (Get-FileHash (Join-Path $ReleaseDir 'wintun.dll') -Algorithm SHA256).Hash.ToLowerInvariant()
if ($wintunHash -ne 'e5da8447dc2c320edc0fc52fa01885c103de8c118481f683643cacc3220dafce') {
  throw "wintun.dll checksum mismatch: $wintunHash"
}

Write-Host 'Sealing release binaries with the Ed25519 version key...'
Push-Location $RepoRoot
try {
  & cargo run -q -p node_aggregator --bin vesper-sign-release -- integrity $ReleaseDir
  if ($LASTEXITCODE -ne 0) { throw "vesper-sign-release integrity failed with exit code $LASTEXITCODE" }
} finally {
  Pop-Location
}
foreach ($sealed in @('integrity.json', 'integrity.sig')) {
  if (-not (Test-Path (Join-Path $ReleaseDir $sealed))) {
    throw "the binary integrity seal is incomplete: $sealed is missing"
  }
}

$iscc = Find-Iscc
if (-not $iscc) {
  if (-not (Install-InnoViaWinget)) {
    throw 'Inno Setup 6 (ISCC.exe) was not found and winget installation failed.'
  }
  $iscc = Find-Iscc
}

New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
Get-ChildItem -Path $DistDir -Filter "Vesper-Setup-$Version-x64.exe" -ErrorAction SilentlyContinue | Remove-Item -Force
Get-ChildItem -Path $DistDir -Filter "Vesper-$Version-windows-x64-portable.zip" -ErrorAction SilentlyContinue | Remove-Item -Force

Write-Host "Compiling the Vesper installer with $iscc ..."
& $iscc "/DAppVersion=$Version" $IssPath | Out-Host
if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE" }

$setup = Join-Path $DistDir "Vesper-Setup-$Version-x64.exe"
if (-not (Test-Path $setup)) { throw "the installer was not produced at $setup" }

Write-Host 'Packaging the portable archive...'
$stage = Join-Path ([System.IO.Path]::GetTempPath()) ("vesper-portable-" + [guid]::NewGuid())
New-Item -ItemType Directory -Force -Path $stage | Out-Null
try {
  Copy-Item -Path (Join-Path $ReleaseDir '*') -Destination $stage -Recurse -Force
  Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $PortableZip -CompressionLevel Optimal
} finally {
  Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
}

foreach ($artifact in @($setup, $PortableZip)) {
  $item = Get-Item $artifact
  $hash = (Get-FileHash $artifact -Algorithm SHA256).Hash.ToLowerInvariant()
  Write-Host ("{0}  {1} bytes  SHA-256 {2}" -f $item.FullName, $item.Length, $hash)
}

$sumsPath = Join-Path $DistDir 'SHA256SUMS-windows.txt'
$sums = foreach ($artifact in @($setup, $PortableZip)) {
  $hash = (Get-FileHash $artifact -Algorithm SHA256).Hash.ToLowerInvariant()
  "{0}  {1}" -f $hash, (Split-Path -Leaf $artifact)
}
[System.IO.File]::WriteAllText($sumsPath, (($sums -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding($false)))
Write-Host "Wrote $sumsPath"
