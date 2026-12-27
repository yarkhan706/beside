# Builds build\beside.apk with the Android SDK and a JDK. No Gradle needed.
$root = $PSScriptRoot
$out = "$root\build"
$tools = Get-ChildItem "$env:ANDROID_HOME\build-tools" -Directory | Where-Object { $_.Name -match '^[\d.]+$' } |
    Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1 -ExpandProperty FullName
$android = "$env:ANDROID_HOME\platforms\android-36\android.jar"
$java = "$env:JAVA_HOME\bin"
# Kept outside the project: Android accepts updates only when they are signed with the same key.
$key = "$env:USERPROFILE\.beside\test-signing.keystore"

function Assert-Step($name) {
    if ($LASTEXITCODE -ne 0) { Write-Output "FAILED: $name"; exit 1 }
}

New-Item -ItemType Directory -Force "$out\classes", "$out\dex", (Split-Path $key) | Out-Null

& "$tools\aapt2.exe" compile --dir "$root\res" -o "$out\res.zip"; Assert-Step 'resources'
& "$tools\aapt2.exe" link -o "$out\base.apk" --manifest "$root\AndroidManifest.xml" -I $android --java "$out\generated" "$out\res.zip"; Assert-Step 'manifest'
$sources = (Get-ChildItem "$root\src", "$out\generated" -Recurse -Filter *.java).FullName
& "$java\javac.exe" -encoding UTF-8 -source 17 -target 17 -Xlint:-options -classpath $android -d "$out\classes" $sources; Assert-Step 'Java'
& "$java\jar.exe" cf "$out\classes.jar" -C "$out\classes" .; Assert-Step 'classes'
& "$tools\d8.bat" --release --min-api 30 --lib $android --output "$out\dex" "$out\classes.jar"; Assert-Step 'dex'
& "$java\jar.exe" uf "$out\base.apk" -C "$out\dex" classes.dex; Assert-Step 'package'
& "$tools\zipalign.exe" -f 4 "$out\base.apk" "$out\aligned.apk"; Assert-Step 'align'
if (-not (Test-Path $key)) {
    & "$java\keytool.exe" -genkeypair -keystore $key -storepass android -keypass android -alias beside -keyalg RSA -keysize 2048 -validity 10000 -dname 'CN=Beside test build' 2>$null
    Assert-Step 'signing key'
}
& "$tools\apksigner.bat" sign --ks $key --ks-pass pass:android --out "$out\beside.apk" "$out\aligned.apk"; Assert-Step 'sign'
Write-Output "Built $out\beside.apk ($([math]::Round((Get-Item "$out\beside.apk").Length / 1KB)) KB)"
