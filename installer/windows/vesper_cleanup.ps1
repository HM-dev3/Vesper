param(
  [string]$AppDir = (Split-Path -Parent $MyInvocation.MyCommand.Path)
)

$ErrorActionPreference = 'SilentlyContinue'
$ProgressPreference = 'SilentlyContinue'

foreach ($name in @('vesper', 'sing-box')) {
  Get-Process -Name $name -ErrorAction SilentlyContinue | Stop-Process -Force
}

Get-NetFirewallRule -DisplayName '*Vesper*' -ErrorAction SilentlyContinue | Remove-NetFirewallRule
Get-NetFirewallRule -Name 'VesperAppFirewall*' -ErrorAction SilentlyContinue | Remove-NetFirewallRule
Get-NetFirewallRule -DisplayName 'VesperAppFirewall*' -ErrorAction SilentlyContinue | Remove-NetFirewallRule
if (Test-Path $env:LOCALAPPDATA\Vesper\firewall_rules.txt) {
  Get-Content $env:LOCALAPPDATA\Vesper\firewall_rules.txt | ForEach-Object {
    if (-not [string]::IsNullOrWhiteSpace($_)) {
      netsh advfirewall firewall delete rule name="$_" | Out-Null
    }
  }
  Remove-Item $env:LOCALAPPDATA\Vesper\firewall_rules.txt -Force -ErrorAction SilentlyContinue
}

$journal = Join-Path $env:LOCALAPPDATA 'Vesper\recovery.json'
if (Test-Path $journal) {
  try {
    $state = Get-Content $journal -Raw | ConvertFrom-Json
    $inet = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
    if ($state.proxy) {
      if ($null -ne $state.proxy.enable) {
        Set-ItemProperty -Path $inet -Name ProxyEnable -Value ([int]$state.proxy.enable)
      } else {
        Remove-ItemProperty -Path $inet -Name ProxyEnable
      }
      if ($state.proxy.server) {
        Set-ItemProperty -Path $inet -Name ProxyServer -Value ([string]$state.proxy.server)
      } else {
        Remove-ItemProperty -Path $inet -Name ProxyServer
      }
      if ($state.proxy.bypass) {
        Set-ItemProperty -Path $inet -Name ProxyOverride -Value ([string]$state.proxy.bypass)
      } else {
        Remove-ItemProperty -Path $inet -Name ProxyOverride
      }
    }
    if ($state.dns) {
      foreach ($adapter in $state.dns.adapters) {
        $alias = [string]$adapter.alias
        foreach ($family in @('ipv4', 'ipv6')) {
          if ($family -eq 'ipv4') {
            $static = [bool]$adapter.static_v4
            $servers = @($adapter.v4)
          } else {
            $static = [bool]$adapter.static_v6
            $servers = @($adapter.v6)
          }
          if (-not $static -or $servers.Count -eq 0) {
            netsh interface $family set dnsservers name="$alias" source=dhcp | Out-Null
          } else {
            $first = $servers[0]
            netsh interface $family set dnsservers name="$alias" source=static address=$first register=primary validate=no | Out-Null
            for ($i = 1; $i -lt $servers.Count; $i++) {
              netsh interface $family add dnsservers name="$alias" address=$servers[$i] index=$($i + 1) validate=no | Out-Null
            }
          }
        }
      }
    }
    Remove-Item $journal -Force
  } catch {
  }
}

foreach ($entry in @(
  @{ Path = 'HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces'; IsV6 = $false },
  @{ Path = 'HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip6\Parameters\Interfaces'; IsV6 = $true }
)) {
  if (-not (Test-Path $entry.Path)) { continue }
  $targets = @()
  Get-ChildItem -Path $entry.Path | ForEach-Object {
    $targets += $_.PSPath
    Get-ChildItem -Path $_.PSPath | ForEach-Object { $targets += $_.PSPath }
  }
  foreach ($regPath in $targets) {
    foreach ($propName in @('NameServer', 'ProfileNameServer')) {
      $item = Get-ItemProperty -Path $regPath -Name $propName
      if ($null -eq $item) { continue }
      $raw = [string]$item.$propName
      if ([string]::IsNullOrWhiteSpace($raw)) { continue }
      $tokens = @($raw -split '[,\s]+' | Where-Object { $_ -ne '' })
      $found = $false
      $kept = @()
      foreach ($t in $tokens) {
        if ((-not $entry.IsV6 -and ($t -eq '127.0.0.1' -or $t -eq '127.0.0.2')) -or
            ($entry.IsV6 -and $t -eq '::1')) {
          $found = $true
        } else {
          $kept += $t
        }
      }
      if ($found) {
        Set-ItemProperty -Path $regPath -Name $propName -Value ($kept -join ',')
      }
    }
  }
}

Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Vesper'
ipconfig /flushdns | Out-Null
