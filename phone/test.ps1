# Runs the unit tests on this PC. No phone or emulator needed. Run build.ps1 first.
$out = "$PSScriptRoot\build"
$android = "$env:ANDROID_HOME\platforms\android-36\android.jar"
$java = "$env:JAVA_HOME\bin"
New-Item -ItemType Directory -Force "$out\tests" | Out-Null
& "$java\javac.exe" -encoding UTF-8 -classpath "$out\classes;$android" -d "$out\tests" "$PSScriptRoot\test\app\beside\phone\UnitTests.java"
if ($LASTEXITCODE -eq 0) { & "$java\java.exe" -cp "$out\tests;$out\classes;$android" app.beside.phone.UnitTests }
exit $LASTEXITCODE
