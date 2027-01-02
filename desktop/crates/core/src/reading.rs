//! From the shortcut to the sound: take the selection, tidy the text, speak it, and follow the words.
//!
//! One thread reads: it owns the way to the selection and the engine, and makes the sound ahead of the
//! player. While a text is spoken, a second one follows the player and tells the highlight which word
//! is being heard. Pausing and stopping go straight to the player, so they never wait for the engine.

use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use audie_audio::{AudioError, DeviceId, PlayOptions, PlayState, Playback, Player, PlayerEvent};
use audie_audio::{Feed, PushError, SegmentFeed};
use audie_contract::AppError;
use audie_platform::{PlatformError, ScreenReader, Selection, SelectionReader};
use audie_session::{Device, Event, ReadingEffect, RunId};
use audie_speech::{Cancel, Flow, SpeechError, Speed, Synthesizer, TtsRequest, TtsSink, WordMark};
use audie_text::chunker::{ChunkLimits, ChunkOptions, plan_read};
use audie_text::language::{Lang, ReadLanguages, main_language};
use audie_text::markdown::to_display;
use audie_text::pronunciation::PronunciationRule;
use audie_text::speech::{ChunkPreparer, PreparedChunk, SpeechRules};
use audie_text::timing::{ChunkIds, ChunkTimelineBuilder, PlanChunk, PreparedSpeech, ReadPace};
use audie_timeline::{ChunkTimeline, ReadingProgress, Utf16Index};
use audie_user_text::UserText;

use crate::rewrite::{Ahead, Part, Passage};
use crate::thread::{guarded, send};
use crate::{ReadingDriver, Reporter, Rewrite};
use edges::Edges;
use follower::Follower;
use taping::Taping;
pub use taping::{TAPE_RATE, Tape};
pub use track::Spoken;
use track::{TRACK_RATE, Track};

mod edges;
mod follower;
mod taping;
mod track;

/// Marks the word being spoken. Called on a thread of its own, about sixty times a second at most.
pub trait Highlighter: Send {
    /// A reading starts. `display` is the text the places of [`Spoken`] and of the timelines are in.
    fn begin(&mut self, run: RunId, selection: &Selection, display: &UserText);
    /// When the words of the part being heard are spoken. It comes again, with a higher revision,
    /// when more is known.
    fn chunk(&mut self, timeline: &ChunkTimeline);
    /// Where the reading is, a few times a second and whenever it stops or goes on.
    fn progress(&mut self, progress: &ReadingProgress);
    /// The reading is paused, or not anymore, with nothing heard so far.
    fn paused_before_sound(&mut self, is_paused: bool);
    /// Another word or sentence is being heard.
    fn show(&mut self, spoken: &Spoken);
    fn end(&mut self);
}

/// What the person chose, read again for each reading.
#[derive(Clone, Default)]
pub struct ReadingOptions {
    /// The voice of each language that has one, with the person's own language first.
    pub voices: Vec<(Lang, String)>,
    pub speed: Speed,
    /// Spell out numbers, dates and the like the way they are said.
    pub normalize: bool,
    pub dictionary: Vec<PronunciationRule>,
    /// Puts other words in the place of the text, right before it is spoken.
    pub rewrite: Option<Rewrite>,
    /// None is the default output of the system.
    pub output: Option<DeviceId>,
}

/// A text that is about to be read, for the history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadText {
    pub text: UserText,
    pub language: Lang,
    /// The one that speaks `language`.
    pub voice: Option<String>,
}

pub struct ReadingParts {
    pub selection: Box<dyn SelectionReader>,
    pub screen: Box<dyn ScreenReader>,
    pub synthesizer: Box<dyn Synthesizer>,
    pub player: Player,
    pub highlighter: Box<dyn Highlighter>,
    pub options: Box<dyn Fn() -> ReadingOptions + Send>,
    pub on_read: OnRead,
}

