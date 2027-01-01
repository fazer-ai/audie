//! The handle of the bar, and its thread.

use std::io;
use std::ops::Range;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crate::show::{Message, Show};
use crate::view::{Action, Look, Names, Notice, View};
use crate::window::{BarWindow, PointerEvent};

enum Mail {
    Message(Message),
    /// The window may keep a sender for as long as it lives, so the end has to be said.
    Close,
}

/// Where the window sends what the pointer does. From any thread, and never waits.
#[derive(Debug, Clone)]
pub struct PointerSender(Sender<Mail>);

impl PointerSender {
    pub fn send(&self, event: PointerEvent) {
        send(&self.0, Mail::Message(Message::Pointer(event)));
    }
}

/// The other end, for [`Bar::start`].
#[derive(Debug)]
pub struct PointerEvents {
    sender: Sender<Mail>,
    receiver: Receiver<Mail>,
}

/// The way of the pointer to the bar. It comes before both, since the window has to be opened with
/// one end and the bar started with the window.
#[must_use]
pub fn pointer() -> (PointerSender, PointerEvents) {
    let (sender, receiver) = mpsc::channel();
    (
        PointerSender(sender.clone()),
        PointerEvents { sender, receiver },
    )
}

/// The bar, hidden until it has something to show. Dropping it takes it off the screen, and the
/// window is dropped on the thread of the bar a moment later.
///
/// No call here waits. The bar draws on its own thread, at most 30 times a second and only what
/// changed. With nothing moving, the thread sleeps.
#[derive(Debug)]
pub struct Bar {
    mail: Sender<Mail>,
}

impl Bar {
    /// `actions` is called on the thread of the bar, which draws nothing until it returns.
    pub fn start(
        window: Box<dyn BarWindow>,
        pointer: PointerEvents,
        look: Look,
        actions: impl FnMut(Action) + Send + 'static,
    ) -> io::Result<Self> {
        let PointerEvents { sender, receiver } = pointer;
        let show = Show::new(window, look, Box::new(actions), Instant::now());
        thread::Builder::new()
            .name("audie-bar".to_owned())
            .spawn(move || run(show, &receiver))?;
        Ok(Self { mail: sender })
    }

    /// Puts a view on, in place of the one before. A notice that is up stays if the view is of the
    /// same kind as the one under it, and goes away if it is not.
    pub fn show(&self, view: View) {
        self.message(Message::Show(view));
    }

    /// Nothing more to show, once the notice that may be up has had its time.
    pub fn hide(&self) {
        self.message(Message::Hide);
    }

    /// Shows a sentence for a moment, and then goes back to the view, or away.
    pub fn notice(&self, notice: Notice, time: Duration) {
        self.message(Message::Notice(notice, time));
    }

    /// The word being spoken, in bytes of the passage on. Does nothing without one.
    pub fn word(&self, word: Option<Range<usize>>) {
        self.message(Message::Word(word));
    }

    /// How loud the voice is, from 0 to 1, as a meter shows it. Does nothing while not listening.
    pub fn level(&self, level: f32) {
        self.message(Message::Level(level));
    }

    pub fn look(&self, look: Look) {
        self.message(Message::Look(look));
    }

    /// What a screen reader calls the buttons, in the language of the app.
    pub fn names(&self, names: Names) {
        self.message(Message::Names(names));
    }

    fn message(&self, message: Message) {
        send(&self.mail, Mail::Message(message));
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        send(&self.mail, Mail::Close);
    }
}

fn send(to: &Sender<Mail>, mail: Mail) {
    if to.send(mail).is_err() {
        tracing::debug!("the bar has ended");
    }
}

fn run(mut show: Show, mail: &Receiver<Mail>) {
    let mut wake: Option<Instant> = None;
    'open: loop {
        let mut next = match wake {
            Some(at) => mail.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => mail.recv().map_err(RecvTimeoutError::from),
        };
        // All that has already arrived goes into one picture.
        loop {
            match next {
                Ok(Mail::Message(message)) => show.receive(message, Instant::now()),
                Err(RecvTimeoutError::Timeout) => break,
                Ok(Mail::Close) | Err(RecvTimeoutError::Disconnected) => break 'open,
            }
            next = mail.recv_timeout(Duration::ZERO);
        }
        wake = show.turn(Instant::now());
    }
    show.close();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::{Control, Picture, Spot};

    /// Long enough for a machine that is busy.
    const PATIENCE: Duration = Duration::from_secs(30);

    #[derive(Debug, PartialEq)]
    enum Seen {
        Shown,
        Hidden,
        Closed,
    }

    struct Watched {
        seen: Sender<Seen>,
        /// As a window that keeps the sender it was opened with.
        _pointer: PointerSender,
    }

    impl BarWindow for Watched {
        fn scale(&self) -> f64 {
            1.0
        }

        fn show(&mut self, _picture: Picture, _controls: Vec<Control>, _spot: Spot) {
            self.seen.send(Seen::Shown).unwrap();
        }

        fn hide(&mut self) {
            self.seen.send(Seen::Hidden).unwrap();
        }
    }

    impl Drop for Watched {
        fn drop(&mut self) {
            self.seen.send(Seen::Closed).unwrap();
        }
    }

    #[test]
    fn dropping_the_bar_takes_it_down_and_closes_the_window() {
        let (seen, watch) = mpsc::channel();
        let (pointer, events) = pointer();
        let window = Watched {
            seen,
            _pointer: pointer,
        };
        let bar = Bar::start(Box::new(window), events, Look::default(), |_| {}).unwrap();
        bar.show(View::Listening {
            hands_free: true,
            hint: None,
        });
        assert_eq!(watch.recv_timeout(PATIENCE), Ok(Seen::Shown));
        drop(bar);
        let last: Vec<Seen> = std::iter::from_fn(|| watch.recv_timeout(PATIENCE).ok())
            .skip_while(|seen| *seen == Seen::Shown)
            .collect();
        assert_eq!(last, [Seen::Hidden, Seen::Closed]);
    }
}
