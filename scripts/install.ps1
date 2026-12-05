# Install a prebuilt Saya release for Windows (x86_64).
#
#   irm https://raw.githubusercontent.com/databook-studio/saya-cli/<tag>/scripts/install.ps1 | iex
#   .\install.ps1 [-Version X.Y.Z] [-InstallDir DIR]
#
# The archive is checked against the release's SHA256SUMS before it is
# unpacked; any mismatch stops the install with nothing written. saya.exe goes
# to $env:SAYA_INSTALL_DIR (default %LOCALAPPDATA%\Programs\saya). The script
# never elevates and never edits PATH: it prints the command to run instead.
# With `| iex` pass options through SAYA_VERSION and SAYA_INSTALL_DIR.
#
# Test seams: SAYA_RELEASE_BASE_URL (http(s) URL of the release files) and
# SAYA_INSTALL_ARCH (replaces the detected processor architecture).
param(
    [string]$Version = $env:SAYA_VERSION,
    [string]$InstallDir = $env:SAYA_INSTALL_DIR
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Repo = 'databook-studio/saya-cli'
$Triple = 'x86_64-pc-windows-msvc'

function Fail([string]$Message) { throw "install.ps1: $Message" }

$arch = if ($env:SAYA_INSTALL_ARCH) { $env:SAYA_INSTALL_ARCH } else { $env:PROCESSOR_ARCHITECTURE }
if ($arch -notin @('AMD64', 'x86_64')) {
    Fail "unsupported architecture: $arch (the only Windows target is $Triple)"
}
try { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12 } catch { }

$Version = "$Version".TrimStart('v')
if (-not $InstallDir) {
    if (-not $env:LOCALAPPDATA) { Fail 'LOCALAPPDATA is not set; pass -InstallDir or set SAYA_INSTALL_DIR' }
    $InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\saya'
}
if ($env:SAYA_RELEASE_BASE_URL) {
    $Base = $env:SAYA_RELEASE_BASE_URL.TrimEnd('/')
} elseif ($Version) {
    $Base = "https://github.com/$Repo/releases/download/v$Version"
} else {
    $Base = "https://github.com/$Repo/releases/latest/download"
}

$Tmp = Join-Path ([IO.Path]::GetTempPath()) ("saya-install-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $Tmp | Out-Null
try {
    $sums = Join-Path $Tmp 'SHA256SUMS'
    try { Invoke-WebRequest -UseBasicParsing -Uri "$Base/SHA256SUMS" -OutFile $sums } catch { Fail "could not download $Base/SHA256SUMS" }

    # Manifest lines are "<hash>  <name>"; a pinned version is matched exactly,
    # the latest release by its target triple.
    $entries = Get-Content -LiteralPath $sums | ForEach-Object {
        $parts = $_.Trim() -split '\s+', 2
        if ($parts.Count -eq 2) { [pscustomobject]@{ Hash = $parts[0].ToLowerInvariant(); Name = $parts[1].TrimStart('*') } }
    }
    $asset = if ($Version) { "saya-$Version-$Triple.zip" } else {
        ($entries | Where-Object { $_.Name -match "^saya-[0-9][^/\\]*-$([regex]::Escape($Triple))\.zip$" } | Select-Object -First 1).Name
    }
    if (-not $asset) { Fail "release has no archive for $Triple" }
    $expected = ($entries | Where-Object { $_.Name -eq $asset } | Select-Object -First 1).Hash
    if (-not $expected) { Fail "SHA256SUMS has no entry for $asset" }

    $zip = Join-Path $Tmp $asset
    try { Invoke-WebRequest -UseBasicParsing -Uri "$Base/$asset" -OutFile $zip } catch { Fail "could not download $Base/$asset" }
    $actual = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $expected) { Fail "checksum mismatch for $asset (expected $expected, got $actual); nothing was installed" }

    # Refuse archives whose entries could land outside the extraction directory.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        foreach ($entry in $archive.Entries) {
            if ($entry.FullName -match '^[/\\]|^[A-Za-z]:|(^|[/\\])\.\.([/\\]|$)') { Fail "$asset contains unsafe paths; nothing was installed" }
        }
    } finally { $archive.Dispose() }
    $unpack = Join-Path $Tmp 'unpack'
    Expand-Archive -LiteralPath $zip -DestinationPath $unpack
    $stage = [IO.Path]::GetFileNameWithoutExtension($asset)
    $exe = Join-Path (Join-Path $unpack $stage) 'saya.exe'
    if (-not (Test-Path -LiteralPath $exe)) { Fail "$asset does not contain $stage\saya.exe" }
    # A link or reparse point is not a binary this script installs.
    $item = Get-Item -LiteralPath $exe -Force
    if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { Fail "$stage\saya.exe in $asset is not a regular file; nothing was installed" }

    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    $staged = Join-Path $InstallDir ".saya.new.exe"
    Copy-Item -LiteralPath $exe -Destination $staged -Force
    Move-Item -LiteralPath $staged -Destination (Join-Path $InstallDir 'saya.exe') -Force

    Write-Output "Installed $($stage.Substring(0, $stage.Length - $Triple.Length - 1)) ($Triple), checksum verified."
    Write-Output "  wrote: $(Join-Path $InstallDir 'saya.exe')"
    $onPath = @($env:Path -split ';') | Where-Object { $_.TrimEnd('\') -eq $InstallDir.TrimEnd('\') }
    if (-not $onPath) {
        Write-Output "$InstallDir is not on your PATH. To add it for your user, run:"
        Write-Output "  [Environment]::SetEnvironmentVariable('Path', ""$InstallDir;"" + [Environment]::GetEnvironmentVariable('Path', 'User'), 'User')"
    }
} finally {
    Remove-Item -LiteralPath $Tmp -Recurse -Force -ErrorAction SilentlyContinue
}
