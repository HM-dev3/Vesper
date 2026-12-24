param(
  [switch]$Mobile,
  [string]$RepoRoot = (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
)

$ErrorActionPreference = 'Stop'
$Version = '1.14.11'
$ZipUrl = "https://github.com/SagerNet/sing-box/releases/download/v$Version/sing-box-$Version-windows-amd64.zip"
$ZipSha = '8cccfc8e6c8f1fe5c52095f62140b86c0b507a94b94010db4281b7dec7c27405'
$ExeSha = '221a7ecb4e3caa723f77976ed4e085d625f54d776d1425492aeef4a90cb814d6'
$WintunUrl = 'https://www.wintun.net/builds/wintun-0.14.1.zip'
$WintunZipSha = '07c256185d6ee3652e09fa55c0b673e2624b565e02c4b9091c79ca7d2f24ef51'
$WintunDllSha = 'e5da8447dc2c320edc0fc52fa01885c103de8c118481f683643cacc3220dafce'
$DestDir = Join-Path $RepoRoot 'app/tool/vendor/windows-amd64'
$ExePath = Join-Path $DestDir 'sing-box.exe'
$WintunPath = Join-Path $DestDir 'wintun.dll'

New-Item -ItemType Directory -Force -Path $DestDir | Out-Null
$Tmp = Join-Path ([System.IO.Path]::GetTempPath()) ('vesper-singbox-' + [guid]::NewGuid())
New-Item -ItemType Directory -Force -Path $Tmp | Out-Null
try {
  $Zip = Join-Path $Tmp 'sing-box.zip'
  Write-Host "Downloading pinned sing-box $Version..."
  Invoke-WebRequest -Uri $ZipUrl -OutFile $Zip -UseBasicParsing
  $zipHash = (Get-FileHash $Zip -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($zipHash -ne $ZipSha) { throw "sing-box zip SHA-256 mismatch: $zipHash" }
  Expand-Archive -Path $Zip -DestinationPath $Tmp -Force
  $Extracted = Get-ChildItem -Path $Tmp -Recurse -Filter 'sing-box.exe' | Select-Object -First 1
  if ($null -eq $Extracted) { throw 'sing-box.exe not found in the pinned archive' }
  $exeHash = (Get-FileHash $Extracted.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($exeHash -ne $ExeSha) { throw "sing-box.exe SHA-256 mismatch: $exeHash" }
  Copy-Item $Extracted.FullName $ExePath -Force
  Write-Host "Staged verified engine: $ExePath ($exeHash)"

  $WintunZip = Join-Path $Tmp 'wintun.zip'
  Write-Host 'Downloading pinned Wintun 0.14.1...'
  Invoke-WebRequest -Uri $WintunUrl -OutFile $WintunZip -UseBasicParsing
  $wintunZipHash = (Get-FileHash $WintunZip -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($wintunZipHash -ne $WintunZipSha) { throw "wintun zip SHA-256 mismatch: $wintunZipHash" }
  Expand-Archive -Path $WintunZip -DestinationPath $Tmp -Force
  $WintunExtracted = Join-Path $Tmp 'wintun/bin/amd64/wintun.dll'
  if (-not (Test-Path $WintunExtracted)) { throw 'wintun.dll not found in the pinned archive' }
  $wintunHash = (Get-FileHash $WintunExtracted -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($wintunHash -ne $WintunDllSha) { throw "wintun.dll SHA-256 mismatch: $wintunHash" }
  Copy-Item $WintunExtracted $WintunPath -Force
  Write-Host "Staged verified Wintun runtime: $WintunPath ($wintunHash)"
} finally {
  Remove-Item $Tmp -Recurse -Force -ErrorAction SilentlyContinue
}

if ($Mobile) {
  Write-Warning @'
Android/macOS libbox is not published as libbox.aar / Libbox.xcframework in the
official 1.14.11 release assets or Maven. Build it from the sing-box source with
Go/gomobile (Android on any host with NDK; macOS xcframework on macOS/Xcode).
See docs/mobile_engine.md. No unverified binary is staged.
'@
}
