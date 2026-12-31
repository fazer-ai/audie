use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use audie_contract::{Activity, AppError, AppStatus, Notice, Permissions, Trigger};
use audie_session::{Activation, Effect, Event, Session, Shortcut, Source, Status};

use crate::driver::{DictationDriver, ReadingDriver, Reporter};

/// How long a press must last to be push to talk when the key does both.
const HOLD_THRESHOLD: Duration = Duration::from_millis(350);

/// Called on the session thread after the snapshot changed. It must return at once.
pub type Observer = Box<dyn Fn(&AppStatus) + Send>;

pub(crate) enum Message {
    Event {
        event: Event,
        at: Instant,
        cause: Option<AppError>,
    },
    Permissions(Permissions),
    RefusedShortcuts(Vec<String>),
    /// Something the person should know that stopped nothing.
    Notice(Notice),
    DismissNotice,
}

/// Owns the session thread. Dropping it ends what is running and waits for the thread.
pub struct Coordinator {
    handle: CoordinatorHandle,
    thread: Option<JoinHandle<()>>,
}

/// Talks to the session from anywhere: shortcuts, tray, commands.
#[derive(Clone)]
pub struct CoordinatorHandle {
    reporter: Reporter,
    to_session: Sender<Message>,
    status: Arc<Mutex<AppStatus>>,
}

impl Coordinator {
    /// Starts with dictation off. The drivers are built with the reporter they answer through, and
    /// one that cannot start is the only way this fails.
    pub fn start<D, R>(
        observer: Observer,
        build: impl FnOnce(Reporter) -> std::io::Result<(D, R)>,
    ) -> std::io::Result<Self>
    where
        D: DictationDriver + 'static,
        R: ReadingDriver + 'static,
    {
        let (to_session, inbox) = channel();
        let reporter = Reporter::new(to_session.clone());
        let status = Arc::new(Mutex::new(AppStatus::default()));
        let (dictation, reading) = build(reporter.clone())?;
        let mut worker = Worker {
            session: Session::new(None),
            dictation,
            reading,
            published: Arc::clone(&status),
            current: AppStatus::default(),
            observer,
        };
        let thread = std::thread::Builder::new()
            .name("session".to_owned())
            .spawn(move || worker.serve(&inbox))?;
        Ok(Self {
            handle: CoordinatorHandle {
                reporter,
                to_session,
                status,
            },
            thread: Some(thread),
        })
    }

    #[must_use]
    pub fn handle(&self) -> CoordinatorHandle {
        self.handle.clone()
    }
}

impl Drop for Coordinator {
    fn drop(&mut self) {
        self.handle.reporter.report(Event::Quitting);
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("the session thread panicked");
        }
    }
}

impl CoordinatorHandle {
    /// A key of a shortcut went down or up.
    pub fn key(&self, shortcut: Shortcut, is_down: bool) {
        self.reporter.report(if is_down {
            Event::Pressed {
                shortcut,
                source: Source::Key,
            }
        } else {
            Event::Released(shortcut)
        });
    }

    /// A button, the tray or the command line.
    pub fn trigger(&self, trigger: Trigger) {
        let shortcut = match trigger {
            Trigger::Dictate => Shortcut::Dictate,
            Trigger::Read => Shortcut::Read,
            Trigger::ReadScreen => Shortcut::ReadScreen,
            Trigger::Pause => Shortcut::Pause,
            Trigger::Cancel => Shortcut::Cancel,
        };
        self.reporter.report(Event::Pressed {
            shortcut,
            source: Source::External,
        });
    }

    /// Turns dictation on with this activation, or off with none.
    pub fn set_dictation(&self, activation: Option<audie_contract::Activation>) {
        self.reporter.report(match activation {
            None => Event::DictationOff,
            Some(activation) => Event::DictationOn(match activation {
                audie_contract::Activation::PushToTalk => Activation::PushToTalk,
                audie_contract::Activation::Toggle => Activation::Toggle,
                audie_contract::Activation::HoldOrToggle => Activation::HoldOrToggle {
                    threshold: HOLD_THRESHOLD,
                },
            }),
        });
    }

