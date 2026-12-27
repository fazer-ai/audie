//! Without the standard harness the file needs a `main` on every system, and only macOS has one to
//! run.

#[cfg(target_os = "macos")]
#[path = "real_voices/on_macos.rs"]
mod on_macos;

fn main() {
    #[cfg(target_os = "macos")]
    on_macos::main();
}
