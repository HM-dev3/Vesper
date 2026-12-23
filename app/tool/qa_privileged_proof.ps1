param(
  [string]$RepoRoot = (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
)

$ErrorActionPreference = 'Continue'
$Host.UI.RawUI.WindowTitle = 'Vesper privileged QA proof'

function Assert-Admin {
  $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
  $principal = [Security.Principal.WindowsPrincipal]$identity
  if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Host 'This proof requires Administrator. Relaunching with UAC...'
    $command = "& '{0}'" -f $PSCommandPath
    Start-Process powershell.exe -Verb RunAs -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-NoExit', '-Command', $command)
    exit
  }
}

Assert-Admin

$qa = Join-Path $RepoRoot 'target/release/windows_qa.exe'
$manifest = Join-Path $RepoRoot 'app/assets/directory/manifest.json'
$signature = Join-Path $RepoRoot 'app/assets/directory/manifest.sig'
$logDir = Join-Path $RepoRoot 'dist/releases/1.0.0/windows'
$log = Join-Path $logDir 'qa_privileged_proof.log'
New-Item -ItemType Directory -Force -Path $logDir | Out-Null
$dataDir = Join-Path $env:TEMP 'vesper-qa-elevated'
Remove-Item $dataDir -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $dataDir | Out-Null

function Tee-Log([string]$text) {
  Write-Host $text
  Add-Content -Path $log -Value $text
}

function Speed-Table([string]$label, [string]$proxy) {
  $curlArgs = @('-s', '-o', 'NUL', '-w', '%{speed_download} %{time_total}')
  if ($proxy) {
    $curlArgs += @('--proxy', $proxy)
  }
  $curlArgs += 'https://speed.cloudflare.com/__down?bytes=25000000'
  $started = Get-Date
  $result = & curl.exe @curlArgs
  $elapsed = ((Get-Date) - $started).TotalMilliseconds
  $parts = ($result -split ' ')
  $bytesPerSecond = [double]$parts[0]
  $mbps = [math]::Round($bytesPerSecond * 8 / 1e6, 2)
  $mbs = [math]::Round($bytesPerSecond / 1e6, 2)
  Tee-Log ("BENCH {0} connect_ms={1} download_mbps={2} download_MBps={3}" -f $label, [math]::Round($elapsed), $mbps, $mbs)
}

function Exit-Ip([string]$label, [string]$proxy) {
  $curlArgs = @('-s', '--max-time', '20')
  if ($proxy) {
    $curlArgs += @('--proxy', $proxy)
  }
  $curlArgs += 'https://api.ipify.org'
  $ip = (& curl.exe @curlArgs) | Out-String
  Tee-Log ("EXITIP {0} {1}" -f $label, $ip.Trim())
}

function Run-Hold([string]$label, [string]$mode, [string]$pick, [string]$extra, [string]$country) {
  Tee-Log "===== $label ====="
  $runLog = Join-Path $env:TEMP ("vesper-qa-" + [guid]::NewGuid() + '.log')
  $qaArgs = @('tunnel', $dataDir, 'tun', 'hold', $manifest, $signature, $pick, $mode)
  if ($extra) { $qaArgs += $extra }
  $process = Start-Process -FilePath $qa -ArgumentList $qaArgs -RedirectStandardOutput $runLog -PassThru -WindowStyle Hidden
  $deadline = (Get-Date).AddSeconds(45)
  $port = $null
  while ((Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 500
    if (Test-Path $runLog) {
      $text = Get-Content $runLog -Raw -ErrorAction SilentlyContinue
      if ($text -match '"mixed_port"\s*:\s*(\d+)') { $port = $Matches[1] }
      if ($text -match 'HOLDING') { break }
      if ($process.HasExited) { break }
    }
  }
  Tee-Log (Get-Content $runLog -Raw -ErrorAction SilentlyContinue)
  if (-not $port) {
    Tee-Log "NO_CONNECT $label"
    if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force }
    return
  }
  $proxy = "socks5h://127.0.0.1:$port"
  Speed-Table "$label (25 MB via TUN)" $proxy
  Exit-Ip "$label direct" $null
  Exit-Ip "$label proxied" $proxy
  if ($country) {
    $geo = (& curl.exe -s --max-time 20 --proxy $proxy "https://ipinfo.io/$((& curl.exe -s --max-time 20 --proxy $proxy https://api.ipify.org))/json") | Out-String
    Tee-Log ("GEO $label {0}" -f ($geo -replace "`n", ' ').Trim())
  }
  if (-not $process.HasExited) {
    Stop-Process -Id $process.Id -Force
    Start-Sleep -Seconds 4
  }
  Tee-Log "$label stopped"
}