/// Called when a text is about to be read. Answers with where its sound goes, if it is to be kept.
pub type OnRead = Box<dyn FnMut(ReadText) -> Option<Box<dyn Tape>> + Send>;

/// Where the text to read is.
#[derive(Clone, Copy)]
enum Place {
    Selection,
    Screen,
}

enum Job {
    Read(RunId, Place, Arc<Control>),
    Preview(Sample, Arc<Control>, Sender<Heard>),
}

/// A sentence to hear a voice with.
struct Sample {
    text: UserText,
    language: Lang,
    voice: String,
}

/// What happens to a sample.
enum Heard {
    Started,
    /// Also when it was stopped. The first one is what counts.
    Ended(Result<(), AppError>),
}

/// Lets a voice be heard before it is chosen. It speaks on the thread that reads, so it waits for a
/// reading that is still being made, and a new reading silences it.
#[derive(Clone)]
pub struct Previewer {
    to_reader: Sender<Job>,
    current: Arc<Mutex<Option<Hold>>>,
    /// Of the one that sounds, for [`Self::wait`].
    heard: Arc<Mutex<Option<Receiver<Heard>>>>,
}

impl Previewer {
    fn new(to_reader: Sender<Job>) -> Self {
        Self {
            to_reader,
            current: Arc::default(),
            heard: Arc::default(),
        }
    }

    /// Says `text` instead of the one before. Returns when it starts to sound, or was stopped.
    pub fn play(&self, text: &str, language: Lang, voice: &str) -> Result<(), AppError> {
        let sample = Sample {
            text: UserText::new(text),
            language,
            voice: voice.to_owned(),
        };
        let control = Arc::new(Control::default());
        let (tell, heard) = channel();
        let hold = Hold {
            control: Arc::clone(&control),
            tell: tell.clone(),
        };
        if let Some(before) = lock(&self.current).replace(hold) {
            before.stop();
        }
        send(&self.to_reader, Job::Preview(sample, control, tell));
        match heard.recv() {
            Ok(Heard::Started) => {
                *lock(&self.heard) = Some(heard);
                Ok(())
            }
            Ok(Heard::Ended(result)) => result,
            Err(_) => Err(AppError::new("engine_failed")),
        }
    }

    /// Returns when the last sound of what [`Self::play`] started was heard, or when it is stopped.
    pub fn wait(&self) -> Result<(), AppError> {
        let Some(heard) = lock(&self.heard).take() else {
            return Ok(());
        };
        let ended = heard.iter().find_map(|heard| match heard {
            Heard::Started => None,
            Heard::Ended(result) => Some(result),
        });
        ended.unwrap_or(Ok(()))
    }

    pub fn stop(&self) {
        if let Some(current) = lock(&self.current).take() {
            current.stop();
        }
    }
}

/// Of a sample, to stop it.
struct Hold {
    control: Arc<Control>,
    tell: Sender<Heard>,
}

impl Hold {
    fn stop(self) {
        self.control.stop();
        // Whoever waits hears of it now: the engine can take long to notice.
        drop(self.tell.send(Heard::Ended(Ok(()))));
    }
}

/// The real [`ReadingDriver`].
pub struct ReadingPipeline {
    to_reader: Sender<Job>,
    current: Option<(RunId, Arc<Control>)>,
    previewer: Previewer,
}

impl ReadingPipeline {
    pub fn start(parts: ReadingParts, reporter: Reporter) -> std::io::Result<Self> {
        let (to_reader, jobs) = channel();
        let mut reader = Reader {
            selection: parts.selection,
            screen: parts.screen,
            synthesizer: parts.synthesizer,
            player: parts.player,
            highlighter: Arc::new(Mutex::new(parts.highlighter)),
            options: parts.options,
            on_read: parts.on_read,
            reporter,
        };
        std::thread::Builder::new()
            .name("reading".to_owned())
            .spawn(move || reader.serve(&jobs))?;
        Ok(Self {
            previewer: Previewer::new(to_reader.clone()),
            to_reader,
            current: None,
        })
    }

