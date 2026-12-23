param(
  [string]$Version = '1.0.0',
  [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$AppDir = Join-Path $RepoRoot 'app'
$SymbolsDir = Join-Path $RepoRoot "dist/symbols/$Version/android"
$DistDir = Join-Path $RepoRoot "dist/releases/v$Version/android"
$Sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { Join-Path $env:LOCALAPPDATA 'Android/Sdk' }
$BuildTools = Get-ChildItem (Join-Path $Sdk 'build-tools') -Directory |
  Sort-Object Name -Descending |
  Select-Object -First 1
$Zipalign = Join-Path $BuildTools.FullName 'zipalign.exe'
$Apksigner = Join-Path $BuildTools.FullName 'apksigner.bat'

New-Item -ItemType Directory -Force -Path $SymbolsDir, $DistDir | Out-Null

function Find-Flutter {
  $command = Get-Command flutter -ErrorAction SilentlyContinue
  if ($command) { return $command.Source }
  foreach ($candidate in @('D:\flutter\flutter\bin\flutter.bat', 'D:\tooling\flutter\bin\flutter.bat')) {
    if (Test-Path $candidate) { return $candidate }
  }
  throw 'flutter was not found on PATH.'
}

$Flutter = Find-Flutter

if (-not $SkipBuild) {
  Push-Location $AppDir
  try {
    Write-Host 'Building the obfuscated universal APK...'
    & $Flutter build apk --release --obfuscate "--split-debug-info=$SymbolsDir" --target-platform android-arm,android-arm64,android-x64
    if ($LASTEXITCODE -ne 0) { throw "flutter build apk failed with exit code $LASTEXITCODE" }
    Copy-Item (Join-Path $AppDir 'build/app/outputs/flutter-apk/app-release.apk') (Join-Path $DistDir "vesper-v$Version-universal.apk") -Force

    Write-Host 'Building the obfuscated per-ABI APKs...'
    & $Flutter build apk --release --obfuscate "--split-debug-info=$SymbolsDir" --split-per-abi
    if ($LASTEXITCODE -ne 0) { throw "flutter build apk --split-per-abi failed with exit code $LASTEXITCODE" }
    Copy-Item (Join-Path $AppDir 'build/app/outputs/flutter-apk/app-arm64-v8a-release.apk') (Join-Path $DistDir "vesper-v$Version-arm64-v8a.apk") -Force
    Copy-Item (Join-Path $AppDir 'build/app/outputs/flutter-apk/app-armeabi-v7a-release.apk') (Join-Path $DistDir "vesper-v$Version-armeabi-v7a.apk") -Force
    Copy-Item (Join-Path $AppDir 'build/app/outputs/flutter-apk/app-x86_64-release.apk') (Join-Path $DistDir "vesper-v$Version-x86_64.apk") -Force
  } finally {
    Pop-Location
  }
}

$artifacts = @(
  "vesper-v$Version-arm64-v8a.apk",
  "vesper-v$Version-armeabi-v7a.apk",
  "vesper-v$Version-x86_64.apk",
  "vesper-v$Version-universal.apk"
)

$sums = @()
foreach ($name in $artifacts) {
  $path = Join-Path $DistDir $name
  if (-not (Test-Path $path)) { throw "missing artifact $path" }
  if (Test-Path $Zipalign) {
    & $Zipalign -v -c -P 16 4 $path | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "zipalign verification failed for $name" }
  }
  if (Test-Path $Apksigner) {
    & $Apksigner verify --verbose --print-certs $path | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "apksigner verification failed for $name" }
  }
  $hash = (Get-FileHash $path -Algorithm SHA256).Hash.ToLowerInvariant()
  $size = (Get-Item $path).Length
  Write-Host ("{0}  {1} bytes  SHA-256 {2}" -f $name, $size, $hash)
  $sums += "{0}  {1}" -f $hash, $name
}
[System.IO.File]::WriteAllText((Join-Path $DistDir 'SHA256SUMS-android.txt'), (($sums -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding($false)))
Write-Host "Wrote $(Join-Path $DistDir 'SHA256SUMS-android.txt')"