Tee-Log "Vesper privileged proof $(Get-Date -Format o)"
Tee-Log "-----------------------------------------------"
Tee-Log '=== Platform status ==='
(& $qa platform $dataDir) 2>&1 | Tee-Object -Variable platformOut | Out-Null
Tee-Log ($platformOut -join "`n")

Tee-Log '=== Direct baseline (no VPN, no DNS shield) ==='
Speed-Table 'Direct baseline' $null
Exit-Ip 'Direct baseline' $null

Tee-Log '=== VPN: Fastest (TUN, system stack, kill switch) ==='
Run-Hold 'TUN fastest + killswitch' 'global' '' 'killswitch' $true

Tee-Log '=== VPN: Fast Shield (WARP over TUN) ==='
Run-Hold 'WARP TUN' 'warp' '' '' $true

foreach ($country in @('Germany', 'Netherlands', 'United States')) {
  Tee-Log "=== VPN: $country (TUN) ==="
  Run-Hold "TUN $country" 'global' $country '' $true
}

Tee-Log '=== Split tunneling: curl.exe excluded -> direct ISP IP ==='
Run-Hold 'TUN split tunneling' 'global' '' 'split' $false

Tee-Log '=== WLAN low-latency opcode proof (media_streaming / background_scan) ==='
$wlanLog = Join-Path $env:TEMP 'vesper-wlan-proof.log'
$wlan = Start-Process -FilePath $qa -ArgumentList @('wlan', 'hold', '30') -RedirectStandardOutput $wlanLog -PassThru -WindowStyle Hidden
Start-Sleep -Seconds 4
Tee-Log '--- 30-packet ping while opcodes are engaged ---'
$pingBlock = Measure-Command { ping.exe -n 30 1.1.1.1 | Out-Null }
Wait-Process -Id $wlan.Id -Timeout 60 -ErrorAction SilentlyContinue
Tee-Log (Get-Content $wlanLog -Raw -ErrorAction SilentlyContinue)
Tee-Log ("engaged ping block: {0} ms" -f [math]::Round($pingBlock.TotalMilliseconds))

Tee-Log '=== DNS Shield system-wide (port 53, adapter DNS + canary) ==='
(& $qa dns $dataDir 53) 2>&1 | Tee-Object -Variable dnsOut | Out-Null
Tee-Log ($dnsOut -join "`n")
Tee-Log '--- ipconfig adapter DNS ---'
(ipconfig /all) 2>&1 | Select-String -Pattern 'DNS Servers|127\.0\.0\.1|127\.0\.0\.2|::1' | ForEach-Object { Tee-Log $_.Line }

Tee-Log '--- Windows resolver canary / block / gaming proofs ---'
$canary = Measure-Command { Resolve-DnsName vesper-healthcheck.invalid -ErrorAction SilentlyContinue } | Select-Object -ExpandProperty TotalMilliseconds
Tee-Log ("Resolve-DnsName vesper-healthcheck.invalid {0} ms" -f [math]::Round($canary, 2))
$blockedMs = (Measure-Command {
  $answer = Resolve-DnsName ad.doubleclick.net -ErrorAction SilentlyContinue
}).TotalMilliseconds
Tee-Log ("Resolve-DnsName ad.doubleclick.net {0} ms -> {1}" -f [math]::Round($blockedMs, 2), (($answer | Out-String) -replace "`n", ' ').Trim())
foreach ($domain in @('store.steampowered.com', 'discord.com', 'riotgames.com', 'pubgmobile.com', 'epicgames.com')) {
  $ms = (Measure-Command { Resolve-DnsName $domain -ErrorAction SilentlyContinue | Out-Null }).TotalMilliseconds
  Tee-Log ("GAMING {0} {1} ms" -f $domain, [math]::Round($ms, 2))
}

Tee-Log '--- stopping DNS shield + restoring adapters ---'
(& $qa dns-stop) 2>&1 | Out-Null
Tee-Log '=== Cleanup complete. Adapter DNS restored from recovery.json. ==='
Tee-Log "Log written to $log"
