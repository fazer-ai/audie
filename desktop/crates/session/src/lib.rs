//! The state machine of the app's shortcuts: one owner for the audio session.
//!
//! Dictation and reading share the microphone, the speaker and the user's attention, so one machine
//! decides both. It is pure: [`Session::handle`] takes an [`Event`] and the instant it happened, and
//! returns the [`Effect`]s to run. It has no thread, timer, clock or I/O.
//!
//! # Contract with the caller
//!
//! - Events are handled one at a time, and effects run in the order returned. A result is reported
//!   with the [`RunId`] that came in the effect.
//! - An effect may be about work that has just ended by itself, such as stopping a microphone that
//!   broke. That is a no-op, not an error.
//! - The instant is when the key or the result happened, not when it was dequeued. Opening the
//!   microphone can take hundreds of milliseconds, and a tap queued behind it is still a tap.
//! - After each call, [`Session::due`] says when to come back with [`Event::Tick`] if nothing else
//!   happens before. A late or an extra tick is harmless.
//! - Text and audio never enter the machine. The caller keeps them by [`RunId`].
//! - [`Session::status`] is what the UI shows. Comparing it before and after a call tells what
//!   changed, such as a recording that just became locked.
//!
//! # State table
//!
//! "Finish" is `StopRecording` then `Transcribe`. A cell with only a state has no effect, and `-`
//! means the event is ignored. Every event about a run that is not the current one is ignored.
//!
//! | Event | Idle | Reading | Recording | Transcribing or inserting |
//! | --- | --- | --- | --- | --- |
//! | dictate pressed | `StartRecording`, to recording | `StopReading`, `StartRecording`, to recording | finish, to transcribing | remembered, see below |
//! | dictate released | - | - | see "How a recording ends" | same rule, on the remembered press |
//! | read pressed | `StartReading`, to reading | `StopReading`, to idle | notice `ReadingWhileDictating` | notice `ReadingWhileDictating` |
//! | read screen pressed | `StartReadingScreen`, to reading | `StopReading`, to idle | notice `ReadingWhileDictating` | notice `ReadingWhileDictating` |
//! | pause pressed | - | `PauseReading` or `ResumeReading`, once speech started | - | - |
//! | cancel pressed | - | `StopReading`, to idle | `DiscardRecording`, to idle | `CancelTranscription` if transcribing, to idle |
//! | recording started | - | - | microphone is open | - |
//! | recording failed | - | - | notice, to idle | `CancelTranscription` if transcribing, notice, next |
//! | transcript ready | - | - | - | `InsertText`, to inserting |
//! | transcript empty or failed | - | - | - | notice, next |
//! | text inserted, insertion failed | - | - | - | next, with a notice if it failed |
//! | screen chosen | - | the text is being prepared | - | - |
//! | speech started | - | can be paused | - | - |
//! | speech finished or failed | - | to idle, with a notice if it failed | - | - |
//! | dictation switched off | off | off, reading goes on | `DiscardRecording`, off | `CancelTranscription` if transcribing, off |
//! | microphone permission lost | - | - | `DiscardRecording`, notice, to idle | a remembered press is dropped with a notice |
//! | shortcuts permission lost | - | - | finish, notice | a remembered press is dropped with a notice |
//! | microphone lost | - | - | finish, notice. If it never opened: `DiscardRecording`, notice, to idle | - |
//! | speaker lost | - | `PauseReading`, notice, if speaking | - | - |
//! | quitting | closed | `StopReading`, closed | `DiscardRecording`, closed | `CancelTranscription` if transcribing, closed |
//!
//! "Next" is idle, or a new recording if a press was remembered. With dictation off only the idle
//! and reading columns exist, and a dictate press gives the notice `DictationOff`. Closed ignores
//! everything.
//!
//! Reading stopped by dictation does not come back by itself. Insertion cannot be undone, so
//! cancelling it only drops the remembered press.
//!
//! # How a recording ends
//!
//! It begins when the key goes down, in every [`Activation`]. A release counts after
//! [`RELEASE_GRACE`] without a new press, and the hold is measured between the two real edges.
//!
//! | Activation | Release after a short press | Release after a long press | Next press |
//! | --- | --- | --- | --- |
//! | push to talk | finish | finish | - |
//! | toggle | - | - | finish |
//! | hold or toggle | recording is locked | finish | finish, if locked |
//!
//! A press with no key behind it ([`Source::External`]) always toggles.
//!
//! # A press during transcription
//!
//! It is remembered, not dropped, and the recording starts when the text is in place.
//! Dropping it would leave a toggle out of step: the next press would start a recording that the
//! user meant to stop. A second press forgets it. A key held and released before that moment is forgotten
//! too, because the user is no longer talking, while a tap in hold or toggle stays remembered.
//!
//! # Key auto-repeat
//!
//! A held key repeats as presses (macOS, Windows) or as release and press pairs (X11). Both are
//! ignored for every shortcut except cancel, which is harmless to repeat. If the system loses a
//! release, presses are believed again after [`LOST_RELEASE`].
//!
//! # Dictation off
//!
//! With dictation off the machine holds only the reading half, whose result type has no way to
//! express a [`DictationEffect`]. Nothing has to remember to check a flag.

mod dictation;
mod effect;
mod event;
mod keys;
mod reading;
mod session;
mod take;

pub use effect::{DictationEffect, Effect, Notice, ReadingEffect, RunId};
pub use event::{Activation, Device, Event, Permission, Shortcut, Source};
pub use keys::{LOST_RELEASE, RELEASE_GRACE};
pub use session::{Session, Status};
