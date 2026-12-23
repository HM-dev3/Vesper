param(
  [string]$AppDir = (Split-Path -Parent $MyInvocation.MyCommand.Path)
)

$ErrorActionPreference = 'SilentlyContinue'
$targets = @(
  @('Vesper vesper.exe', (Join-Path $AppDir 'vesper.exe')),
  @('Vesper sing-box.exe', (Join-Path $AppDir 'sing-box.exe'))
)
foreach ($target in $targets) {
  $base = [string]$target[0]
  $path = [string]$target[1]
  foreach ($direction in @('Outbound', 'Inbound')) {
    $display = "$base $direction"
    $existing = Get-NetFirewallRule -DisplayName $display -ErrorAction SilentlyContinue
    $matches = $false
    if ($existing) {
      $filter = $existing | Get-NetFirewallApplicationFilter -ErrorAction SilentlyContinue
      $program = [string]($filter | Select-Object -ExpandProperty Program -First 1)
      if ($program -and ($program -ieq $path)) {
        $matches = $true
      } else {
        $existing | Remove-NetFirewallRule -ErrorAction SilentlyContinue
      }
    }
    if (-not $matches) {
      New-NetFirewallRule -DisplayName $display -Direction $direction -Program $path -Action Allow -Profile Any | Out-Null
    }
  }
}