    /// What the system allows now, as far as the app can tell.
    pub fn set_permissions(&self, permissions: Permissions) {
        self.send(Message::Permissions(permissions));
    }

    /// The shortcuts the system did not let the app have.
    pub fn set_refused_shortcuts(&self, shortcuts: Vec<String>) {
        self.send(Message::RefusedShortcuts(shortcuts));
    }

    pub fn dismiss_notice(&self) {
        self.send(Message::DismissNotice);
    }

    #[must_use]
    pub fn reporter(&self) -> Reporter {
        self.reporter.clone()
    }

    #[must_use]
    pub fn status(&self) -> AppStatus {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn send(&self, message: Message) {
        if self.to_session.send(message).is_err() {
            tracing::debug!("the session has ended");
        }
    }
}

struct Worker<D, R> {
    session: Session,
    dictation: D,
    reading: R,
    published: Arc<Mutex<AppStatus>>,
    current: AppStatus,
    observer: Observer,
}

impl<D: DictationDriver, R: ReadingDriver> Worker<D, R> {
    fn serve(&mut self, inbox: &Receiver<Message>) {
        while self.session.status() != Status::Closed {
            let message = match self.session.due() {
                Some(due) => {
                    match inbox.recv_timeout(due.saturating_duration_since(Instant::now())) {
                        Ok(message) => message,
                        Err(RecvTimeoutError::Timeout) => Message::Event {
                            event: Event::Tick,
                            at: Instant::now(),
                            cause: None,
                        },
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
                None => match inbox.recv() {
                    Ok(message) => message,
                    Err(_) => return,
                },
            };
            self.take(message);
            self.publish();
        }
    }

    fn take(&mut self, message: Message) {
        match message {
            Message::Permissions(permissions) => self.current.permissions = permissions,
            Message::RefusedShortcuts(shortcuts) => self.current.refused_shortcuts = shortcuts,
            Message::Notice(notice) => {
                // The same one again is news too: the person tried again.
                self.current.notice = None;
                self.publish();
                self.current.notice = Some(notice);
            }
            Message::DismissNotice => self.current.notice = None,
            Message::Event { event, at, cause } => {
                let was_idle = self.current.activity == Activity::Idle;
                let effects = self.session.handle(event, at);
                self.current.activity = activity(self.session.status());
                if was_idle && self.current.activity != Activity::Idle {
                    self.current.notice = None;
                }
                for effect in effects {
                    self.apply(effect, cause.as_ref());
                }
            }
        }
    }

    fn apply(&mut self, effect: Effect, cause: Option<&AppError>) {
        match effect {
            Effect::Dictation(effect) => self.dictation.run(effect),
            Effect::Reading(effect) => self.reading.run(effect),
            Effect::Notify(notice) => {
                self.current.notice = Some(Notice {
                    code: notice.code().to_owned(),
                    error: cause.cloned(),
                });
            }
        }
    }

    fn publish(&self) {
        {
            let mut published = self
                .published
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if *published == self.current {
                return;
            }
            published.clone_from(&self.current);
        }
        (self.observer)(&self.current);
    }
}

fn activity(status: Status) -> Activity {
    match status {
        Status::Idle | Status::Closed => Activity::Idle,
        Status::Recording { open, locked, .. } => Activity::Recording {
            ready: open,
            locked,
        },
        Status::Transcribing { .. } => Activity::Transcribing,
        Status::Inserting { .. } => Activity::Inserting,
        Status::ChoosingOnScreen(_) => Activity::Choosing,
        Status::PreparingReading(_) => Activity::Reading {
            speaking: false,
            paused: false,
        },
        Status::Reading(_) => Activity::Reading {
            speaking: true,
            paused: false,
        },
        Status::ReadingPaused(_) => Activity::Reading {
            speaking: true,
            paused: true,
        },
    }
}

#[cfg(test)]
mod tests;