    #[must_use]
    pub fn previewer(&self) -> Previewer {
        self.previewer.clone()
    }

    fn start_reading(&mut self, run: RunId, place: Place) {
        let control = Arc::new(Control::default());
        if let Some((_, before)) = self.current.replace((run, Arc::clone(&control))) {
            before.stop();
        }
        // A long one would keep the reader busy.
        self.previewer.stop();
        send(&self.to_reader, Job::Read(run, place, control));
    }

    fn control(&self, run: RunId) -> Option<&Control> {
        let (current, control) = self.current.as_ref()?;
        (*current == run).then_some(control)
    }
}

impl ReadingDriver for ReadingPipeline {
    fn run(&mut self, effect: ReadingEffect) {
        match effect {
            ReadingEffect::StartReading(run) => self.start_reading(run, Place::Selection),
            ReadingEffect::StartReadingScreen(run) => self.start_reading(run, Place::Screen),
            ReadingEffect::PauseReading(run) => {
                if let Some(playback) = self.control(run).and_then(Control::playback) {
                    playback.pause();
                }
            }
            ReadingEffect::ResumeReading(run) => {
                if let Some(playback) = self.control(run).and_then(Control::playback) {
                    playback.resume();
                }
            }
            ReadingEffect::StopReading(run) => {
                if let Some((_, control)) = self.current.take_if(|(other, _)| *other == run) {
                    control.stop();
                }
            }
        }
    }
}

impl Drop for ReadingPipeline {
    fn drop(&mut self) {
        if let Some((_, control)) = self.current.take() {
            control.stop();
        }
    }
}

const READ_AS_IS: &str = "read_as_is";

/// Stops or pauses one reading, from the session thread.
#[derive(Default)]
struct Control {
    cancel: Cancel,
    playback: Mutex<Option<Playback>>,
    /// The last sound was heard.
    is_over: AtomicBool,
    as_is: Mutex<AsIs>,
}

/// The notice that the text is not rewritten. It waits for the first sound, which is news and would
/// take it away.
#[derive(Default)]
enum AsIs {
    #[default]
    Silent,
    Waiting(AppError),
    Sounding,
}

impl Control {
    fn stop(&self) {
        // Before the lock: a playback that is put here later sees it.
        self.cancel.cancel();
        self.silence();
    }

    fn silence(&self) {
        if let Some(playback) = lock(&self.playback).take() {
            playback.stop();
        }
    }

    fn hold(&self, playback: Playback) {
        let mut held = lock(&self.playback);
        if self.cancel.is_cancelled() {
            playback.stop();
        } else {
            *held = Some(playback);
        }
    }

    fn sounds(&self, reporter: &Reporter) {
        let before = std::mem::replace(&mut *lock(&self.as_is), AsIs::Sounding);
        if let AsIs::Waiting(cause) = before {
            reporter.notice(READ_AS_IS, cause);
        }
    }

    fn read_as_is(&self, cause: AppError, reporter: &Reporter) {
        let mut as_is = lock(&self.as_is);
        if matches!(*as_is, AsIs::Sounding) {
            reporter.notice(READ_AS_IS, cause);
        } else {
            *as_is = AsIs::Waiting(cause);
        }
    }

    fn playback(&self) -> Option<Playback> {
        lock(&self.playback).clone()
    }

    fn has_ended(&self) -> bool {
        self.cancel.is_cancelled() || self.is_over.load(Ordering::Acquire)
    }
}

/// Silences what fails, or panics, halfway. It goes away before the feed does: a feed that ends says
/// that everything was heard.
struct UnlessDone<'a>(Option<Ending<'a>>);

type Ending<'a> = (&'a Control, fn(&Control));

