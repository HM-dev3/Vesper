param(
  [Parameter(Mandatory = $true)][string]$Version,
  [string]$LatestBuild = '',
  [string]$ReleaseUrl = 'https://github.com/HM-dev3/Vesper/releases/latest',
  [string]$AndroidUrl = '',
  [string]$WindowsUrl = '',
  [string]$NotesEn = '',
  [string]$NotesFaAf = '',
  [string]$DeadlineUtc = '',
  [string]$OutDir = 'public/vesper',
  [string]$Key = 'keys/version_signing_key.hex',
  [switch]$AlsoStageRoot
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $RepoRoot
try {
  $now = [DateTime]::UtcNow
  $releaseUtc = $now.ToString('yyyy-MM-ddTHH:mm:ssZ')
  if ([string]::IsNullOrWhiteSpace($DeadlineUtc)) {
    $deadlineUtc = $now.AddDays(7).ToString('yyyy-MM-ddTHH:mm:ssZ')
  } else {
    $deadlineUtc = ([DateTime]::Parse($DeadlineUtc, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AdjustToUniversal)).ToString('yyyy-MM-ddTHH:mm:ssZ')
  }

  $manifest = [ordered]@{
    latest_version       = $Version
    release_utc          = $releaseUtc
    deadline_utc         = $deadlineUtc
    release_page_url     = $ReleaseUrl
  }
  if (-not [string]::IsNullOrWhiteSpace($LatestBuild)) {
    $manifest['latest_build'] = [int]$LatestBuild
  }
  if (-not [string]::IsNullOrWhiteSpace($AndroidUrl)) {
    $manifest['android_download_url'] = $AndroidUrl
  }
  if (-not [string]::IsNullOrWhiteSpace($WindowsUrl)) {
    $manifest['windows_download_url'] = $WindowsUrl
  }
  if (-not [string]::IsNullOrWhiteSpace($NotesEn)) {
    $manifest['notes_en'] = $NotesEn
  }
  if (-not [string]::IsNullOrWhiteSpace($NotesFaAf)) {
    $manifest['notes_fa_af'] = $NotesFaAf
  }

  $json = $manifest | ConvertTo-Json -Depth 4
  $utf8 = New-Object System.Text.UTF8Encoding($false)
  New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
  $manifestPath = Join-Path $OutDir 'version.json'
  [System.IO.File]::WriteAllText((Join-Path $RepoRoot $manifestPath), $json + "`n", $utf8)

  & cargo run -q -p node_aggregator --bin vesper-sign-release -- sign $manifestPath --key $Key
  if ($LASTEXITCODE -ne 0) { throw "vesper-sign-release failed with exit code $LASTEXITCODE" }

  & cargo run -q -p node_aggregator --bin vesper-sign-release -- verify $manifestPath (Join-Path $OutDir 'version.sig')
  if ($LASTEXITCODE -ne 0) { throw 'signed manifest did not verify against the embedded key' }

  if ($AlsoStageRoot) {
    [System.IO.File]::WriteAllText((Join-Path $RepoRoot 'version.json'), $json + "`n", $utf8)
    Copy-Item (Join-Path $OutDir 'version.sig') (Join-Path $RepoRoot 'version.sig') -Force
  }

  Get-Item $manifestPath, (Join-Path $OutDir 'version.sig') | Format-Table FullName, Length
  Write-Host "release_utc  $releaseUtc"
  Write-Host "deadline_utc $deadlineUtc"
  Write-Host 'Upload version.json and version.sig together to https://hasibm.com/vesper/'
} finally {
  Pop-Location
}
