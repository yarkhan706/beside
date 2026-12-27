# Builds build\beside-release.apk, signed with your own key from make-key.ps1. Asks for the key's password.
param([string]$Key = "$env:USERPROFILE\beside-signing\beside-release.p12")

if (-not (Test-Path $Key)) { Write-Output "There is no key at $Key. Run make-key.ps1 first."; exit 1 }
$out = "$PSScriptRoot\build"
$apk = "$out\beside-release.apk"
$tools = Get-ChildItem "$env:ANDROID_HOME\build-tools" -Directory | Where-Object { $_.Name -match '^[\d.]+$' } |
    Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1 -ExpandProperty FullName

& "$PSScriptRoot\build.ps1"
if ($LASTEXITCODE -ne 0) { exit 1 }
& "$tools\apksigner.bat" sign --ks $Key --ks-key-alias beside --out $apk "$out\aligned.apk"
if ($LASTEXITCODE -ne 0) { Write-Output 'Not signed. Was the password right?'; exit 1 }
$certificate = & "$tools\apksigner.bat" verify --print-certs $apk
if ($LASTEXITCODE -ne 0) { Write-Output 'The signature is not valid.'; exit 1 }
$certificate | Select-String 'certificate DN|certificate SHA-256' | ForEach-Object { $_.Line }
Write-Output "Ready to publish: $apk"
