//! Keeping the sound of an entry, on a thread of its own.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use audie_timeline::HistoryTimeline;

use crate::sound::SoundWriter;
use crate::{EntryId, History, HistoryError};

/// Sound that waits for the disk: 40 seconds at 24 kHz, in 4 MB. More than that means a disk that
/// stopped answering.
const MOST_WAITING: usize = 1_000_000;

/// Takes the sound of an entry while it is made, one channel, and never waits for the disk.
///
/// The entry has it once [`finish`](Self::finish) was called and the writing is done. Dropped before
/// that, it leaves nothing.
pub struct Tape {
    to_writer: Sender<Message>,
    waiting: Arc<AtomicUsize>,
    /// What comes after a gap would be out of step with the words, so the tape ends there.
    is_cut: bool,
}

enum Message {
    Sound(Vec<f32>),
    End(Option<HistoryTimeline>),
}

impl Tape {
    /// `kept` is called on the thread of the tape when the entry has the sound.
    pub fn start(
        history: Arc<History>,
        id: EntryId,
        rate: u32,
        kept: impl FnOnce() + Send + 'static,
    ) -> io::Result<Self> {
        let (to_writer, inbox) = channel();
        let waiting = Arc::new(AtomicUsize::new(0));
        let written = Arc::clone(&waiting);
        std::thread::Builder::new()
            .name("history-sound".to_owned())
            .spawn(move || match write(&history, id, rate, &inbox, &written) {
                Ok(true) => kept(),
                Ok(false) => {}
                Err(error) => tracing::error!(%error, "a sound did not get into the history"),
            })?;
        Ok(Self {
            to_writer,
            waiting,
            is_cut: false,
        })
    }

    pub fn push(&mut self, pcm: &[f32]) {
        if self.is_cut || pcm.is_empty() {
            return;
        }
        if self.waiting.load(Ordering::Relaxed) + pcm.len() > MOST_WAITING {
            tracing::warn!("the disk is too slow to keep the rest of a sound");
            self.is_cut = true;
            return;
        }
        self.send(pcm.to_vec());
    }

    /// The same, for sound that is already whole in memory: nothing is copied, however long.
    pub fn push_whole(&mut self, pcm: Vec<f32>) {
        if !self.is_cut {
            self.send(pcm);
        }
    }

    /// The sound is over, whole or not. `timeline` loses what it says of sound that is not here.
    pub fn finish(self, timeline: Option<HistoryTimeline>) {
        // It fails only when the writer gave up, which it has already said.
        drop(self.to_writer.send(Message::End(timeline)));
    }

    fn send(&mut self, pcm: Vec<f32>) {
        self.waiting.fetch_add(pcm.len(), Ordering::Relaxed);
        self.is_cut = self.to_writer.send(Message::Sound(pcm)).is_err();
    }
}

/// Returns whether the entry got the sound. It may be gone by then, or there may be none.
fn write(
    history: &History,
    id: EntryId,
    rate: u32,
    inbox: &Receiver<Message>,
    waiting: &AtomicUsize,
) -> Result<bool, HistoryError> {
    let file = history.new_audio_file()?;
    let mut sound = SoundWriter::create(file.path(), rate)?;
    for message in inbox {
        match message {
            Message::Sound(pcm) => {
                sound.push(&pcm)?;
                waiting.fetch_sub(pcm.len(), Ordering::Relaxed);
            }
            Message::End(timeline) => {
                let samples = sound.finish()?;
                if samples == 0 {
                    return Ok(false);
                }
                let timeline = timeline.map(|mut timeline| {
                    timeline.cut(samples);
                    timeline
                });
                return history.attach_sound(id, file, timeline.as_ref());
            }
        }
    }
    Ok(false)
}
