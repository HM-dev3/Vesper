$ErrorActionPreference = "Stop"
$Root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$Tools = Join-Path $Root ".tools"
$GoVersion = "1.26.10"
$GomobileVersion = "v0.1.12"
$SingBoxTag = "v1.14.11"
$AndroidApi = "24"
$Tags = "with_gvisor,with_quic,with_wireguard,with_utls,with_clash_api,badlinkname,tfogo_checklinkname0"
$Ldflags = "-X github.com/sagernet/sing-box/constant.Version=1.14.11 -X runtime.godebugDefault=multipathtcp=0,tlssha1=1,tlsunsafeekm=1 -s -w -buildid= -checklinkname=0"
$Output = Join-Path $Root "app\android\app\libs\libbox.aar"
$Source = Join-Path $Tools "sing-box-src"
$GoRoot = Join-Path $Tools "go\go"
$GoPath = Join-Path $Tools "gopath"
$GoBin = Join-Path $GoPath "bin"

New-Item -ItemType Directory -Force -Path $GoBin, (Split-Path $Output) | Out-Null
$env:GOROOT = $GoRoot
$env:GOPATH = $GoPath
$env:GOBIN = $GoBin
$env:PATH = "$GoRoot\bin;$GoBin;$env:PATH"
$env:GOFLAGS = "-mod=mod"
$env:GOCACHE = Join-Path $Tools "gocache"
$env:GOMODCACHE = Join-Path $GoPath "pkg\mod"
$env:GOPROXY = "https://proxy.golang.org,direct"

if (-not (Test-Path (Join-Path $GoRoot "bin\go.exe"))) {
    $Archive = "go$GoVersion.windows-amd64.zip"
    $ArchivePath = Join-Path $Tools $Archive
    $GoSha256 = "7ecd2d7260e82c59bcbd7f1077a07cee2dea607295b858df67195a1e4e09629b"
    if (-not (Test-Path $ArchivePath)) {
        $Url = "https://dl.google.com/go/$Archive"
        Write-Host "Downloading portable Go $GoVersion"
        Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $ArchivePath
    } else {
        Write-Host "Reusing cached portable Go $GoVersion archive"
    }
    $Actual = (Get-FileHash $ArchivePath -Algorithm SHA256).Hash.ToLower()
    if ($GoSha256 -ne $Actual) { throw "Go archive checksum mismatch" }
    Remove-Item -Recurse -Force (Join-Path $Tools "go") -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force -Path (Join-Path $Tools "go") | Out-Null
    Expand-Archive -Path $ArchivePath -DestinationPath (Join-Path $Tools "go") -Force
}

& go version
if (-not (Test-Path (Join-Path $GoBin "gomobile.exe"))) {
    & go install "github.com/sagernet/gomobile/cmd/gomobile@$GomobileVersion"
    & go install "github.com/sagernet/gomobile/cmd/gobind@$GomobileVersion"
}
$Gomobile = Join-Path $GoBin "gomobile.exe"

