//! With `vulkan` the engine is a set of libraries that travel beside the app. Leaves them in the
//! folder of `AUDIE_SPEECH_LIBRARIES`, for the packages.

use std::path::Path;
use std::{env, fs, io};

/// Where the build of the engine put its libraries, and where its processors. The same folder on
/// some systems.
const FOLDERS: [&str; 2] = [
    "DEP_TRANSCRIBE_CPP_RUNTIME_DIR",
    "DEP_TRANSCRIBE_CPP_MODULE_DIR",
];

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=AUDIE_SPEECH_LIBRARIES");
    let Some(to) = env::var_os("AUDIE_SPEECH_LIBRARIES") else {
        return Ok(());
    };
    let to = Path::new(&to);
    // The folder is emptied before each package, and a folder that is gone counts as a change.
    println!("cargo:rerun-if-changed={}", to.display());
    fs::create_dir_all(to)?;
    for folder in FOLDERS.iter().filter_map(env::var_os) {
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            if let Some(name) = path.file_name()
                && is_loaded(&path)?
            {
                // Follows the links, so a library goes with the one name it is asked by.
                fs::copy(&path, to.join(name))?;
            }
        }
    }
    Ok(())
}

/// `libggml.so.1` is what the loader asks for, a link to the file, `libggml.so.1.1.0`. A second
/// link, `libggml.so`, is for whoever builds. A processor, and all on Windows, is a file alone.
fn is_loaded(path: &Path) -> io::Result<bool> {
    if path.is_symlink() {
        let file = path.with_file_name(fs::read_link(path)?);
        return Ok(file.is_file() && !file.is_symlink());
    }
    Ok(path
        .extension()
        .is_some_and(|extension| extension == "so" || extension == "dll"))
}
