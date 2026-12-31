//! One dictation, from the open microphone to the text in place.

use std::time::{Duration, Instant};

use crate::{
    Activation, Device, DictationEffect, Effect, Event, Notice, Permission, RunId, Shortcut,
    Source, Status,
};

/// What the press behind a recording means for its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hold {
    /// The key is down as far as we know, and its release decides.
    Held { pressed_at: Instant },
    /// The recording outlives the key, and the next press ends it.
    Locked,
}

impl Hold {
    pub(crate) fn new(activation: Activation, source: Source, pressed_at: Instant) -> Self {
        match (source, activation) {
            (Source::External, _) | (Source::Key, Activation::Toggle) => Self::Locked,
            (Source::Key, Activation::PushToTalk | Activation::HoldOrToggle { .. }) => {
                Self::Held { pressed_at }
            }
        }
    }
}

#[derive(Debug)]
enum Phase {
    Recording {
        /// The microphone confirmed that it is capturing.
        open: bool,
        hold: Hold,
    },
    /// `queued` is a press waiting for this take to end.
    Transcribing {
        queued: Option<Hold>,
    },
    Inserting {
        queued: Option<Hold>,
    },
}

/// Whether a take goes on after an event.
#[derive(Debug)]
#[must_use]
pub(crate) enum Flow {
    Continue,
    /// The take is over. `next` starts another one right away.
    Over {
        next: Option<Hold>,
    },
}

impl Flow {
    const IDLE: Self = Self::Over { next: None };
}

#[derive(Debug)]
pub(crate) struct Take {
    run: RunId,
    phase: Phase,
}

impl Take {
    pub(crate) fn start(run: RunId, hold: Hold, out: &mut Vec<Effect>) -> Self {
        out.push(DictationEffect::StartRecording(run).into());
        Self {
            run,
            phase: Phase::Recording { open: false, hold },
        }
    }

    pub(crate) fn handle(
        &mut self,
        event: Event,
        activation: Activation,
        at: Instant,
        out: &mut Vec<Effect>,
    ) -> Flow {
        match event {
            Event::Pressed { shortcut, source } => match shortcut {
                Shortcut::Dictate => {
                    self.press(Hold::new(activation, source, at), out);
                    Flow::Continue
                }
                Shortcut::Read | Shortcut::ReadScreen => {
                    out.push(Notice::ReadingWhileDictating.into());
                    Flow::Continue
                }
                Shortcut::Pause => Flow::Continue,
                Shortcut::Cancel => {
                    self.abandon(out);
                    Flow::IDLE
                }
            },
            Event::RecordingStarted(run)
            | Event::RecordingFailed(run)
            | Event::TranscriptReady(run)
            | Event::TranscriptEmpty(run)
            | Event::TranscriptFailed(run)
            | Event::TextInserted(run)
            | Event::InsertFailed(run)
                if run == self.run =>
            {
                self.result(event, out)
            }
            Event::PermissionLost(Permission::Microphone) => self.microphone_not_allowed(out),
            Event::PermissionLost(Permission::Shortcuts) => {
                self.shortcuts_lost(out);
                Flow::Continue
            }
            Event::DeviceLost(Device::Microphone) => self.microphone_lost(out),
            Event::RecordingFull if self.is_recording() => {
                self.finish(out);
                out.push(Notice::RecordingFull(self.run).into());
                Flow::Continue
            }
            Event::MicrophoneSilent if self.is_recording() => {
                out.push(Notice::MicrophoneSilent(self.run).into());
                Flow::Continue
            }
            _ => Flow::Continue,
        }
    }

    /// The press whose release still decides something.
    pub(crate) fn held_since(&self) -> Option<Instant> {
        match self.hold() {
            Some(Hold::Held { pressed_at }) => Some(pressed_at),
            Some(Hold::Locked) | None => None,
        }
    }

    /// The dictation key went up for real, after being down for `held`.
    pub(crate) fn key_released(
        &mut self,
        held: Duration,
        activation: Activation,
        out: &mut Vec<Effect>,
    ) {
        if let Activation::HoldOrToggle { threshold } = activation
            && held < threshold
        {
            self.lock();
            return;
        }
        match &mut self.phase {
            Phase::Recording { .. } => self.finish(out),
            Phase::Transcribing { queued } | Phase::Inserting { queued } => *queued = None,
        }
    }

    /// Makes the recording, or the queued one, outlive the key.
    pub(crate) fn lock(&mut self) {
        match &mut self.phase {
            Phase::Recording { hold, .. } => *hold = Hold::Locked,
            Phase::Transcribing { queued } | Phase::Inserting { queued } => {
                if let Some(hold) = queued {
                    *hold = Hold::Locked;
                }
            }
        }
    }

    /// Drops the take without a result.
    pub(crate) fn abandon(&self, out: &mut Vec<Effect>) {
        match self.phase {
            Phase::Recording { .. } => {
                out.push(DictationEffect::DiscardRecording(self.run).into());
            }
            Phase::Transcribing { .. } => {
                out.push(DictationEffect::CancelTranscription(self.run).into());
            }
            // Pasting cannot be taken back halfway.
            Phase::Inserting { .. } => {}
        }
    }

