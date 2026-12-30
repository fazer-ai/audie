//! Audio and video files, one at a time, to text.
//!
//! One thread reads a file, cuts it and transcribes the pieces, so neither the length of a file nor how
//! many there are takes more memory. It has the engine of the dictation, and a dictation always goes
//! first: no piece starts during one, and the one in the engine is given up and done again.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use audie_contract::{Activity, AppError, FileJob, FileState};
use audie_dictation::chunking::QuietCutter;
use audie_dictation::join_transcripts;
use audie_media::MediaFile;
use audie_speech::{Cancel, SpeechError, SttOptions, TRANSCRIPTION_RATE, Transcriber};
use audie_user_text::UserText;

use crate::dictation::{Dictated, DictationOptions, cleaned};
use crate::thread::guarded;

/// Digital silence, and not a very quiet voice. A model makes words up when it hears nothing.
const SILENCE: f32 = 0.001;

pub struct FileParts {
    pub transcriber: Box<dyn Transcriber>,
    /// Read again for each file. No text of a file is ever sent to the AI, whatever is in here.
    pub options: Box<dyn Fn() -> DictationOptions + Send>,
    /// Where the next file goes.
    pub draft: Box<dyn Fn() -> Box<dyn FileDraft> + Send>,
    /// Called once for each file that fails.
    pub on_failed: Box<dyn Fn(&AppError) + Send>,
    /// Called from any thread when [`Files::list`] has something new.
    pub on_changed: Box<dyn Fn() + Send + Sync>,
}

/// What a file becomes, while it is being made. Dropped before `keep`, it leaves nothing.
pub trait FileDraft {
    /// The sound, one channel at [`TRANSCRIPTION_RATE`].
    fn push(&mut self, pcm: &[f32]);
    fn keep(self: Box<Self>, name: String, dictated: Dictated) -> Result<(), AppError>;
}

/// The files that wait, the one being transcribed and the ones that failed.
pub struct Files(Arc<Shared>);

struct Shared {
    queue: Mutex<Queue>,
    changed: Condvar,
    on_changed: Box<dyn Fn() + Send + Sync>,
}

#[derive(Default)]
struct Queue {
    jobs: Vec<Job>,
    last_id: u32,
    activity: Activity,
    /// The piece in the engine, and the job it is of.
    in_engine: Option<(u32, Cancel)>,
    has_stopped: bool,
}

struct Job {
    shown: FileJob,
    path: PathBuf,
}

/// Why a file did not become text.
enum End {
    /// The person cancelled it, or the app is closing.
    Dropped,
    Failed(AppError),
}

impl From<AppError> for End {
    fn from(error: AppError) -> Self {
        Self::Failed(error)
    }
}

