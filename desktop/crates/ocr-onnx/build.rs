//! Links clang's runtime on macOS, for this crate and for every program that uses it.

use std::io::{Error, Result};
use std::process::Command;

fn main() -> Result<()> {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return Ok(());
    }
    // ONNX Runtime asks for the macOS version with `__isPlatformVersionAtLeast`. The copy in std is
    // gone after LTO (rust-lang/rust#164915, pykeio/ort#681), so a release build would not link.
    let clang = Command::new("clang").arg("--print-runtime-dir").output()?;
    let folder = String::from_utf8(clang.stdout).map_err(Error::other)?;
    println!("cargo::rustc-link-search=native={}", folder.trim());
    println!("cargo::rustc-link-lib=clang_rt.osx");
    Ok(())
}
