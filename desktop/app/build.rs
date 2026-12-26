use std::env;

include!("src/command_names.rs");

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Declaring the commands is what makes Tauri ask for a permission to call them. Without it every
    // window can call all of them (https://v2.tauri.app/security/capabilities/).
    let attributes = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));
    tauri_build::try_build(attributes)?;

    // Where the packages put the libraries of the engine, seen from /usr/bin. Windows looks beside
    // the program.
    if env::var_os("CARGO_FEATURE_VULKAN").is_some() && env::var("CARGO_CFG_TARGET_OS")? == "linux"
    {
        println!("cargo:rustc-link-arg-bins=-Wl,-rpath,$ORIGIN/../lib/fazer.ai audie/speech");
    }
    Ok(())
}
