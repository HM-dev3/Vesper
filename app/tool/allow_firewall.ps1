$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$Binaries = @(
  (Join-Path $Root 'app/build/windows/x64/runner/Release/sing-box.exe'),
  (Join-Path $Root 'app/build/windows/x64/runner/Debug/sing-box.exe')
)
foreach ($exe in $Binaries) {
  if (-not (Test-Path $exe)) { continue }
  $name = "Vesper sing-box ($(Split-Path -Leaf (Split-Path -Parent $exe)))"
  if (-not (Get-NetFirewallRule -DisplayName $name -ErrorAction SilentlyContinue)) {
    New-NetFirewallRule -DisplayName $name -Direction Outbound -Program $exe -Action Allow -Profile Any | Out-Null
    New-NetFirewallRule -DisplayName "$name inbound" -Direction Inbound -Program $exe -Action Allow -Profile Any | Out-Null
    Write-Host "Allowed $exe"
  }
}
