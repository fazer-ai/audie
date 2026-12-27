use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::{env, io};

use super::child::ChildLink;
use super::{Launcher, Link, WorkerError};

/// What to start as a worker.
#[derive(Debug, Clone)]
pub struct Program {
    pub path: PathBuf,
    pub args: Vec<OsString>,
    /// The build of the app. [`serve`](super::serve) gets the same value in the child, and a worker
    /// that says another one is refused.
    pub build: String,
}

impl Program {
    /// The app's own executable, with the argument that turns it into a worker.
    pub fn this_app(argument: impl Into<OsString>, build: impl Into<String>) -> io::Result<Self> {
        // An update replaces the file while the app runs. On Linux this name still leads to the
        // running one. Elsewhere the build is what tells.
        let path = if cfg!(target_os = "linux") {
            PathBuf::from("/proc/self/exe")
        } else {
            env::current_exe()?
        };
        Ok(Self {
            path,
            args: vec![argument.into()],
            build: build.into(),
        })
    }

    fn spawn(&self) -> io::Result<Child> {
        let mut command = Command::new(&self.path);
        command
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        command.spawn()
    }
}

impl Launcher for Program {
    fn launch(&mut self) -> Result<Box<dyn Link>, WorkerError> {
        let link = self.spawn().and_then(ChildLink::new);
        match link {
            Ok(link) => Ok(Box::new(link)),
            Err(error) => Err(WorkerError::NotStarted {
                detail: error.to_string(),
            }),
        }
    }

    fn build(&self) -> &str {
        &self.build
    }
}
