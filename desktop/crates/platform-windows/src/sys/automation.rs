//! The thread that asks other apps through UI Automation.
//!
//! Microsoft asks for these calls to come from a thread in the multithreaded apartment that owns no
//! window. The main thread of the app is neither.

use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;
use std::time::Duration;

use super::com::Apartment;
use super::uia::Uia;

/// Each question of UI Automation has a limit of its own, and a list of them adds up.
const ANSWER_WITHIN: Duration = Duration::from_secs(1);

type Question = Box<dyn FnOnce(&Uia) + Send>;

/// Starts with the first question, and ends when this is dropped.
#[derive(Default)]
pub(super) struct Automation {
    questions: OnceLock<Option<SyncSender<Question>>>,
}

impl Automation {
    /// `None` when there was no answer in time, or when UI Automation is not there.
    pub(super) fn ask<T: Send + 'static>(
        &self,
        question: impl FnOnce(&Uia) -> T + Send + 'static,
    ) -> Option<T> {
        let (answer, answered) = sync_channel(1);
        let question = Box::new(move |uia: &Uia| {
            // Nobody waits any more when it took too long.
            drop(answer.send(question(uia)));
        });
        let questions = self.questions.get_or_init(start).as_ref()?;
        // One may be waiting for an app that hangs. More than that would only be answered late.
        questions.try_send(question).ok()?;
        answered.recv_timeout(ANSWER_WITHIN).ok()
    }
}

fn start() -> Option<SyncSender<Question>> {
    let (sender, questions) = sync_channel(1);
    thread::Builder::new()
        .name("audie-automation".to_owned())
        .spawn(move || answer(&questions))
        .map_err(|error| tracing::warn!(%error, "no thread for UI Automation"))
        .ok()?;
    Some(sender)
}

fn answer(questions: &Receiver<Question>) {
    let _apartment = Apartment::multithreaded();
    let mut uia = None;
    for question in questions {
        if uia.is_none() {
            uia = Uia::new()
                .map_err(|error| tracing::warn!(%error, "UI Automation did not start"))
                .ok();
        }
        if let Some(uia) = &uia {
            question(uia);
        }
    }
}