impl Files {
    pub fn start(parts: FileParts) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            queue: Mutex::default(),
            changed: Condvar::new(),
            on_changed: parts.on_changed,
        });
        let mut worker = Worker {
            shared: Arc::clone(&shared),
            transcriber: parts.transcriber,
            options: parts.options,
            draft: parts.draft,
            on_failed: parts.on_failed,
        };
        std::thread::Builder::new()
            .name("files".to_owned())
            .spawn(move || worker.serve())?;
        Ok(Self(shared))
    }

    /// In the order they are done.
    #[must_use]
    pub fn list(&self) -> Vec<FileJob> {
        let queue = self.0.lock();
        queue.jobs.iter().map(|job| job.shown.clone()).collect()
    }

    /// Puts files at the end of the queue.
    pub fn add(&self, paths: Vec<PathBuf>) {
        self.0.change(|queue| {
            for path in paths {
                queue.last_id += 1;
                queue.jobs.push(Job {
                    shown: FileJob {
                        id: queue.last_id,
                        name: name_of(&path),
                        state: FileState::Waiting,
                    },
                    path,
                });
            }
        });
    }

    /// Takes a file out of the list, wherever it is. The one being transcribed leaves nothing behind.
    pub fn cancel(&self, id: u32) {
        self.0.change(|queue| {
            queue.jobs.retain(|job| job.shown.id != id);
            if let Some((_, piece)) = queue.in_engine.take_if(|(job, _)| *job == id) {
                piece.cancel();
            }
        });
    }

    /// Makes way for a dictation, from the moment the person starts to speak: an engine that cannot
    /// stop at once is replaced, and the new one loads meanwhile.
    pub fn follow(&self, activity: Activity) {
        let mut queue = self.0.lock();
        queue.activity = activity;
        if queue.is_dictating()
            && let Some((_, piece)) = queue.in_engine.take()
        {
            piece.cancel();
        }
        drop(queue);
        self.0.changed.notify_all();
    }

    /// Nothing is kept after this. Does not wait for the engine.
    pub fn stop(&self) {
        let mut queue = self.0.lock();
        queue.has_stopped = true;
        queue.jobs.clear();
        if let Some((_, piece)) = queue.in_engine.take() {
            piece.cancel();
        }
        drop(queue);
        self.0.changed.notify_all();
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, queue: MutexGuard<'a, Queue>) -> MutexGuard<'a, Queue> {
        self.changed
            .wait(queue)
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, edit: impl FnOnce(&mut Queue)) {
        edit(&mut self.lock());
        self.changed.notify_all();
        (self.on_changed)();
    }
}

impl Queue {
    /// None when it was cancelled.
    fn job(&mut self, id: u32) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|job| job.shown.id == id)
    }

    fn is_dictating(&self) -> bool {
        matches!(
            self.activity,
            Activity::Recording { .. } | Activity::Transcribing | Activity::Inserting
        )
    }
}

struct Worker {
    shared: Arc<Shared>,
    transcriber: Box<dyn Transcriber>,
    options: Box<dyn Fn() -> DictationOptions + Send>,
    draft: Box<dyn Fn() -> Box<dyn FileDraft> + Send>,
    on_failed: Box<dyn Fn(&AppError) + Send>,
}

impl Worker {
    fn serve(&mut self) {
        while let Some((id, name, path)) = self.next() {
            (self.shared.on_changed)();
            match self.transcribe(id, name, &path) {
                Ok(()) => tracing::info!("a file became text"),
                Err(End::Dropped) => {}
                Err(End::Failed(error)) => {
                    tracing::error!(%error, "a file did not become text");
                    (self.on_failed)(&error);
                    self.shared.change(|queue| {
                        if let Some(job) = queue.job(id) {
                            job.shown.state = FileState::Failed { error };
                        }
                    });
                }
            }
        }
    }

    /// Waits for a file. None when the app is closing.
    fn next(&self) -> Option<(u32, String, PathBuf)> {
        let mut queue = self.shared.lock();
        loop {
            if queue.has_stopped {
                return None;
            }
            let waiting = |job: &&mut Job| job.shown.state == FileState::Waiting;
            if let Some(job) = queue.jobs.iter_mut().find(waiting) {
                job.shown.state = FileState::Working { percent: 0 };
                return Some((job.shown.id, job.shown.name.clone(), job.path.clone()));
            }
            queue = self.shared.wait(queue);
        }
    }

