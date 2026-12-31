//! What the machine is told.

use std::time::Duration;

use crate::RunId;

/// How the dictation key ends a recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activation {
    /// Records while the key is down.
    PushToTalk,
    /// One press starts, the next one ends.
    Toggle,
    /// A press held for at least `threshold` is push to talk, a shorter one is toggle.
    HoldOrToggle { threshold: Duration },
}

/// The shortcuts of the app, whatever key is bound to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Dictate,
    /// Reads the selection, or stops the reading in course.
    Read,
    /// Reads what is written in a part of the screen, which the person chooses, or stops the reading
    /// in course.
    ReadScreen,
    /// Pauses or resumes the reading in course.
    Pause,
    /// Escape: cancels whatever is active.
    Cancel,
}

/// Who pressed a shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A key, which repeats while held and sends an [`Event::Released`].
    Key,
    /// A button of the app, a command line or a signal. Each one is deliberate, and none has a
    /// release.
    External,
}

/// A permission the system took back while the app was running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    Microphone,
    /// The app no longer sees its shortcuts, so a release or the next press may never arrive. Not
    /// the same as accessibility: some shortcuts work without it.
    Shortcuts,
}

/// An audio device that went away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Microphone,
    Speaker,
}

/// Something that happened. Results carry the run they belong to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Pressed {
        shortcut: Shortcut,
        source: Source,
    },
    /// The key of a shortcut went up.
    Released(Shortcut),
    /// The instant given by [`Session::due`](crate::Session::due) arrived.
    Tick,

    /// The microphone is open and capturing.
    RecordingStarted(RunId),
    /// The microphone did not open, or broke. It is closed when this is sent.
    RecordingFailed(RunId),
    /// The recording has all the sound it can keep.
    RecordingFull,
    /// Nothing but silence comes from the open microphone.
    MicrophoneSilent,
    TranscriptReady(RunId),
    /// The transcription worked and there was no speech in it.
    TranscriptEmpty(RunId),
    TranscriptFailed(RunId),
    TextInserted(RunId),
    InsertFailed(RunId),

    /// The person chose the part of the screen to read.
    ScreenChosen(RunId),
    /// The first sound of a reading is out.
    SpeechStarted(RunId),
    /// Also when the person gave up choosing a part of the screen.
    SpeechFinished(RunId),
    /// The reading ended on an error, including having nothing to read.
    SpeechFailed(RunId),

    /// Dictation was switched on, or its activation changed. A recording in course goes on.
    DictationOn(Activation),
    DictationOff,
    PermissionLost(Permission),
    DeviceLost(Device),
    Quitting,
}
