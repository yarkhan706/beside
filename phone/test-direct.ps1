# Sends a file from the phone's real sending code to the PC's real receiving code, all on this PC.
param([int]$Megabytes = 300)
$root = $PSScriptRoot
$out = "$root\build\test"
$java = "$env:JAVA_HOME\bin"
New-Item -ItemType Directory -Force $out | Out-Null
$env:BESIDE_FILE = "$out\sent.bin"
$env:BESIDE_SECRETS = "$out\secrets.bin"
Remove-Item $env:BESIDE_SECRETS -ErrorAction SilentlyContinue

$bytes = New-Object byte[] ($Megabytes * 1MB + 12345)
(New-Object Random 1).NextBytes($bytes)
[IO.File]::WriteAllBytes($env:BESIDE_FILE, $bytes)

& "$java\javac.exe" -encoding UTF-8 -d $out "$root\src\app\beside\phone\DirectSender.java" "$root\test\app\beside\phone\SendOneFile.java"
if ($LASTEXITCODE -ne 0) { exit 1 }
# Compile first, because the sender waits only a few seconds.
& "$root\..\windows\build.ps1" test --release --offline --no-run
$sender = Start-Process "$java\java.exe" -ArgumentList '-cp', "`"$out`"", 'app.beside.phone.SendOneFile', "`"$env:BESIDE_FILE`"", "`"$env:BESIDE_SECRETS`"" -PassThru -NoNewWindow
for ($i = 0; $i -lt 100 -and -not (Test-Path $env:BESIDE_SECRETS); $i++) { Start-Sleep -Milliseconds 50 }
& "$root\..\windows\build.ps1" test --release --offline receives_from_the_phone_code '--' --ignored --nocapture
if (-not $sender.WaitForExit(10000)) { $sender.Kill() }
Remove-Item $env:BESIDE_FILE, $env:BESIDE_SECRETS -ErrorAction SilentlyContinue
