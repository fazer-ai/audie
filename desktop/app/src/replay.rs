//! Hears an entry of the history again. One at a time, and never over a reading or a dictation.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use audie_audio::{AudioError, DeviceId, Feed, PlayOptions, Playback, Player, PlayerEvent};
use audie_contract::{Activity, HistoryPlayback};
use audie_history::SoundFile;

/// Sound kept in memory ahead of what is heard.
const AHEAD: Duration = Duration::from_secs(5);
/// Played before the place that was asked for. The mark of a word can come a little after its
/// sound begins, and without this the first letter is cut.
const LEAD: u32 = 80;

pub(crate) struct Replay {
    player: Player,
    now: Arc<Mutex<Option<Now>>>,
    was_idle: Mutex<bool>,
    changed: Arc<dyn Fn() + Send + Sync>,
}

struct Now {
    id: String,
    playback: Playback,
    paused: bool,
    rate: u32,
    /// The sample it started from.
    from: u64,
    /// Where it was asked to start, in milliseconds. The lead before it is not shown.
    asked: u32,
    /// Tells it from another playback of the same entry.
    mark: Arc<()>,
}

impl Replay {
    /// `changed` is called when something starts, stops, or ends by itself.
    pub(crate) fn new(player: Player, changed: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            player,
            now: Arc::default(),
            was_idle: Mutex::new(true),
            changed: Arc::new(changed),
        }
    }

    /// Plays from `at`, in milliseconds, instead of what was playing.
    pub(crate) fn play(
        &self,
        id: String,
        mut sound: SoundFile,
        at: u32,
        device: Option<DeviceId>,
    ) -> Result<(), AudioError> {
        let rate = sound.rate();
        let asked = at.min(millis(sound.samples(), rate));
        let from =
            (u64::from(at.saturating_sub(LEAD)) * u64::from(rate) / 1_000).min(sound.samples());
        sound.seek(from);
        let mark = Arc::new(());
        let options = PlayOptions {
            device,
            ahead: AHEAD,
            pause_when_gone: true,
            ..PlayOptions::default()
        };
        // Held until it is in place, so an event of the new one waits to find it there.
        let mut now = lock(&self.now);
        let (playback, feed) = self.player.play(options, self.listener(&mark))?;
        std::thread::Builder::new()
            .name("history-replay".to_owned())
            .spawn(move || pour(&mut sound, feed))
            .map_err(|error| AudioError::Failed {
                detail: error.to_string(),
            })?;
        let before = now.replace(Now {
            id,
            playback,
            paused: false,
            rate,
            from,
            asked,
            mark,
        });
        drop(now);
        drop(before);
        (self.changed)();
        Ok(())
    }

    pub(crate) fn pause(&self, paused: bool) {
        if let Some(now) = lock(&self.now).as_mut() {
            now.paused = paused;
            if paused {
                now.playback.pause();
            } else {
                now.playback.resume();
            }
        }
        (self.changed)();
    }

    pub(crate) fn stop(&self) {
        self.stop_if(|_| true);
    }

    /// For an entry that is about to go away.
    pub(crate) fn stop_entry(&self, id: &str) {
        self.stop_if(|now| now.id == id);
    }

    /// Gives way to a reading or a dictation that starts.
    pub(crate) fn follow(&self, activity: Activity) {
        let is_idle = activity == Activity::Idle;
        let was_idle = std::mem::replace(&mut *lock(&self.was_idle), is_idle);
        if was_idle && !is_idle {
            self.stop();
        }
    }

    pub(crate) fn now(&self) -> Option<HistoryPlayback> {
        let now = lock(&self.now);
        let now = now.as_ref()?;
        let heard = now.playback.position().map_or(0, |at| at.sample);
        Some(HistoryPlayback {
            id: now.id.clone(),
            playing: !now.paused,
            at: millis(now.from + heard, now.rate).max(now.asked),
        })
    }

    fn stop_if(&self, is_it: impl FnOnce(&mut Now) -> bool) {
        // The lock goes first: dropping the playback stops it.
        let stopped = lock(&self.now).take_if(is_it);
        if stopped.is_some() {
            (self.changed)();
        }
    }

    fn listener(&self, mark: &Arc<()>) -> impl FnMut(PlayerEvent) + Send + 'static {
        let playing = Arc::clone(&self.now);
        let mark = Arc::clone(mark);
        let changed = Arc::clone(&self.changed);
        move |event| {
            let mut playing = lock(&playing);
            let Some(now) = playing.as_mut().filter(|now| Arc::ptr_eq(&now.mark, &mark)) else {
                return;
            };
            let ended = match event {
                PlayerEvent::Started | PlayerEvent::DeviceChanged { paused: false } => return,
                PlayerEvent::DeviceChanged { paused: true } => {
                    now.paused = true;
                    None
                }
                PlayerEvent::Interrupted(error) => {
                    tracing::warn!(%error, "no output to play the history on");
                    now.paused = true;
                    None
                }
                PlayerEvent::Finished => playing.take(),
            };
            drop(playing);
            drop(ended);
            changed();
        }
    }
}

