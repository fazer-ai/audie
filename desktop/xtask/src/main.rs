//! `cargo xtask bindings` writes the TypeScript bindings. With `--check` it only compares, and fails
//! when the file is not what the Rust side generates now.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["bindings"] => bindings(false),
        ["bindings", "--check"] => bindings(true),
        _ => Err("usage: cargo xtask bindings [--check]".to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            // Nowhere left to say that stderr is closed.
            let _ignored = writeln!(std::io::stderr(), "{message}");
            ExitCode::FAILURE
        }
    }
}

fn bindings(check: bool) -> Result<(), String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui/bindings.gen.ts");
    let fresh = tempfile::Builder::new()
        .suffix(".ts")
        .tempfile()
        .map_err(|error| error.to_string())?;
    audie_app::bindings::write(fresh.path())?;
    let generated = read(fresh.path())?;
    commands_are_declared(&generated)?;
    commands_are_allowed()?;
    if !check {
        return std::fs::write(&path, generated).map_err(|error| error.to_string());
    }
    if read(&path)? == generated {
        Ok(())
    } else {
        Err("desktop/ui/bindings.gen.ts is stale: run `cargo xtask bindings`".to_owned())
    }
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// A declared command that no window is allowed to call fails only when a person asks for it.
fn commands_are_allowed() -> Result<(), String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../app/capabilities/settings.json");
    let capability = read(&path)?;
    let missing: Vec<String> = audie_app::COMMANDS
        .iter()
        .map(|command| format!("allow-{}", command.replace('_', "-")))
        .filter(|permission| !capability.contains(&format!("\"{permission}\"")))
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!("{} has no {missing:?}", path.display()))
    }
}

/// A command missing from the list build.rs declares would be callable from any window.
fn commands_are_declared(generated: &str) -> Result<(), String> {
    let mut called: Vec<&str> = generated
        .lines()
        .filter_map(|line| line.split_once("=> __TAURI_INVOKE<"))
        .filter_map(|(_, call)| call.split_once(">(\""))
        .filter_map(|(_, rest)| rest.split('"').next())
        .collect();
    called.sort_unstable();
    called.dedup();
    let mut declared = audie_app::COMMANDS.to_vec();
    declared.sort_unstable();
    if called == declared {
        Ok(())
    } else {
        Err(format!(
            "app/src/command_names.rs and the bindings differ.\ndeclared: {declared:?}\ncalled:   {called:?}"
        ))
    }
}
