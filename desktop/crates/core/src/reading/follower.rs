//! Tells the highlight what changed since it was last told.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use audie_audio::{PlayState, Position};
use audie_session::RunId;
use audie_timeline::{PlaybackState, ReadingProgress};

use super::track::{Spoken, TRACK_RATE, Track};
use super::{Highlighter, lock};

/// The highlight guesses the position in between.
const PROGRESS: Duration = Duration::from_millis(100);

pub(super) struct Follower {
    run: RunId,
    /// The chunk and the revision the highlight has.
    chunk: Option<(u32, u32)>,
    spoken: Option<Spoken>,
    progress: Option<(PlaybackState, Instant)>,
    is_paused_before: bool,
}

impl Follower {
    pub(super) fn new(run: RunId) -> Self {
        Self {
            run,
            chunk: None,
            spoken: None,
            progress: None,
            is_paused_before: false,
        }
    }

    /// Nothing was heard yet.
    pub(super) fn wait(&mut self, is_paused: bool, highlighter: &mut dyn Highlighter) {
        if self.is_paused_before != is_paused {
            self.is_paused_before = is_paused;
            highlighter.paused_before_sound(is_paused);
        }
    }

    pub(super) fn look(
        &mut self,
        position: Position,
        track: &Mutex<Track>,
        highlighter: &mut dyn Highlighter,
    ) {
        // The voice waits for this lock, so nothing is told while it is held.
        let (moment, timeline, spoken) = {
            let mut track = lock(track);
            let Some(moment) = track.moment(position.segment, position.sample) else {
                return;
            };
            let timeline = track
                .timeline(moment)
                .filter(|now| self.chunk != Some((now.chunk, now.revision)))
                .cloned();
            (moment, timeline, track.spoken(moment))
        };
        if let Some(timeline) = timeline {
            self.chunk = Some((timeline.chunk, timeline.revision));
            highlighter.chunk(&timeline);
        }
        let state = match position.state {
            PlayState::Playing => PlaybackState::Playing,
            PlayState::Paused => PlaybackState::Paused,
            PlayState::Waiting => PlaybackState::Starved,
        };
        let is_known = self.progress.is_some_and(|(known, at)| {
            known == state && (state != PlaybackState::Playing || at.elapsed() < PROGRESS)
        });
        if !is_known {
            self.progress = Some((state, Instant::now()));
            highlighter.progress(&ReadingProgress {
                read_id: self.run.get(),
                played: moment.played,
                sample_rate: TRACK_RATE,
                state,
                // The player counts what was heard.
                latency_samples: 0,
            });
        }
        if spoken.is_some() && spoken != self.spoken {
            self.spoken = spoken;
            if let Some(spoken) = &self.spoken {
                highlighter.show(spoken);
            }
        }
    }
}
