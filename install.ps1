# Checksum-verifying Windows PowerShell installer for catchledger prebuilt release archives.
$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$Repo = "david-engelmann/catchledger"
$Bin = "catchledger"
$Exe = "catchledger.exe"
$InstallDir = if ($env:CATCHLEDGER_INSTALL_DIR) { $env:CATCHLEDGER_INSTALL_DIR } else { Join-Path $HOME ".local\bin" }
$Version = if ($env:CATCHLEDGER_VERSION) { $env:CATCHLEDGER_VERSION } else { "latest" }

$Arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
switch ($Arch) {
    "X64" { $Target = "x86_64-pc-windows-msvc" }
    default { throw "catchledger install error, unsupported Windows architecture '$Arch' (build from source with cargo install --git https://github.com/$Repo --locked)" }
}

if ($Version -eq "latest") {
    $Tag = $null
    try {
        $Req = [System.Net.HttpWebRequest]::Create("https://github.com/$Repo/releases/latest")
        $Req.AllowAutoRedirect = $true
        $Resp = $Req.GetResponse()
        $FinalUri = $Resp.ResponseUri.AbsoluteUri
        $Resp.Close()
        if ($FinalUri -match '/releases/tag/([^/?#]+)') {
            $Tag = $Matches[1]
        }
    } catch {
        $Tag = $null
    }
    if (-not $Tag) {
        $ApiResp = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest"
        $Tag = $ApiResp.tag_name
    }
    if (-not $Tag) {
        throw "catchledger install error, could not resolve latest release tag for $Repo"
    }
} else {
    $Tag = if ($Version.StartsWith("v")) { $Version } else { "v$Version" }
}

if ($Tag -notmatch '^[A-Za-z0-9._+-]+$') {
    throw "catchledger install error, invalid release tag '$Tag'"
}

$Archive = "$Bin-$Tag-$Target.zip"
$BaseUrl = if ($env:CATCHLEDGER_RELEASE_BASE_URL) { $env:CATCHLEDGER_RELEASE_BASE_URL } else { "https://github.com/$Repo/releases/download/$Tag" }

$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("catchledger-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

try {
    $ZipPath = Join-Path $TmpDir $Archive
    $ShaPath = "$ZipPath.sha256"
    try {
        Invoke-WebRequest -Uri "$BaseUrl/$Archive" -OutFile $ZipPath -UseBasicParsing
    } catch {
        throw "catchledger install error, failed to download $BaseUrl/$Archive ($($_.Exception.Message)). You can also build from source with cargo install --git https://github.com/$Repo --locked"
    }
    Invoke-WebRequest -Uri "$BaseUrl/$Archive.sha256" -OutFile $ShaPath -UseBasicParsing

    $RawSha = [string](Get-Content -LiteralPath $ShaPath -Raw)
    $Expected = ($RawSha.Trim() -split '\s+')[0].ToLowerInvariant()
    if (-not $Expected) {
        throw "catchledger install error, checksum file $Archive.sha256 is empty"
    }
    $Actual = (Get-FileHash -LiteralPath $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($Expected -ne $Actual) {
        throw "catchledger install error, SHA-256 mismatch for $Archive (expected $Expected, got $Actual)"
    }

    $ExtractDir = Join-Path $TmpDir "extracted"
    Expand-Archive -LiteralPath $ZipPath -DestinationPath $ExtractDir -Force
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    $DestExe = Join-Path $InstallDir $Exe
    if (Test-Path -LiteralPath $DestExe -PathType Container) {
        throw "catchledger install error, destination $DestExe exists and is a directory"
    }
    Copy-Item -LiteralPath (Join-Path $ExtractDir $Exe) -Destination $DestExe -Force
    Write-Output "installed $Exe ($Tag, $Target) to $DestExe"
} finally {
    Remove-Item -Recurse -Force -LiteralPath $TmpDir -ErrorAction SilentlyContinue
}
