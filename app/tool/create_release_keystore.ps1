param(
    [string]$Alias = "vesper-release",
    [string]$StorePassword,
    [string]$KeyPassword
)

$ErrorActionPreference = "Stop"
$Root = (Resolve-Path (Join-Path $PSScriptRoot "..\android")).Path
$KeyStore = Join-Path $Root "vesper-release.jks"
$Properties = Join-Path $Root "key.properties"

function New-Password {
    $bytes = New-Object byte[] 32
    $rng = New-Object System.Security.Cryptography.RNGCryptoServiceProvider
    try { $rng.GetBytes($bytes) } finally { $rng.Dispose() }
    return [Convert]::ToBase64String($bytes).Replace("=", "").Substring(0, 28)
}

if (-not $StorePassword) { $StorePassword = New-Password }
$KeyPassword = $StorePassword

$JavaHome = $env:JAVA_HOME
$KeyTool = if ($JavaHome) { Join-Path $JavaHome "bin\keytool.exe" } else { "keytool.exe" }
if (-not (Test-Path $KeyTool) -and -not (Get-Command $KeyTool -ErrorAction SilentlyContinue)) {
    throw "keytool was not found. Set JAVA_HOME to a JDK 17+ installation."
}

if (Test-Path $KeyStore) {
    throw "$KeyStore already exists. Back it up before rotating the release key."
}

& $KeyTool -genkeypair `
    -keystore $KeyStore `
    -storetype PKCS12 `
    -alias $Alias `
    -keyalg RSA `
    -keysize 4096 `
    -validity 10000 `
    -storepass $StorePassword `
    -keypass $KeyPassword `
    -dname "CN=Vesper Android, OU=Vesper, O=Vesper, L=Private, ST=Private, C=US" | Out-Null

$Lines = @(
    "storeFile=vesper-release.jks",
    "storePassword=$StorePassword",
    "keyAlias=$Alias",
    "keyPassword=$KeyPassword"
)
[System.IO.File]::WriteAllText(
    $Properties,
    ($Lines -join [Environment]::NewLine) + [Environment]::NewLine,
    (New-Object System.Text.UTF8Encoding($false))
)

Write-Host "Release keystore created: $KeyStore"
Write-Host "Signing properties written: $Properties"
Write-Host "Back up both files offline. They are gitignored and are the only way to update the app."
