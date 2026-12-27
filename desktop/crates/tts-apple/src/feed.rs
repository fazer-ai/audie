//! The way from the callbacks of the system, on the main thread, to the read that waits for them.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, PoisonError};

/// What the system hands over during a read.
#[derive(Debug, PartialEq)]
pub(crate) enum Piece {
    Sound { pcm: Vec<f32>, rate: u32 },
    Words(Vec<Marker>),
    UnknownFormat,
    Done,
}

/// A word marker, as the system gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Marker {
    /// Start and length in the text, in UTF-16 units.
    pub start: usize,
    pub len: usize,
    /// Bytes since the start of the sound.
    pub byte_offset: u64,
}

/// Takes what comes until the first end. The system says the end in more than one way (see
/// [`Feed::sound`]), and what comes after the first is dropped.
///
/// The channel has no limit on purpose: a full one would block the main thread, and the app with it.
/// One read is one piece of text, which is what keeps it small.
pub(crate) struct Feed(Mutex<Option<Sender<Piece>>>);

impl Feed {
    pub(crate) fn new() -> (Self, Receiver<Piece>) {
        let (tx, rx) = mpsc::channel();
        (Self(Mutex::new(Some(tx))), rx)
    }

    /// An empty buffer is the end of the read on macOS before 27. macOS 27.3 sends none, and only
    /// the delegate says it, through [`Feed::end`].
    pub(crate) fn sound(&self, pcm: Vec<f32>, rate: u32) {
        if pcm.is_empty() {
            self.end();
        } else {
            self.send(Piece::Sound { pcm, rate });
        }
    }

    pub(crate) fn words(&self, markers: Vec<Marker>) {
        if !markers.is_empty() {
            self.send(Piece::Words(markers));
        }
    }

    pub(crate) fn unknown_format(&self) {
        self.send(Piece::UnknownFormat);
    }

    pub(crate) fn end(&self) {
        self.send(Piece::Done);
    }

    fn send(&self, piece: Piece) {
        let mut open = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let last = piece == Piece::Done;
        let Some(tx) = open.as_ref() else { return };
        // The read is over once nobody receives: a stopped one, whose synthesizer is still winding
        // down.
        if tx.send(piece).is_err() || last {
            *open = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORD: Marker = Marker {
        start: 0,
        len: 2,
        byte_offset: 0,
    };

    fn sound() -> Piece {
        Piece::Sound {
            pcm: vec![0.5, -0.5],
            rate: 22_050,
        }
    }

    #[test]
    fn the_first_end_closes_the_read_and_the_rest_is_dropped() {
        let (feed, rx) = Feed::new();
        feed.words(vec![WORD]);
        feed.words(Vec::new());
        feed.sound(vec![0.5, -0.5], 22_050);
        feed.end();
        feed.end();
        feed.sound(vec![0.1], 22_050);
        feed.words(vec![WORD]);
        assert!(feed.0.lock().unwrap().is_none());
        assert_eq!(
            rx.try_iter().collect::<Vec<_>>(),
            [Piece::Words(vec![WORD]), sound(), Piece::Done]
        );
    }

    #[test]
    fn an_empty_buffer_is_the_end_too() {
        let (feed, rx) = Feed::new();
        feed.sound(vec![0.5, -0.5], 22_050);
        feed.sound(Vec::new(), 22_050);
        feed.end();
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [sound(), Piece::Done]);
    }

    #[test]
    fn a_read_nobody_waits_for_lets_go_of_the_channel() {
        let (feed, rx) = Feed::new();
        drop(rx);
        feed.sound(vec![0.5], 22_050);
        assert!(feed.0.lock().unwrap().is_none());
    }
}