    fn transcribe(&mut self, id: u32, name: String, path: &Path) -> Result<(), End> {
        let options = (self.options)();
        let mut stt = SttOptions {
            language: options.language.clone(),
        };
        let failed = |error: audie_media::MediaError| {
            tracing::warn!(%error, "a file could not be read");
            AppError::new(error.code())
        };
        let mut file = MediaFile::open(path, TRANSCRIPTION_RATE).map_err(failed)?;
        let mut draft = (self.draft)();
        let mut texts = Vec::new();
        let mut cutter = QuietCutter::new();
        let mut samples = 0;
        let mut sound = Vec::new();
        loop {
            // A video can go on for long with no sound in it.
            if self.shared.lock().job(id).is_none() {
                return Err(End::Dropped);
            }
            sound.clear();
            let has_more = file.read(&mut sound).map_err(failed)?;
            samples += sound.len() as u64;
            draft.push(&sound);
            cutter.push(&sound);
            while let Some(chunk) = cutter.next_chunk() {
                self.hear(id, &chunk, &mut stt, &mut texts)?;
                self.advance(id, file.progress());
            }
            if !has_more {
                break;
            }
        }
        if let Some(last) = cutter.finish() {
            self.hear(id, &last, &mut stt, &mut texts)?;
        }
        let dictated = dictated(
            &texts,
            stt.language,
            &options,
            Duration::from_secs(samples) / TRANSCRIPTION_RATE,
        );
        if dictated.text.is_blank() {
            return Err(AppError::new("file_no_speech").into());
        }
        // Held to the end, so a cancel comes either before the entry or after the file is gone.
        let mut queue = self.shared.lock();
        if queue.job(id).is_none() {
            return Err(End::Dropped);
        }
        draft.keep(name, dictated)?;
        if file.was_cut_short()
            && let Some(job) = queue.job(id)
        {
            // Without it, a text with its end missing reads as if it were whole.
            let error = AppError::new("file_cut_short");
            job.shown.state = FileState::Failed { error };
        } else {
            queue.jobs.retain(|job| job.shown.id != id);
        }
        drop(queue);
        (self.shared.on_changed)();
        Ok(())
    }

    /// Transcribes a piece, when no dictation needs the engine. The language of the first one with
    /// words is the one of the file: what a model guesses for music, or for noise, which often comes
    /// back as a lone period, would clean the text as if it were in another language.
    fn hear(
        &mut self,
        id: u32,
        chunk: &[f32],
        stt: &mut SttOptions,
        texts: &mut Vec<UserText>,
    ) -> Result<(), End> {
        if chunk.iter().all(|sample| sample.abs() < SILENCE) {
            return Ok(());
        }
        loop {
            let cancel = self.take_turn(id)?;
            let result = guarded(|| self.transcriber.transcribe(chunk, stt, &cancel));
            self.shared.lock().in_engine = None;
            match result {
                Ok(transcript) => {
                    if !transcript.text.expose().contains(char::is_alphanumeric) {
                        return Ok(());
                    }
                    if texts.is_empty() && transcript.language.is_some() {
                        stt.language = transcript.language;
                    }
                    texts.push(transcript.text);
                    return Ok(());
                }
                // For a dictation, which goes first now, or for good, which the next turn says.
                Err(SpeechError::Cancelled) if cancel.is_cancelled() => {}
                Err(error) => return Err(AppError::new(error.code()).into()),
            }
        }
    }

    /// Waits for the engine to be free of dictations.
    fn take_turn(&self, id: u32) -> Result<Cancel, End> {
        let mut queue = self.shared.lock();
        loop {
            if queue.job(id).is_none() {
                return Err(End::Dropped);
            }
            if !queue.is_dictating() {
                let cancel = Cancel::new();
                queue.in_engine = Some((id, cancel.clone()));
                return Ok(cancel);
            }
            queue = self.shared.wait(queue);
        }
    }

    fn advance(&self, id: u32, part: f32) {
        // The hundred is for the ones in the history.
        let percent = ((part * 100.0) as u8).min(99);
        self.shared.change(|queue| {
            if let Some(job) = queue.job(id) {
                job.shown.state = FileState::Working { percent };
            }
        });
    }
}

fn dictated(
    texts: &[UserText],
    language: Option<String>,
    options: &DictationOptions,
    duration: Duration,
) -> Dictated {
    let texts: Vec<&str> = texts.iter().map(UserText::expose).collect();
    let raw = UserText::new(join_transcripts(&texts));
    Dictated {
        text: cleaned(&raw, language.as_deref(), &options.cleanup),
        raw,
        language,
        duration,
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests;