$Sdk = $env:ANDROID_HOME
if (-not $Sdk) { $Sdk = $env:ANDROID_SDK_ROOT }
if (-not $Sdk) {
    $LocalProperties = Join-Path $Root "app\android\local.properties"
    if (Test-Path $LocalProperties) {
        $Line = Get-Content $LocalProperties | Where-Object { $_ -like "sdk.dir=*" } | Select-Object -First 1
        if ($Line) { $Sdk = $Line.Substring(8).Replace("\\", "\") }
    }
}
if (-not $Sdk) { throw "ANDROID_HOME/ANDROID_SDK_ROOT is required" }
$env:ANDROID_HOME = $Sdk

$Ndk = $env:ANDROID_NDK_HOME
if (-not $Ndk -or -not (Test-Path $Ndk)) {
    $Preferred = Join-Path $Sdk "ndk\27.0.12077973"
    if (Test-Path $Preferred) {
        $Ndk = $Preferred
    } else {
        $Ndk = Get-ChildItem (Join-Path $Sdk "ndk") -Directory |
            Sort-Object { [version]($_.Name -replace "^([0-9.]+).*$", '$1') } |
            Select-Object -Last 1 -ExpandProperty FullName
    }
}
if (-not $Ndk -or -not (Test-Path $Ndk)) { throw "Android NDK is required" }
$env:ANDROID_NDK_HOME = $Ndk

$GoOutput = & go version
if ($GoOutput -notmatch "go$GoVersion") { throw "portable Go $GoVersion is required" }
& $Gomobile init

if (-not (Test-Path (Join-Path $Source ".git"))) {
    & git clone --depth 1 --branch $SingBoxTag https://github.com/SagerNet/sing-box.git $Source
} else {
    & git -C $Source fetch --depth 1 origin "refs/tags/$SingBoxTag"
    & git -C $Source checkout --detach FETCH_HEAD
}
$Commit = (& git -C $Source rev-parse HEAD).Trim()
$Provenance = "$Output.sha256"

$Page16Flags = "$Ldflags -extldflags=-Wl,-z,max-page-size=16384"
$Targets = @(
    @{ Name = "arm64"; GoTarget = "android/arm64"; Abi = "arm64-v8a"; Ld = $Page16Flags },
    @{ Name = "arm"; GoTarget = "android/arm"; Abi = "armeabi-v7a"; Ld = $Ldflags },
    @{ Name = "amd64"; GoTarget = "android/amd64"; Abi = "x86_64"; Ld = $Page16Flags }
)

if ((Test-Path $Output) -and $env:FORCE_LIBBOX_BUILD -ne "1") {
    Write-Host "Reusing existing $Output (set FORCE_LIBBOX_BUILD=1 to rebuild)"
} else {
    Remove-Item -Force $Output -ErrorAction SilentlyContinue
    Push-Location $Source
    try {
        foreach ($Target in $Targets) {
            $Part = Join-Path $Tools ("libbox_{0}.aar" -f $Target.Name)
            Remove-Item -Force $Part -ErrorAction SilentlyContinue
            Write-Host ("Binding {0}" -f $Target.GoTarget)
            $BindArgs = @('bind','-v','-trimpath','-buildvcs=false','-o',$Part,'-target',$Target.GoTarget,'-androidapi',$AndroidApi,'-javapkg=io.vesper','-ldflags',$Target.Ld,'-tags',$Tags,'./experimental/libbox')
            & $Gomobile @BindArgs
            if ($LASTEXITCODE -ne 0) { throw ("gomobile bind failed for {0}" -f $Target.GoTarget) }
        }
    } finally {
        Pop-Location
    }
    $Merge = Join-Path $PSScriptRoot "merge_libbox_aar.py"
    & python $Merge $Output (Join-Path $Tools "libbox_arm64.aar") (Join-Path $Tools "libbox_arm.aar") (Join-Path $Tools "libbox_amd64.aar") $Provenance
    if ($LASTEXITCODE -ne 0) { throw "libbox AAR merge failed" }
}
$Hash = (Get-FileHash $Output -Algorithm SHA256).Hash.ToLower()
$Size = (Get-Item $Output).Length
$ProvenanceLines = @(
    "$Hash  libbox.aar",
    "size=$Size",
    "sing_box=$SingBoxTag",
    "source_commit=$Commit",
    "go=go$GoVersion",
    "gomobile=$GomobileVersion",
    "target=android/arm64,android/arm,android/amd64",
    "android_api=$AndroidApi",
    "tags=$Tags",
    "built_at=$((Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ'))"
)
[System.IO.File]::WriteAllText($Provenance, ($ProvenanceLines -join "`n") + "`n", (New-Object System.Text.UTF8Encoding($false)))
Write-Host "libbox.aar sha256=$Hash size=$Size"
Get-Content $Provenance
