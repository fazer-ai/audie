use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use ureq::Agent;
use ureq::http::StatusCode;
use ureq::tls::{RootCerts, TlsConfig};
use uuid::Uuid;

use crate::{SignUp, Submission};

const WAIT: Duration = Duration::from_secs(20);
/// What could not be sent for this long is given up.
const KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Sent,
    /// It is on this computer, and goes later.
    Waiting(Why),
}

/// Why the hub does not have it yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// This computer has no way to the hub.
    Offline,
    /// Too many came from here.
    TooMany,
    /// The hub is down, or is not taking any now.
    NotTaken,
}

#[derive(Debug, thiserror::Error)]
pub enum FeedbackError {
    #[error("the feedback could not be written: {0}")]
    Disk(#[from] io::Error),
    #[error("the hub does not take this feedback")]
    Refused,
}

impl FeedbackError {
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Disk(_) => "disk_failed",
            Self::Refused => "feedback_refused",
        }
    }
}

/// What the hub made of a submission.
enum Answer {
    Taken,
    /// Sending it again would not help.
    Refused,
    NotNow(Why),
}

/// A folder with one file for each submission the hub does not have yet.
pub struct Outbox {
    folder: PathBuf,
    address: String,
    agent: Agent,
    /// One sends at a time.
    sending: Mutex<()>,
}

impl Outbox {
    #[must_use]
    pub fn new(folder: PathBuf, address: &str) -> Self {
        let tls = TlsConfig::builder()
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let agent = Agent::config_builder()
            .http_status_as_error(false)
            // What the person wrote goes to the hub, and nowhere else.
            .max_redirects(0)
            .max_redirects_will_error(false)
            .https_only(!address.starts_with("http://localhost:"))
            .user_agent("audie")
            .tls_config(tls)
            .timeout_global(Some(WAIT))
            .build()
            .into();
        Self {
            folder,
            address: address.to_owned(),
            agent,
            sending: Mutex::new(()),
        }
    }

    pub fn send(&self, submission: &Submission) -> Result<Outcome, FeedbackError> {
        // The hub stores an id once, so sending again what it already has does no harm.
        let id = Uuid::new_v4().to_string();
        let mut body = serde_json::to_value(submission).map_err(io::Error::from)?;
        body["id"] = json!(id);
        body["app"] = json!("audie");
        self.post(&id, &body)
    }

    /// The hub keeps an address once, so this one needs no id.
    pub fn sign_up(&self, sign_up: &SignUp) -> Result<Outcome, FeedbackError> {
        let mut body = serde_json::to_value(sign_up).map_err(io::Error::from)?;
        body["product"] = json!("audie");
        self.post(&Uuid::new_v4().to_string(), &body)
    }

    fn post(&self, id: &str, body: &Value) -> Result<Outcome, FeedbackError> {
        let _sending = self.sending.lock().unwrap_or_else(PoisonError::into_inner);
        let file = self.folder.join(format!("{id}.json"));
        write(&file, body)?;
        match self.deliver(&file, &body.to_string()) {
            Answer::Taken => Ok(Outcome::Sent),
            Answer::Refused => Err(FeedbackError::Refused),
            Answer::NotNow(why) => Ok(Outcome::Waiting(why)),
        }
    }

    /// Sends what is waiting, the oldest first, until the hub does not take one.
    pub fn send_waiting(&self) {
        let _sending = self.sending.lock().unwrap_or_else(PoisonError::into_inner);
        for (written, file) in self.waiting() {
            if written.elapsed().is_ok_and(|age| age > KEPT) {
                remove(&file);
                continue;
            }
            let body = match fs::read_to_string(&file) {
                Ok(body) => body,
                Err(error) => {
                    tracing::warn!(%error, "a feedback that was waiting could not be read");
                    continue;
                }
            };
            if matches!(self.deliver(&file, &body), Answer::NotNow(_)) {
                return;
            }
        }
    }

    fn waiting(&self) -> Vec<(SystemTime, PathBuf)> {
        let Ok(files) = fs::read_dir(&self.folder) else {
            return Vec::new();
        };
        let mut waiting: Vec<_> = files
            .filter_map(|file| {
                let path = file.ok()?.path();
                let written = path.metadata().ok()?.modified().ok()?;
                (path.extension()? == "json").then_some((written, path))
            })
            .collect();
        waiting.sort();
        waiting
    }

    /// The file goes away unless it is worth trying again.
    fn deliver(&self, file: &Path, body: &str) -> Answer {
        let sent = self
            .agent
            .post(&self.address)
            .content_type("application/json")
            .send(body);
        let answer = match sent.map(|response| response.status()) {
            Ok(status) if status.is_success() => Answer::Taken,
            Ok(StatusCode::PAYLOAD_TOO_LARGE | StatusCode::UNPROCESSABLE_ENTITY) => {
                tracing::error!("the hub refused a feedback");
                Answer::Refused
            }
            Ok(status) => {
                tracing::warn!(
                    status = status.as_u16(),
                    "the hub did not take a feedback now"
                );
                Answer::NotNow(if status == StatusCode::TOO_MANY_REQUESTS {
                    Why::TooMany
                } else {
                    Why::NotTaken
                })
            }
            Err(error) => {
                tracing::warn!(%error, "the hub was not reached");
                Answer::NotNow(if is_offline(&error) {
                    Why::Offline
                } else {
                    Why::NotTaken
                })
            }
        };
        if !matches!(answer, Answer::NotNow(_)) {
            remove(file);
        }
        answer
    }
}

/// Whether there was no way out of this computer. What goes wrong after someone answered, or while
/// they are slow to, says nothing about the connection. A name that is not found has no kind of its
/// own in the errors of Rust, so the others are the ones listed.
fn is_offline(error: &ureq::Error) -> bool {
    match error {
        ureq::Error::HostNotFound => true,
        ureq::Error::Io(error) => !matches!(
            error.kind(),
            io::ErrorKind::BrokenPipe
                | io::ErrorKind::ConnectionAborted
                | io::ErrorKind::ConnectionRefused
                | io::ErrorKind::ConnectionReset
                | io::ErrorKind::InvalidData
                | io::ErrorKind::PermissionDenied
                | io::ErrorKind::TimedOut
                | io::ErrorKind::UnexpectedEof
        ),
        _ => false,
    }
}

/// Whole or not at all: one cut short would be sent like that.
fn write(file: &Path, body: &Value) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let part = file.with_extension("part");
    fs::write(&part, body.to_string())?;
    fs::rename(&part, file)
}

fn remove(file: &Path) {
    if let Err(error) = fs::remove_file(file) {
        tracing::warn!(%error, "a feedback stayed on the disk");
    }
}
