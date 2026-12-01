# The check of the extension host against a host that is real: Node.
#
# The editor's own checks run against the fake host, which is a program of the
# repository written by the same hand as the client: it can only ever agree
# with it. This check is against the real Node host of the runtime, with a
# real extension in it.
#
# The check cannot run inside the workspace: the workspace carries a low
# integrity label, and a low integrity process cannot start the Node of the
# machine, which runs at the ordinary level. The copy of the test binary
# outside the workspace runs at the ordinary level, so the real host really
# runs.
#
# The script does not touch the desktop: it opens no window, takes no
# keyboard and moves no pointer.
#
# The script is written without a byte order mark on purpose: it has no
# Chinese in it, and a script with Chinese in it has to have one, or Windows
# PowerShell reads it as something else.

param(
    [string]$Node = 'node'
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$repo = Split-Path -Parent $root
$manifest = Join-Path $root 'Cargo.toml'
$deps = Join-Path $root 'target\debug\deps'
$run = Join-Path $env:LOCALAPPDATA 'CodeWeaver\check'
$logs = Join-Path $root '.dev-logs'
$lab = Join-Path $repo 'codeweaver-hermes-lab'
$script = Join-Path $lab 'dist\extension-host\extension-host.js'

if (-not (Get-Command $Node -ErrorAction SilentlyContinue)) {
    throw "there is no node at $Node; name one with -Node"
}

# The host of the runtime is TypeScript: it has to be built before it can be
# started.
Write-Host 'building the runtime'
Push-Location $lab
& npm run build
if ($LASTEXITCODE -ne 0) { Pop-Location; throw 'the runtime did not build' }
Pop-Location
if (-not (Test-Path $script)) { throw "there is no host at $script" }
Write-Host "the host is $script"

# The check is built, but not run: cargo runs the checks where they are
# built, and that is the place where the Node of the machine cannot be
# started.
cargo test --no-run --manifest-path $manifest -p codeweaver-platform --test real_extension_host
if ($LASTEXITCODE -ne 0) { throw 'the check did not build' }

$binary = Get-ChildItem -Path $deps -Filter 'real_extension_host-*.exe' -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $binary) { throw 'the binary of the check is not there' }
Write-Host "the check is in $($binary.FullName)"

# The copy runs outside the workspace, and therefore at the ordinary level.
New-Item -ItemType Directory -Force -Path $run | Out-Null
$copy = Join-Path $run 'real-extension-host-check.exe'
Copy-Item $binary.FullName $copy -Force
Write-Host "the check runs from $copy"

New-Item -ItemType Directory -Force -Path $logs | Out-Null
$log = Join-Path $logs 'extension-host-check.log'
$outFile = Join-Path $logs 'extension-host-check.out.txt'
$errFile = Join-Path $logs 'extension-host-check.err.txt'

$env:CODEWEAVER_EXTENSION_HOST_PROGRAM = $Node
$env:CODEWEAVER_EXTENSION_HOST_SCRIPT = $script
& $copy '--nocapture' '--test-threads' '1' 1>$outFile 2>$errFile
$code = $LASTEXITCODE
$output = @(Get-Content $outFile -ErrorAction SilentlyContinue) +
    @(Get-Content $errFile -ErrorAction SilentlyContinue)
$output | ForEach-Object { Write-Host $_ }
[System.IO.File]::WriteAllText($log, ($output | Out-String), (New-Object System.Text.UTF8Encoding($false)))
Write-Host "saved $log"

$blocked = @($output | Where-Object { $_ -match 'BLOCKED' })

$report = @{
    exitCode = $code
    node = $Node
    host = $script
    blocked = $blocked.Count
    binary = $binary.FullName
    copy = $copy
    log = $log
}
$reportFile = Join-Path $logs 'extension-host-check.json'
[System.IO.File]::WriteAllText($reportFile, ($report | ConvertTo-Json -Depth 4), (New-Object System.Text.UTF8Encoding($false)))
Write-Host "saved $reportFile"

if ($blocked.Count -gt 0) {
    Write-Host "the check was not run at all: $($blocked[0])"
    exit 1
}
if ($code -ne 0) {
    Write-Host 'the check of the real extension host did not pass'
    exit 1
}
Write-Host 'the check of the real extension host passed'
