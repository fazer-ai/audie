//! The reading half. It stands alone when dictation is off, so nothing here can name a
//! `DictationEffect`.

use crate::effect::Runs;
use crate::{Device, Effect, Event, Notice, ReadingEffect, RunId, Shortcut, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Playback {
    /// The person is choosing a part of the screen.
    Choosing,
    /// Taking the selection and making the first sound.
    Preparing,
    Speaking,
    Paused,
}

#[derive(Debug, Clone, Copy)]
struct Reading {
    run: RunId,
    playback: Playback,
}

/// At most one reading.
#[derive(Debug, Default)]
pub(crate) struct Player {
    current: Option<Reading>,
}

/// All that reading can ask for in one step.
#[derive(Debug, Default)]
pub(crate) struct Step {
    effect: Option<ReadingEffect>,
    notice: Option<Notice>,
}

impl Step {
    pub(crate) fn push_to(self, out: &mut Vec<Effect>) {
        out.extend(self.effect.map(Effect::from));
        out.extend(self.notice.map(Effect::from));
    }
}

impl From<Option<ReadingEffect>> for Step {
    fn from(effect: Option<ReadingEffect>) -> Self {
        Self {
            effect,
            notice: None,
        }
    }
}

impl Player {
    pub(crate) fn handle(&mut self, event: Event, runs: &mut Runs) -> Step {
        match event {
            Event::Pressed { shortcut, .. } => match shortcut {
                Shortcut::Read => {
                    let effect = self.stop().unwrap_or_else(|| {
                        ReadingEffect::StartReading(self.start(Playback::Preparing, runs))
                    });
                    Some(effect).into()
                }
                Shortcut::ReadScreen => {
                    let effect = self.stop().unwrap_or_else(|| {
                        ReadingEffect::StartReadingScreen(self.start(Playback::Choosing, runs))
                    });
                    Some(effect).into()
                }
                Shortcut::Pause => self.toggle_pause().into(),
                Shortcut::Cancel => self.stop().into(),
                Shortcut::Dictate => Step::default(),
            },
            Event::ScreenChosen(run) => {
                if let Some(reading) = self.current_if(run)
                    && reading.playback == Playback::Choosing
                {
                    reading.playback = Playback::Preparing;
                }
                Step::default()
            }
            Event::SpeechStarted(run) => {
                if let Some(reading) = self.current_if(run)
                    && reading.playback == Playback::Preparing
                {
                    reading.playback = Playback::Speaking;
                }
                Step::default()
            }
            Event::SpeechFinished(run) => {
                self.end(run);
                Step::default()
            }
            Event::SpeechFailed(run) => Step {
                effect: None,
                notice: self.end(run).then_some(Notice::SpeechFailed(run)),
            },
            Event::DeviceLost(Device::Speaker) => self.speaker_lost(),
            _ => Step::default(),
        }
    }

    pub(crate) fn stop(&mut self) -> Option<ReadingEffect> {
        let reading = self.current.take()?;
        Some(ReadingEffect::StopReading(reading.run))
    }

    pub(crate) fn status(&self) -> Status {
        match self.current {
            None => Status::Idle,
            Some(Reading { run, playback }) => match playback {
                Playback::Choosing => Status::ChoosingOnScreen(run),
                Playback::Preparing => Status::PreparingReading(run),
                Playback::Speaking => Status::Reading(run),
                Playback::Paused => Status::ReadingPaused(run),
            },
        }
    }

    fn start(&mut self, playback: Playback, runs: &mut Runs) -> RunId {
        let run = runs.next();
        self.current = Some(Reading { run, playback });
        run
    }

    /// There is no sound to hold back while preparing, so pause does nothing then.
    fn toggle_pause(&mut self) -> Option<ReadingEffect> {
        let reading = self.current.as_mut()?;
        match reading.playback {
            Playback::Choosing | Playback::Preparing => None,
            Playback::Speaking => {
                reading.playback = Playback::Paused;
                Some(ReadingEffect::PauseReading(reading.run))
            }
            Playback::Paused => {
                reading.playback = Playback::Speaking;
                Some(ReadingEffect::ResumeReading(reading.run))
            }
        }
    }

    /// Pauses, so that unplugging the headphones does not send the text to the loudspeaker. One still
    /// preparing pauses too: it had no output to start on, and waits for the person.
    fn speaker_lost(&mut self) -> Step {
        match &mut self.current {
            Some(Reading { run, playback })
                if !matches!(playback, Playback::Choosing | Playback::Paused) =>
            {
                *playback = Playback::Paused;
                Step {
                    effect: Some(ReadingEffect::PauseReading(*run)),
                    notice: Some(Notice::SpeakerLost(*run)),
                }
            }
            _ => Step::default(),
        }
    }

    /// Ends the reading `run`. Returns whether it was the current one.
    fn end(&mut self, run: RunId) -> bool {
        self.current.take_if(|reading| reading.run == run).is_some()
    }

    fn current_if(&mut self, run: RunId) -> Option<&mut Reading> {
        self.current.as_mut().filter(|reading| reading.run == run)
    }
}
