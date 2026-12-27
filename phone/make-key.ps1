# Makes the key that signs the phone app for other people. Asks for a new password; nothing stores or shows it.
# Whoever has both the key and its password can publish updates in your name, and without them you cannot publish any.
param([string]$Key = "$env:USERPROFILE\beside-signing\beside-release.p12")

if (Test-Path $Key) { Write-Output "There is already a key, and it was left as it is: $Key"; exit 1 }
New-Item -ItemType Directory -Force (Split-Path $Key) | Out-Null
Write-Output 'Choose a new password of at least 12 characters. You will not see it while you type.'
& "$env:JAVA_HOME\bin\keytool.exe" -genkeypair -storetype PKCS12 -keystore $Key -alias beside -keyalg RSA -keysize 4096 -validity 10950 -dname 'CN=Beside, O=yarkhan706'
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $Key)) { Write-Output 'No key was made. Run this again.'; exit 1 }
Write-Output ''
Write-Output "Your key is ready: $Key"
Write-Output 'Now copy that file to a USB drive or another safe place, and save the password in a password manager.'