impl Drop for UnlessDone<'_> {
    fn drop(&mut self) {
        if let Some((control, end)) = self.0 {
            end(control);
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why a reading did not go to its end.
struct Failure(AppError);

impl From<SpeechError> for Failure {
    fn from(error: SpeechError) -> Self {
        tracing::error!(%error, "the voice failed");
        Self(AppError::new(error.code()))
    }
}

impl From<PlatformError> for Failure {
    fn from(error: PlatformError) -> Self {
        tracing::warn!(%error, "could not take the text");
        Self(AppError::new(error.code()))
    }
}

impl From<AudioError> for Failure {
    fn from(error: AudioError) -> Self {
        tracing::error!(%error, "could not play the reading");
        Self(AppError::new(error.code()))
    }
}

struct Reader {
    selection: Box<dyn SelectionReader>,
    screen: Box<dyn ScreenReader>,
    synthesizer: Box<dyn Synthesizer>,
    player: Player,
    /// Held for a whole reading, so the next one waits for the mark of the last to go away.
    highlighter: Arc<Mutex<Box<dyn Highlighter>>>,
    options: Box<dyn Fn() -> ReadingOptions + Send>,
    on_read: OnRead,
    reporter: Reporter,
}

impl Reader {
    fn serve(&mut self, jobs: &Receiver<Job>) {
        for job in jobs {
            match job {
                Job::Read(_, _, control) | Job::Preview(_, control, _)
                    if control.cancel.is_cancelled() => {}
                // The session ignores the failure of a reading the person has stopped.
                Job::Read(run, place, control) => {
                    if let Err(Failure(cause)) = guarded(|| self.read(run, place, &control)) {
                        self.reporter.speech_failed(run, cause);
                    }
                }
                Job::Preview(sample, control, tell) => {
                    let result = guarded(|| self.preview(sample, &control, tell.clone()));
                    // Of one that was stopped there is nothing to tell.
                    if let Err(Failure(cause)) = result
                        && !control.cancel.is_cancelled()
                    {
                        drop(tell.send(Heard::Ended(Err(cause))));
                        control.stop();
                    }
                }
            }
        }
    }

    fn preview(
        &mut self,
        sample: Sample,
        control: &Control,
        tell: Sender<Heard>,
    ) -> Result<(), Failure> {
        let chosen = (self.options)();
        let options = ReadingOptions {
            voices: vec![(sample.language, sample.voice)],
            ..chosen
        };
        let device = options.output.clone();
        let on_event = move |event| {
            let heard = match event {
                PlayerEvent::Started => Heard::Started,
                PlayerEvent::DeviceChanged { .. } => return,
                // It keeps its place, and a sample is not worth going back to.
                PlayerEvent::Interrupted(error) => Heard::Ended(Err(AppError::new(error.code()))),
                PlayerEvent::Finished => Heard::Ended(Ok(())),
            };
            drop(tell.send(heard));
        };
        let (playback, mut feed) = self.player.play(play_options(device), on_event)?;
        control.hold(playback);
        // Not stopped: only the person does that, and then there is no failure to tell.
        let mut unfinished = UnlessDone(Some((control, Control::silence)));
        let languages = ReadLanguages::only(sample.language);
        let chunk =
            ChunkPreparer::new(SpeechRules::new(languages)).prepare(0, sample.text.expose());
        let track = Mutex::new(Track::default());
        let spoken = self.speak(&chunk, &options, &mut feed, &track, None, &control.cancel)?;
        unfinished.0 = None;
        if spoken.is_continue() {
            feed.finish();
        }
        Ok(())
    }

    /// `None` when the person gave up choosing it.
    fn take(
        &mut self,
        run: RunId,
        place: Place,
        control: &Control,
    ) -> Result<Option<Selection>, PlatformError> {
        match place {
            Place::Selection => self.selection.read().map(Some),
            Place::Screen => {
                let reporter = &self.reporter;
                self.screen.read(&|| control.cancel.is_cancelled(), &|| {
                    reporter.report(Event::ScreenChosen(run));
                })
            }
        }
    }

    fn read(&mut self, run: RunId, place: Place, control: &Arc<Control>) -> Result<(), Failure> {
        let Some(selection) = self.take(run, place, control)? else {
            self.reporter.report(Event::SpeechFinished(run));
            return Ok(());
        };
        let options = (self.options)();
        let shown = to_display(selection.text.expose());
        let display = shown.text.as_str();
        if !display.chars().any(char::is_alphanumeric) {
            return Err(match place {
                Place::Selection => PlatformError::NothingSelected,
                Place::Screen => PlatformError::NoText,
            }
            .into());
        }
        let Some(languages) = languages_of(display, &options.voices) else {
            return Err(SpeechError::ModelMissing.into());
        };
        let tape = (self.on_read)(ReadText {
            text: UserText::new(display),
            language: languages.primary,
            voice: voice_of(&options.voices, languages.primary).map(str::to_owned),
        });

        let (playback, mut feed) = self.play(run, control, options.output.clone())?;
        control.hold(playback.clone());
        let mut unfinished = UnlessDone(Some((control, Control::stop)));
        let track = Arc::new(Mutex::new(Track::default()));
        let mut taping = Taping::new(tape, Arc::clone(&track), display);
        self.follow(
            run,
            control,
            playback,
            &track,
            selection,
            UserText::new(display),
        );

        let rules = SpeechRules {
            normalize: options.normalize,
            dictionary: options.dictionary.clone(),
            ..SpeechRules::new(languages)
        };
        let plan = plan_read(display, &rules, &ChunkOptions::new(ChunkLimits::BUFFERED));
        let display_utf16 = Utf16Index::new(&plan.display);
        let mut preparer = ChunkPreparer::new(rules);
        let mut pace = ReadPace::new(options.speed.factor(), TRACK_RATE);
        let mut ahead = match &options.rewrite {
            Some(rewrite) => {
                let parts = plan.chunks.iter().map(|chunk| Passage {
                    text: UserText::new(&*chunk.text),
                    columns: shown.columns_at(chunk.display.start).map(UserText::new),
                });
                Ahead::start(Arc::clone(rewrite), parts.collect(), control.cancel.clone())
            }
            None => Ahead::none(),
        };
        for (index, chunk) in plan.chunks.iter().enumerate() {
            let prepared = match ahead.next() {
                // The spaces around a part are not in its rewrite, and are not another text.
                Part::Rewritten(text) if text.expose().trim() != chunk.text.trim() => {
                    preparer.prepare_rewrite(index, &chunk.text, text.expose())
                }
                Part::Rewritten(_) | Part::AsItIs => preparer.prepare(index, &chunk.text),
                Part::GaveUp(cause) => {
                    control.read_as_is(cause, &self.reporter);
                    preparer.prepare(index, &chunk.text)
                }
            };
            let builder = ChunkTimelineBuilder::new(
                PlanChunk {
                    plan: &plan,
                    display_utf16: &display_utf16,
                    index,
                    ids: ChunkIds {
                        read_id: run.get(),
                        document_id: run.get(),
                        segment: 0,
                        chunk: u32::try_from(index).unwrap_or(u32::MAX),
                    },
                    spoken_from: 0,
                },
                PreparedSpeech::from(&prepared),
                TRACK_RATE,
            )
            .with_pace(pace);
            lock(&track).begin_chunk(builder);
            if self
                .speak(
                    &prepared,
                    &options,
                    &mut feed,
                    &track,
                    Some(&mut taping),
                    &control.cancel,
                )?
                .is_break()
            {
                // Stopped by the person.
                return Ok(());
            }
            if let Some(builder) = lock(&track).end_chunk() {
                pace = builder.pace();
            }
        }
        unfinished.0 = None;
        feed.finish();
        Ok(())
    }

    fn play(
        &self,
        run: RunId,
        control: &Arc<Control>,
        device: Option<DeviceId>,
    ) -> Result<(Playback, Feed), Failure> {
        let reporter = self.reporter.clone();
        // Weak: the control holds the playback, and the playback runs this.
        let control = Arc::downgrade(control);
        let on_event = move |event| match event {
            PlayerEvent::Started => {
                reporter.report(Event::SpeechStarted(run));
                if let Some(control) = control.upgrade() {
                    control.sounds(&reporter);
                }
            }
            PlayerEvent::DeviceChanged { paused } => {
                tracing::info!(paused, "the reading is on another output");
                if paused {
                    reporter.report(Event::DeviceLost(Device::Speaker));
                }
            }
            PlayerEvent::Interrupted(error) => {
                tracing::warn!(%error, "no output to read on");
                reporter.report(Event::DeviceLost(Device::Speaker));
            }
            PlayerEvent::Finished => {
                if let Some(control) = control.upgrade() {
                    control.is_over.store(true, Ordering::Release);
                }
                reporter.report(Event::SpeechFinished(run));
            }
        };
        let options = PlayOptions {
            pause_when_gone: true,
            ..play_options(device)
        };
        Ok(self.player.play(options, on_event)?)
    }

    /// Speaks a chunk, one part for each language in it.
    fn speak(
        &mut self,
        chunk: &PreparedChunk,
        options: &ReadingOptions,
        feed: &mut Feed,
        track: &Mutex<Track>,
        mut taping: Option<&mut Taping>,
        cancel: &Cancel,
    ) -> Result<ControlFlow<()>, Failure> {
        let parts: Vec<_> = chunk
            .segments
            .iter()
            .enumerate()
            // A lone dash or a row of dots makes some engines fail.
            .filter(|(_, run)| run.text.chars().any(char::is_alphanumeric))
            .collect();
        for (at, (run, segment)) in parts.iter().enumerate() {
            let Some(voice) = voice_of(&options.voices, segment.lang) else {
                return Err(SpeechError::UnsupportedLanguage {
                    language: segment.lang.tag().to_owned(),
                }
                .into());
            };
            let request = TtsRequest {
                text: UserText::new(segment.text.as_str()),
                voice: voice.to_owned(),
                language: Some(segment.lang.tag().to_owned()),
                speed: options.speed,
            };
            lock(track).begin_part(*run);
            let mut sink = PartSink {
                feed: feed.segment(),
                track,
                taping: taping.as_deref_mut(),
                edges: Edges::new(at > 0, at + 1 < parts.len()),
                early_words: Vec::new(),
                played: 0,
                rate: 0,
                refused: None,
            };
            let result = self.synthesizer.synthesize(&request, &mut sink, cancel);
            let is_whole = result.is_ok() && sink.refused.is_none();
            sink.finish(is_whole);
            if cancel.is_cancelled() || sink.refused == Some(PushError::Stopped) {
                return Ok(ControlFlow::Break(()));
            }
            result?;
            if let Some(error) = sink.refused {
                return Err(SpeechError::Failed {
                    detail: error.to_string(),
                }
                .into());
            }
        }
        Ok(ControlFlow::Continue(()))
    }

    /// Tells the highlight what is being heard until the reading ends.
    fn follow(
        &self,
        run: RunId,
        control: &Arc<Control>,
        playback: Playback,
        track: &Arc<Mutex<Track>>,
        selection: Selection,
        display: UserText,
    ) {
        let highlighter = Arc::clone(&self.highlighter);
        let control = Arc::clone(control);
        let track = Arc::clone(track);
        let follower = std::thread::Builder::new()
            .name("highlight".to_owned())
            .spawn(move || {
                let mut highlighter = lock(&highlighter);
                if control.has_ended() {
                    return;
                }
                // The end is told even when what follows panics.
                let highlighter = UntilOver(&mut **highlighter);
                highlighter.0.begin(run, &selection, &display);
                // With its picture, which only the highlight may still need.
                drop(selection);
                let mut follower = Follower::new(run);
                while !control.has_ended() {
                    let position = playback.position();
                    match position {
                        Some(position) => follower.look(position, &track, highlighter.0),
                        None => follower.wait(playback.is_paused(), highlighter.0),
                    }
                    let is_moving = position.is_some_and(|at| at.state == PlayState::Playing);
                    std::thread::sleep(if is_moving { FRAME } else { STILL });
                }
            });
        // The reading is worth more than its highlight.
        if let Err(error) = follower {
            tracing::error!(%error, "no thread for the highlight");
        }
    }
}

struct UntilOver<'a>(&'a mut (dyn Highlighter + 'static));

impl Drop for UntilOver<'_> {
    fn drop(&mut self) {
        self.0.end();
    }
}

fn play_options(device: Option<DeviceId>) -> PlayOptions {
    PlayOptions {
        device,
        ..PlayOptions::default()
    }
}

const FRAME: Duration = Duration::from_millis(16);
/// How often to look while nothing sounds.
const STILL: Duration = Duration::from_millis(50);

/// The main language of the text, and the one its foreign passages may be in.
fn languages_of(text: &str, voices: &[(Lang, String)]) -> Option<ReadLanguages> {
    let spoken: Vec<Lang> = voices.iter().map(|(lang, _)| *lang).collect();
    let main = main_language(text, &spoken)?;
    let is_english = |lang: &Lang| !lang.detected_apart_from(Lang::EnUs);
    // English shows up in the middle of any language. In an English text, the person's own does.
    let other = if is_english(&main) {
        spoken.first().filter(|lang| !is_english(lang))
    } else {
        spoken.iter().find(|lang| is_english(lang))
    };
    Some(other.map_or(ReadLanguages::only(main), |other| {
        ReadLanguages::pair(main, *other)
    }))
}

fn voice_of(voices: &[(Lang, String)], lang: Lang) -> Option<&str> {
    voices
        .iter()
        .find(|(spoken, _)| *spoken == lang)
        .map(|(_, voice)| voice.as_str())
}

/// Takes the sound of one part to the player, and its words to the track.
struct PartSink<'a> {
    feed: SegmentFeed<'a>,
    track: &'a Mutex<Track>,
    taping: Option<&'a mut Taping>,
    edges: Edges,
    /// Words that came before any sound told the rate.
    early_words: Vec<WordMark>,
    played: u64,
    rate: u32,
    refused: Option<PushError>,
}

impl PartSink<'_> {
    fn play(&mut self, made: usize, sound: &[f32]) {
        self.played += sound.len() as u64;
        // The track first, so that no sound is heard before its place is known.
        lock(self.track).sound(made, sound, self.played, self.edges.cut, self.rate);
        if let Some(taping) = &mut self.taping {
            taping.push(sound, self.rate);
        }
        if !sound.is_empty()
            && let Err(error) = self.feed.push(sound, self.rate)
        {
            self.refused = Some(error);
        }
    }

    /// A part that was cut short does not get the silence of its end.
    fn finish(&mut self, is_whole: bool) {
        if is_whole {
            let rest = self.edges.finish(self.rate);
            if !rest.is_empty() {
                self.play(0, &rest);
            }
        }
        if let Some(taping) = &mut self.taping {
            taping.end_part(self.played);
        }
    }
}

impl TtsSink for PartSink<'_> {
    fn audio(&mut self, pcm: &[f32], rate: u32) -> Flow {
        if self.rate == 0 {
            self.rate = rate;
        }
        let sound = self.edges.push(pcm, rate);
        self.play(pcm.len(), &sound);
        for mark in std::mem::take(&mut self.early_words) {
            lock(self.track).word(&mark, rate);
        }
        if self.refused.is_some() {
            Flow::Stop
        } else {
            Flow::Continue
        }
    }

    fn word(&mut self, word: WordMark) {
        if self.rate == 0 {
            self.early_words.push(word);
        } else {
            lock(self.track).word(&word, self.rate);
        }
    }
}

#[cfg(test)]
mod tests;