/// Reads the file at the pace it is heard, until its end or until the playback stops.
fn pour(sound: &mut SoundFile, mut feed: Feed) {
    let rate = sound.rate();
    let mut segment = feed.segment();
    let mut pcm = Vec::new();
    loop {
        match sound.read(&mut pcm) {
            Ok(true) if segment.push(&pcm, rate).is_ok() => {}
            Ok(_) => return,
            Err(error) => {
                tracing::error!(%error, "could not read a sound of the history");
                return;
            }
        }
    }
}

pub(crate) fn millis(samples: u64, rate: u32) -> u32 {
    u32::try_from(samples * 1_000 / u64::from(rate.max(1))).unwrap_or(u32::MAX)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Instant;

    use audie_audio::{Device, OpenOutput, OutputStream, Outputs, Render};
    use audie_history::{EntryId, History};
    use audie_user_text::UserText;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(10);
    const RATE: u32 = 24_000;

    /// A device that plays in real time and makes no noise.
    struct Silent;

    impl Outputs for Silent {
        fn list(&self) -> Result<Vec<Device>, AudioError> {
            Ok(Vec::new())
        }
        fn open(&self, _: Option<&DeviceId>) -> Result<Box<dyn OpenOutput>, AudioError> {
            Ok(Box::new(Silent))
        }
    }

    impl OpenOutput for Silent {
        fn id(&self) -> Option<DeviceId> {
            None
        }

        fn rate(&self) -> u32 {
            RATE
        }
        fn start(
            self: Box<Self>,
            mut render: Render,
            _: Box<dyn Fn() + Send>,
        ) -> Result<Box<dyn OutputStream>, AudioError> {
            let open = Arc::new(AtomicBool::new(true));
            let playing = Arc::clone(&open);
            std::thread::spawn(move || {
                let start = Instant::now();
                let mut at = Duration::ZERO;
                while playing.load(Ordering::Relaxed) {
                    render.render(RATE as usize / 100, start + at, |_| {});
                    at += Duration::from_millis(10);
                    std::thread::sleep((start + at).saturating_duration_since(Instant::now()));
                }
            });
            Ok(Box::new(SilentStream(open)))
        }
    }

    struct SilentStream(Arc<AtomicBool>);
    impl OutputStream for SilentStream {}
    impl Drop for SilentStream {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Relaxed);
        }
    }

    struct Fixture {
        _folder: tempfile::TempDir,
        history: Arc<History>,
        replay: Replay,
        changes: Receiver<()>,
    }

    impl Fixture {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let (tell, changes) = channel();
            Self {
                history: Arc::new(History::open(folder.path()).unwrap()),
                _folder: folder,
                replay: Replay::new(Player::new(Arc::new(Silent)), move || {
                    tell.send(()).unwrap_or_default()
                }),
                changes,
            }
        }

        fn sound(&self, seconds: f32) -> SoundFile {
            let id = self.dictation();
            let (tell, kept) = channel();
            let tape = audie_history::Tape::start(Arc::clone(&self.history), id, RATE, move || {
                tell.send(()).unwrap();
            });
            let mut tape = tape.unwrap();
            tape.push_whole(vec![0.1; (seconds * RATE as f32) as usize]);
            tape.finish(None);
            kept.recv_timeout(PATIENCE).unwrap();
            let entry = self.history.get(id).unwrap().unwrap();
            SoundFile::open(&entry.audio.unwrap()).unwrap()
        }

        fn dictation(&self) -> EntryId {
            self.history
                .add_dictation(audie_history::NewDictation {
                    at: jiff::Timestamp::now(),
                    raw: UserText::new("um"),
                    text: UserText::new("um"),
                    language: None,
                    duration: Duration::ZERO,
                    file: None,
                    audio: None,
                })
                .unwrap()
        }

        fn play(&self, id: &str, sound: SoundFile, at: u32) {
            self.replay.play(id.to_owned(), sound, at, None).unwrap();
            self.changes.recv_timeout(PATIENCE).unwrap();
        }

        /// Waits until it is past `at`, and returns where it is.
        fn wait_past(&self, at: u32) -> u32 {
            let end = Instant::now() + PATIENCE;
            loop {
                let now = self.replay.now().unwrap();
                if now.at > at {
                    return now.at;
                }
                assert!(Instant::now() < end, "{now:?}");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    #[test]
    fn it_starts_where_it_is_told_and_ends_by_itself() {
        let app = Fixture::new();
        app.play("7", app.sound(3.0), 2_500);
        let now = app.replay.now().unwrap();
        assert_eq!((now.id.as_str(), now.playing), ("7", true));
        assert!((2_500..3_000).contains(&now.at), "{now:?}");
        app.wait_past(2_600);
        app.changes.recv_timeout(PATIENCE).unwrap();
        assert_eq!(app.replay.now(), None);
    }

    #[test]
    fn a_pause_keeps_the_place() {
        let app = Fixture::new();
        app.play("1", app.sound(30.0), 0);
        app.wait_past(50);
        app.replay.pause(true);
        // What the device already had when it was paused is still counted.
        std::thread::sleep(Duration::from_millis(50));
        let held = app.replay.now().unwrap();
        assert!(!held.playing);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(app.replay.now().unwrap(), held);
        app.replay.pause(false);
        assert!(app.replay.now().unwrap().playing);
        app.wait_past(held.at + 50);
    }

    #[test]
    fn another_entry_takes_the_place_of_the_one_that_plays() {
        let app = Fixture::new();
        app.play("1", app.sound(0.5), 0);
        app.wait_past(50);
        app.play("2", app.sound(30.0), 0);
        // The end of the first one, had it gone on, must not end the second.
        app.wait_past(800);
        assert_eq!(app.replay.now().unwrap().id, "2");
        app.replay.stop_entry("1");
        assert!(app.replay.now().is_some());
        app.replay.stop_entry("2");
        assert_eq!(app.replay.now(), None);
    }

    #[test]
    fn a_reading_that_starts_silences_it_and_one_that_ends_does_not() {
        let app = Fixture::new();
        let reading = |speaking| Activity::Reading {
            speaking,
            paused: false,
        };
        app.replay.follow(reading(false));
        // The person plays an entry over a reading, which is on its way out.
        app.play("1", app.sound(30.0), 0);
        app.replay.follow(reading(true));
        app.replay.follow(Activity::Idle);
        assert!(app.replay.now().is_some());
        app.replay.follow(reading(false));
        assert_eq!(app.replay.now(), None);
        app.changes.recv_timeout(PATIENCE).unwrap();
    }
}
