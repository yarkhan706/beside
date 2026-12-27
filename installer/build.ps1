# Builds installer\build\Beside-Setup.exe. Needs Inno Setup 6.5 or newer, and Python.
# Set INNO_SETUP to its folder if it is not in the usual place.
$ErrorActionPreference = 'Stop'
$inno = if ($env:INNO_SETUP) { $env:INNO_SETUP } else { "${env:ProgramFiles(x86)}\Inno Setup 6" }
$compiler = Join-Path $inno 'ISCC.exe'
if (-not (Test-Path $compiler)) { throw "Inno Setup is not in $inno" }
$windows = Join-Path (Split-Path $PSScriptRoot) 'windows'
$output = Join-Path $PSScriptRoot 'build'
New-Item -ItemType Directory -Force $output | Out-Null

# A folder of its own, because a running Beside locks the usual one.
& "$windows\build.ps1" build --release --offline --target-dir target/next
if ($LASTEXITCODE) { exit $LASTEXITCODE }

$metadata = Join-Path $output 'metadata.json'
$cargo = "$env:USERPROFILE\.cargo\bin\cargo.exe"
& cmd /c "`"$cargo`" metadata --offline --format-version 1 --filter-platform x86_64-pc-windows-gnu --manifest-path `"$windows\Cargo.toml`" > `"$metadata`""
if ($LASTEXITCODE) { exit $LASTEXITCODE }
& cmd /c "python `"$PSScriptRoot\third_party.py`" `"$output\third-party.txt`" < `"$metadata`""
if ($LASTEXITCODE) { exit $LASTEXITCODE }

$version = (Select-String -Path "$windows\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
& $compiler /Qp "/DVersion=$version" "$PSScriptRoot\beside.iss"
exit $LASTEXITCODE
