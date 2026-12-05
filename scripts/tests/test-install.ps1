# Runs scripts/install.ps1 against a fake release served from 127.0.0.1.
# Needs python (for the fake release and a throwaway HTTP server).
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Install = Join-Path $Root 'scripts\install.ps1'
$Work = Join-Path $Root "target\tmp-install-ps1-$PID"
$Port = if ($env:SAYA_TEST_PORT) { $env:SAYA_TEST_PORT } else { 18734 }
$HostExe = (Get-Process -Id $PID).Path
$python = if (Get-Command python -ErrorAction SilentlyContinue) { 'python' } else { 'python3' }
$script:Passed = 0
$script:Failed = 0
New-Item -ItemType Directory -Force -Path $Work | Out-Null

function Check([string]$Name, [bool]$Condition) {
    if ($Condition) { $script:Passed++ } else { $script:Failed++; [Console]::Error.WriteLine("FAIL: $Name") }
}
function MakeRelease([string]$Name, [string[]]$Flags) {
    & $python (Join-Path $Root 'scripts\tests\install_fake_release.py') (Join-Path $Work "site\$Name") @Flags
    if ($LASTEXITCODE -ne 0) { throw "fake release $Name failed" }
}
# Run install.ps1 in a child host; returns exit code and combined output.
function RunInstall([string]$Release, [string]$Dest, [string[]]$ScriptArgs, [string]$Arch) {
    $env:SAYA_RELEASE_BASE_URL = "http://127.0.0.1:$Port/$Release"
    $env:SAYA_INSTALL_ARCH = $Arch
    $env:SAYA_INSTALL_DIR = $Dest
    $ErrorActionPreference = 'Continue'
    $out = & $HostExe -NoProfile -File $Install @ScriptArgs 2>&1 | Out-String
    $code = $LASTEXITCODE
    Remove-Item Env:SAYA_RELEASE_BASE_URL, Env:SAYA_INSTALL_ARCH, Env:SAYA_INSTALL_DIR
    [pscustomobject]@{ Code = $code; Output = $out }
}
function Untouched([string]$Dest) { -not (Test-Path -LiteralPath $Dest) }

MakeRelease 'good' @()
MakeRelease 'bad' @('--tamper')
MakeRelease 'nosums' @('--no-sums-entries')
MakeRelease 'slip' @('--traversal')
$server = Start-Process -FilePath $python -ArgumentList @('-m', 'http.server', "$Port", '--bind', '127.0.0.1', '--directory', (Join-Path $Work 'site')) -PassThru -WindowStyle Hidden
try {
    Start-Sleep -Seconds 2
    $dest = Join-Path $Work 'good-dest'
    $r = RunInstall 'good' $dest @() 'AMD64'
    Check 'good install exits 0' ($r.Code -eq 0)
    Check 'good install writes saya.exe' (Test-Path -LiteralPath (Join-Path $dest 'saya.exe'))
    Check 'good install names the path' ($r.Output -like "*$(Join-Path $dest 'saya.exe')*")
    Check 'good install prints PATH command' ($r.Output -like '*SetEnvironmentVariable*')
    Check 'good install leaves no temp file' ((Get-ChildItem -Force $dest).Count -eq 1)

    $dest = Join-Path $Work 'pinned-dest'
    $r = RunInstall 'good' $dest @('-Version', '0.9.9') 'AMD64'
    Check 'pinned version installs' ($r.Code -eq 0 -and (Test-Path -LiteralPath (Join-Path $dest 'saya.exe')))
    $r = RunInstall 'good' (Join-Path $Work 'wrongver-dest') @('-Version', '1.2.3') 'AMD64'
    Check 'unlisted version refuses' ($r.Code -ne 0)
    Check 'unlisted version writes nothing' (Untouched (Join-Path $Work 'wrongver-dest'))

    $dest = Join-Path $Work 'bad-dest'
    $r = RunInstall 'bad' $dest @() 'AMD64'
    Check 'bad checksum exits non-zero' ($r.Code -ne 0)
    Check 'bad checksum says so' ($r.Output -like '*checksum mismatch*')
    Check 'bad checksum writes nothing' (Untouched $dest)

    $dest = Join-Path $Work 'nosums-dest'
    $r = RunInstall 'nosums' $dest @() 'AMD64'
    Check 'missing manifest entry refuses' ($r.Code -ne 0 -and (Untouched $dest))

    $dest = Join-Path $Work 'slip-dest'
    $r = RunInstall 'slip' $dest @() 'AMD64'
    Check 'unsafe archive refuses' ($r.Code -ne 0 -and ($r.Output -like '*unsafe paths*'))
    Check 'unsafe archive writes nothing' (Untouched $dest)

    $dest = Join-Path $Work 'arm-dest'
    $r = RunInstall 'good' $dest @() 'ARM64'
    Check 'unsupported architecture refuses' ($r.Code -ne 0 -and ($r.Output -like '*x86_64-pc-windows-msvc*'))
    Check 'unsupported architecture writes nothing' (Untouched $dest)
} finally {
    Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
}
Write-Output "install.ps1 tests: $script:Passed passed, $script:Failed failed"
# Exit explicitly. Without it the host reports the last native command's code,
# and the final RunInstall child is the unsupported-architecture refusal, which
# exits non-zero by design.
if ($script:Failed -ne 0) { exit 1 }
exit 0
