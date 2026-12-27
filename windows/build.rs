//! Gives beside.exe its icon in File Explorer. build.ps1 says where the resource compiler is.

use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=icon.rc");
    println!("cargo:rerun-if-changed=icon.ico");
    println!("cargo:rerun-if-env-changed=BESIDE_WINDRES");
    let Ok(compiler) = std::env::var("BESIDE_WINDRES") else { return };
    let object = Path::new(&std::env::var("OUT_DIR").unwrap()).join("icon.o");
    let made = Command::new(compiler).args(["--target=pe-x86-64", "-O", "coff", "icon.rc"]).arg(&object).status();
    assert!(made.is_ok_and(|status| status.success()), "could not compile the icon");
    println!("cargo:rustc-link-arg-bins={}", object.display());
}
