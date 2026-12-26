use std::io::BufReader;
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use super::PhonemizerError;
use super::conversation::Conversation;

/// One running espeak-ng, which reads in one language.
pub(super) struct Process {
    child: Child,
    talk: Conversation<ChildStdin, BufReader<ChildStdout>>,
}

impl Process {
    /// Starts `program` with the voice `voice` and waits for its first answer. Both paths are
    /// absolute.
    pub(super) fn start(program: &Path, data: &Path, voice: &str) -> Result<Self, PhonemizerError> {
        let mut child = command(program, data, voice)
            .spawn()
            .map_err(|error| not_started(&error.to_string()))?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            end(&mut child);
            return Err(not_started("no pipes"));
        };
        match Conversation::open(input, BufReader::new(output)) {
            Ok(talk) => Ok(Self { child, talk }),
            Err(error) => {
                end(&mut child);
                Err(not_started(&format!("voice {voice}: {error}")))
            }
        }
    }

    pub(super) fn ask(&mut self, segment: &str) -> Result<String, PhonemizerError> {
        self.talk
            .ask(segment)
            .map_err(|error| PhonemizerError::Stopped {
                detail: error.to_string(),
            })
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        end(&mut self.child);
    }
}

fn not_started(detail: &str) -> PhonemizerError {
    PhonemizerError::NotStarted {
        detail: detail.to_owned(),
    }
}

/// Ends the program and collects it, so that no zombie is left behind.
fn end(child: &mut Child) {
    if let Err(error) = child.kill().and_then(|()| child.wait()) {
        tracing::debug!(%error, "espeak-ng could not be ended");
    }
}

fn command(program: &Path, data: &Path, voice: &str) -> Command {
    let mut command = Command::new(program);
    // With no text and no `--stdin` it reads a line at a time and answers each one at once.
    command.args(["-q", "--ipa", "--tie=^", "-v", voice, "--path"]);
    // espeak-ng keeps the path in 160 bytes and silently falls back to its own default when it is
    // longer, as under macOS App Translocation. So it runs next to the folder and gets its name.
    match (data.parent(), data.file_name()) {
        (Some(parent), Some(name)) => command.arg(name).current_dir(parent),
        _ => command.arg(data),
    };
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // Nobody reads it while the program runs, and a full pipe would block it.
        .stderr(Stdio::null());
    #[cfg(target_os = "linux")]
    if let Some(folder) = program.parent() {
        // Its shared libraries ship next to it, and the build may not say so.
        command.env("LD_LIBRARY_PATH", folder);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}
