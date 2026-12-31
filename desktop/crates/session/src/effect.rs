//! What the machine asks for.

/// Identifies one dictation or one reading, from its start effect to its last result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RunId(u64);

impl RunId {
    /// The number, for a log line or a map key outside Rust.
    #[must_use]
    pub fn get(self) -> u64 {
        self.0
    }
}

/// Hands out run ids. Dictation and reading share it, so an id never means two things.
#[derive(Debug, Default)]
pub(crate) struct Runs(u64);

impl Runs {
    pub(crate) fn next(&mut self) -> RunId {
        self.0 = self.0.wrapping_add(1);
        RunId(self.0)
    }
}

/// Something the caller has to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Dictation(DictationEffect),
    Reading(ReadingEffect),
    Notify(Notice),
}

/// Work of the dictation side, never produced while dictation is off. The answer to switching it
/// off or quitting may still release the microphone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DictationEffect {
    /// Open the microphone. Answer with `RecordingStarted` or `RecordingFailed`.
    StartRecording(RunId),
    /// Close the microphone and keep the audio.
    StopRecording(RunId),
    /// Close the microphone, or give up opening it, and throw the audio away.
    DiscardRecording(RunId),
    /// Transcribe the audio kept. Answer with one of the `Transcript` events.
    Transcribe(RunId),
    /// Give up on the transcription. No answer is needed.
    CancelTranscription(RunId),
    /// Insert the transcript in the app in focus. Answer with `TextInserted` or `InsertFailed`.
    InsertText(RunId),
}

/// Work of the reading side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadingEffect {
    /// Take the selection and read it. Answer with `SpeechStarted` and then `SpeechFinished`, or
    /// with `SpeechFailed`.
    StartReading(RunId),
    /// Let the person choose a part of the screen, answer with `ScreenChosen`, and read what is
    /// written there. The rest is as in `StartReading`.
    StartReadingScreen(RunId),
    PauseReading(RunId),
    ResumeReading(RunId),
    /// Stop the sound, or give up starting it. No answer is needed.
    StopReading(RunId),
}

/// Something the user should know. The UI has the sentence, and the caller has the details of a
/// failure, by its run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// Dictation was asked for and it is switched off.
    DictationOff,
    /// Reading was asked for in the middle of a dictation, which goes on.
    ReadingWhileDictating,
    RecordingFailed(RunId),
    /// There was no speech in the recording.
    NothingHeard(RunId),
    TranscriptionFailed(RunId),
    InsertFailed(RunId),
    SpeechFailed(RunId),
    /// The microphone went away. What was captured is transcribed.
    MicrophoneLost(RunId),
    /// The recording reached its longest. What was captured is transcribed.
    RecordingFull(RunId),
    /// The recording goes on, and there is no sound in it.
    MicrophoneSilent(RunId),
    /// The microphone permission was taken back.
    MicrophoneNotAllowed(RunId),
    /// The app no longer sees its shortcuts, so it ended the recording.
    ShortcutsLost(RunId),
    /// The speaker went away, and the reading is paused.
    SpeakerLost(RunId),
}

impl Notice {
    /// The stable code the UI looks the sentence up by.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::DictationOff => "dictation_off",
            Self::ReadingWhileDictating => "reading_while_dictating",
            Self::RecordingFailed(_) => "recording_failed",
            Self::NothingHeard(_) => "nothing_heard",
            Self::TranscriptionFailed(_) => "transcription_failed",
            Self::InsertFailed(_) => "insert_failed",
            Self::SpeechFailed(_) => "speech_failed",
            Self::MicrophoneLost(_) => "microphone_lost",
            Self::RecordingFull(_) => "recording_full",
            Self::MicrophoneSilent(_) => "microphone_silent",
            Self::MicrophoneNotAllowed(_) => "microphone_not_allowed",
            Self::ShortcutsLost(_) => "shortcuts_lost",
            Self::SpeakerLost(_) => "speaker_lost",
        }
    }
}

impl From<DictationEffect> for Effect {
    fn from(effect: DictationEffect) -> Self {
        Self::Dictation(effect)
    }
}

impl From<ReadingEffect> for Effect {
    fn from(effect: ReadingEffect) -> Self {
        Self::Reading(effect)
    }
}

impl From<Notice> for Effect {
    fn from(notice: Notice) -> Self {
        Self::Notify(notice)
    }
}
