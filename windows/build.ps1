# Runs cargo with everything it needs, for example: .\build.ps1 build --release
# Rust's GNU toolchain has no usable dlltool, so borrow the one in the Android NDK.
# Programs using its libraries crash when linked with GNU ld, so link with Rust's own LLD.
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
$ndkTool = 'toolchains\llvm\prebuilt\windows-x86_64\bin\llvm-dlltool.exe'
$dlltool = Get-ChildItem "$env:ANDROID_HOME\ndk" -Directory -ErrorAction SilentlyContinue |
    Sort-Object { [version]$_.Name } -Descending |
    ForEach-Object { Join-Path $_.FullName $ndkTool } |
    Where-Object { Test-Path $_ } |
    Select-Object -First 1
if ($dlltool) {
    $env:BESIDE_WINDRES = Join-Path (Split-Path $dlltool) 'llvm-windres.exe'
    $flags = "-Cdlltool=$dlltool", '-Clinker=rust-lld', '-Clinker-flavor=ld.lld', '-Clink-self-contained=yes'
    # Rust writes source paths into the program. They must not give away who built it.
    $flags += "--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$(Split-Path $PSScriptRoot)=beside"
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
}
Push-Location $PSScriptRoot
try { & cargo @args } finally { Pop-Location }
exit $LASTEXITCODE
