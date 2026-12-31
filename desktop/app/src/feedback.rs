//! What the person tells us, and what went wrong lately.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use audie_contract::{
    AppError, AppStatus, Feedback, FeedbackContext, FeedbackFailure, FeedbackKind, FeedbackOutcome,
    Notice,
};
use audie_feedback::{
    Failures, FeedbackError, Kind, Outbox, Outcome, SignUp, Submission, System, Why,
};
use tauri::{AppHandle, Manager as _};

use crate::state::AppState;

/// A build for tests can point somewhere else: only when it is built, never when it runs.
const HUB: &str = match option_env!("AUDIE_FEEDBACK_URL") {
    Some(address) => address,
    None => "https://app.fazer.ai/api/public/app-feedback",
};
const WAITLIST: &str = match option_env!("AUDIE_WAITLIST_URL") {
    Some(address) => address,
    None => "https://app.fazer.ai/api/public/waitlist",
};
const EVERY: Duration = Duration::from_secs(60 * 60);

pub(crate) struct Feedbacks {
    outbox: Outbox,
    waitlist: Outbox,
    failures: Failures,
    /// The status is published many times with the same notice.
    last_notice: Mutex<Option<Notice>>,
}

impl Feedbacks {
    pub(crate) fn new(data: &Path) -> Self {
        Self {
            outbox: Outbox::new(data.join("feedback"), HUB),
            waitlist: Outbox::new(data.join("waitlist"), WAITLIST),
            failures: Failures::default(),
            last_notice: Mutex::default(),
        }
    }

    pub(crate) fn note(&self, code: &str) {
        self.failures.note(code);
    }

    pub(crate) fn follow(&self, status: &AppStatus) {
        let mut last = self
            .last_notice
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if *last == status.notice {
            return;
        }
        last.clone_from(&status.notice);
        if let Some(Notice {
            code,
            error: Some(error),
        }) = &status.notice
        {
            self.note(&format!("{code}.{}", error.code));
        }
    }

    pub(crate) fn context(&self, version: String) -> FeedbackContext {
        let errors = self.failures.last().into_iter();
        FeedbackContext {
            version,
            system: System::current().to_string(),
            errors: errors
                .map(|failure| FeedbackFailure {
                    code: failure.code,
                    at: failure.at,
                })
                .collect(),
        }
    }

    pub(crate) fn send(
        &self,
        feedback: Feedback,
        version: String,
    ) -> Result<FeedbackOutcome, AppError> {
        let (kind, errors) = match feedback.kind {
            FeedbackKind::Problem => (Kind::Problem, self.failures.last()),
            FeedbackKind::Suggestion => (Kind::Suggestion, Vec::new()),
        };
        let sent = self.outbox.send(&Submission {
            kind,
            message: feedback.message,
            email: feedback.email,
            app_version: version,
            os: System::current(),
            locale: Some(feedback.locale),
            errors,
        });
        outcome(sent)
    }

    pub(crate) fn sign_up(
        &self,
        email: String,
        locale: String,
    ) -> Result<FeedbackOutcome, AppError> {
        let sent = self.waitlist.sign_up(&SignUp { email, locale });
        // The address is all the person wrote, so it is what the hub did not take.
        if matches!(sent, Err(FeedbackError::Refused)) {
            return Err(AppError::new("email_refused"));
        }
        outcome(sent)
    }
}

fn outcome(sent: Result<Outcome, FeedbackError>) -> Result<FeedbackOutcome, AppError> {
    match sent {
        Ok(Outcome::Sent) => Ok(FeedbackOutcome::Sent),
        Ok(Outcome::Waiting(Why::Offline)) => Ok(FeedbackOutcome::Offline),
        Ok(Outcome::Waiting(Why::TooMany)) => Ok(FeedbackOutcome::TooMany),
        Ok(Outcome::Waiting(Why::NotTaken)) => Ok(FeedbackOutcome::NotTaken),
        Err(error) => {
            tracing::error!(%error, "what the person sent was not taken");
            Err(AppError::new(error.code()))
        }
    }
}

/// Sends what is waiting, now and every hour.
pub(crate) fn start(app: &AppHandle) {
    let app = app.clone();
    let started = std::thread::Builder::new()
        .name("feedback".to_owned())
        .spawn(move || {
            loop {
                let state = app.state::<AppState>();
                state.feedbacks().outbox.send_waiting();
                state.feedbacks().waitlist.send_waiting();
                std::thread::sleep(EVERY);
            }
        });
    if let Err(error) = started {
        tracing::error!(%error, "feedback that waits is not sent");
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;

    use audie_contract::{AppError, AppStatus, Notice};

    use super::{Feedbacks, Outbox};

    #[test]
    fn an_address_the_hub_refuses_is_not_a_message_that_was_refused() {
        let folder = tempfile::tempdir().expect("a folder");
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("a port").port();
        let hub = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("a request");
            let mut request = Vec::new();
            while !request.ends_with(b"}") {
                let mut part = [0; 1024];
                let read = stream.read(&mut part).expect("the request");
                assert!(read > 0, "it was cut short");
                request.extend_from_slice(&part[..read]);
            }
            let answer = b"HTTP/1.1 422 X\r\ncontent-length: 0\r\n\r\n";
            stream.write_all(answer).expect("it is awaited");
        });
        let mut feedbacks = Feedbacks::new(folder.path());
        let address = format!("http://localhost:{port}/");
        feedbacks.waitlist = Outbox::new(folder.path().join("waitlist"), &address);
        let answer = feedbacks.sign_up("ana@example.com".to_owned(), "pt-BR".to_owned());
        assert_eq!(answer, Err(AppError::new("email_refused")));
        hub.join().expect("no panic");
    }

    #[test]
    fn a_notice_with_a_cause_is_kept_once_each_time_it_happens() {
        let folder = tempfile::tempdir().expect("a folder");
        let feedbacks = Feedbacks::new(folder.path());
        let status = |code: &str, error| AppStatus {
            notice: Some(Notice {
                code: code.to_owned(),
                error,
            }),
            ..AppStatus::default()
        };
        let failed = status("speech_failed", Some(AppError::new("engine_failed")));
        feedbacks.follow(&failed);
        feedbacks.follow(&failed);
        feedbacks.follow(&status("nothing_heard", None));
        feedbacks.follow(&AppStatus::default());
        feedbacks.follow(&failed);
        let codes: Vec<_> = feedbacks
            .failures
            .last()
            .into_iter()
            .map(|failure| failure.code)
            .collect();
        assert_eq!(codes, ["speech_failed.engine_failed"; 2]);
    }
}