    pub(crate) fn status(&self) -> Status {
        let run = self.run;
        match self.phase {
            Phase::Recording { open, hold } => Status::Recording {
                run,
                open,
                locked: hold == Hold::Locked,
            },
            Phase::Transcribing { queued } => Status::Transcribing {
                run,
                queued: queued.is_some(),
            },
            Phase::Inserting { queued } => Status::Inserting {
                run,
                queued: queued.is_some(),
            },
        }
    }

    fn is_recording(&self) -> bool {
        matches!(self.phase, Phase::Recording { .. })
    }

    fn hold(&self) -> Option<Hold> {
        match self.phase {
            Phase::Recording { hold, .. } => Some(hold),
            Phase::Transcribing { queued } | Phase::Inserting { queued } => queued,
        }
    }

    /// Auto-repeat never gets here, so any press ends a recording, even a held one: its release was
    /// lost, or the press came from outside the keyboard.
    fn press(&mut self, new: Hold, out: &mut Vec<Effect>) {
        match &mut self.phase {
            Phase::Recording { .. } => self.finish(out),
            Phase::Transcribing { queued } | Phase::Inserting { queued } => {
                *queued = match (*queued, new) {
                    // The release of the first one was lost: this is the press that counts.
                    (None, _) | (Some(Hold::Held { .. }), Hold::Held { .. }) => Some(new),
                    (Some(_), _) => None,
                };
            }
        }
    }

    fn finish(&mut self, out: &mut Vec<Effect>) {
        out.push(DictationEffect::StopRecording(self.run).into());
        out.push(DictationEffect::Transcribe(self.run).into());
        self.phase = Phase::Transcribing { queued: None };
    }

    /// A result of this run. One that does not fit the phase is a duplicate or came late.
    fn result(&mut self, event: Event, out: &mut Vec<Effect>) -> Flow {
        let run = self.run;
        let (next, notice) = match (event, &mut self.phase) {
            (Event::RecordingStarted(_), Phase::Recording { open, .. }) => {
                *open = true;
                return Flow::Continue;
            }
            (Event::RecordingFailed(_), Phase::Recording { .. }) => {
                (None, Some(Notice::RecordingFailed(run)))
            }
            // A short press can end before the microphone gives up opening.
            (Event::RecordingFailed(_), Phase::Transcribing { queued }) => {
                out.push(DictationEffect::CancelTranscription(run).into());
                (*queued, Some(Notice::RecordingFailed(run)))
            }
            (Event::TranscriptReady(_), Phase::Transcribing { queued }) => {
                out.push(DictationEffect::InsertText(run).into());
                self.phase = Phase::Inserting { queued: *queued };
                return Flow::Continue;
            }
            (Event::TranscriptEmpty(_), Phase::Transcribing { queued }) => {
                (*queued, Some(Notice::NothingHeard(run)))
            }
            (Event::TranscriptFailed(_), Phase::Transcribing { queued }) => {
                (*queued, Some(Notice::TranscriptionFailed(run)))
            }
            (Event::TextInserted(_), Phase::Inserting { queued }) => (*queued, None),
            (Event::InsertFailed(_), Phase::Inserting { queued }) => {
                (*queued, Some(Notice::InsertFailed(run)))
            }
            _ => return Flow::Continue,
        };
        out.extend(notice.map(Effect::from));
        Flow::Over { next }
    }

    /// The audio is thrown away: the user took back the consent to record it.
    fn microphone_not_allowed(&mut self, out: &mut Vec<Effect>) -> Flow {
        if self.is_recording() {
            self.abandon(out);
            out.push(Notice::MicrophoneNotAllowed(self.run).into());
            return Flow::IDLE;
        }
        if self.drop_queued() {
            out.push(Notice::MicrophoneNotAllowed(self.run).into());
        }
        Flow::Continue
    }

    /// Nothing may ever come to end the recording, so it ends here, with the words kept.
    fn shortcuts_lost(&mut self, out: &mut Vec<Effect>) {
        let was_recording = self.is_recording();
        if was_recording {
            self.finish(out);
        }
        if was_recording || self.drop_queued() {
            out.push(Notice::ShortcutsLost(self.run).into());
        }
    }

    /// A queued press stays: by then the system may have another microphone to offer.
    fn microphone_lost(&mut self, out: &mut Vec<Effect>) -> Flow {
        let Phase::Recording { open, .. } = self.phase else {
            return Flow::Continue;
        };
        if open {
            self.finish(out);
        } else {
            self.abandon(out);
        }
        out.push(Notice::MicrophoneLost(self.run).into());
        if open { Flow::Continue } else { Flow::IDLE }
    }

    /// Returns whether there was a press to drop.
    fn drop_queued(&mut self) -> bool {
        match &mut self.phase {
            Phase::Recording { .. } => false,
            Phase::Transcribing { queued } | Phase::Inserting { queued } => queued.take().is_some(),
        }
    }
}
