use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use audie_platform::PlatformError;
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};

/// How soon it notices that the person has chosen, or that nobody wants the picture any more.
const LOOK: Duration = Duration::from_millis(30);

pub(crate) fn is_allowed() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// Shows the question the first time, and puts the app in the list of the settings.
pub(crate) fn ask() {
    CGRequestScreenCaptureAccess();
}

/// The part of the screen the person drew, or the window they clicked after the space bar, as a PNG.
/// `None` when they gave up.
pub(crate) fn choose(is_cancelled: &dyn Fn() -> bool) -> Result<Option<Vec<u8>>, PlatformError> {
    let file = Passing::new();
    let mut choosing = Choosing(
        Command::new("/usr/sbin/screencapture")
            // Chosen by the person, with no sound of a camera and no shadow around a window.
            .args(["-i", "-x", "-o", "-t", "png"])
            .arg(&file.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(failed)?,
    );
    while choosing.0.try_wait().map_err(failed)?.is_none() {
        if is_cancelled() {
            return Ok(None);
        }
        thread::sleep(LOOK);
    }
    // Giving up leaves no file, and says nothing else.
    match fs::read(&file.0) {
        Ok(png) => Ok(Some(png)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let mut said = String::new();
            if let Some(mut stderr) = choosing.0.stderr.take() {
                stderr.read_to_string(&mut said).map_err(failed)?;
            }
            if said.trim().is_empty() {
                return Ok(None);
            }
            Err(failed(io::Error::other(said.trim().to_owned())))
        }
        Err(error) => Err(failed(error)),
    }
}

/// Takes the cross off the screen if it is still there.
struct Choosing(Child);

impl Drop for Choosing {
    fn drop(&mut self) {
        // It has ended by itself nearly always.
        if matches!(self.0.try_wait(), Ok(None)) {
            drop(self.0.kill());
            drop(self.0.wait());
        }
    }
}

/// The picture is on the disk only until it is read, in the folder that only this person opens.
struct Passing(PathBuf);

impl Passing {
    fn new() -> Self {
        let name = format!("audie-screen-{}.png", std::process::id());
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for Passing {
    fn drop(&mut self) {
        match fs::remove_file(&self.0) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                tracing::error!(%error, "the picture of the screen was not deleted");
            }
            _ => {}
        }
    }
}

#[allow(clippy::needless_pass_by_value, reason = "the shape `map_err` takes")]
fn failed(error: io::Error) -> PlatformError {
    PlatformError::Failed {
        detail: format!("no picture of the screen: {error}"),
    }
}
