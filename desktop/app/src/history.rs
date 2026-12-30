//! The history as the window sees it, and what goes into it.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use audie_contract::{
    AppError, HistoryEntry, HistoryKeep, HistoryKind, HistoryPage, HistoryQuery, HistoryTrack,
    HistoryWord, Settings,
};
use audie_core::{Dictated, ReadText, Recording, TAPE_RATE};
use audie_history::{
    Content, Cursor, Entry, EntryId, History, HistoryError, Kind, ListQuery, NewDictation,
    NewReading, Retention, SoundDraft, SoundFile, Tape,
};
use audie_speech::TRANSCRIPTION_RATE;
use audie_timeline::HistoryTimeline;
use audie_user_text::UserText;
use jiff::Timestamp;

use crate::replay::millis;

const PAGE: u32 = 50;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

pub(crate) fn list(history: &History, query: HistoryQuery) -> Result<HistoryPage, AppError> {
    let after = match query.after {
        Some(cursor) => Some(read_cursor(&cursor).ok_or_else(|| AppError::new("history_failed"))?),
        None => None,
    };
    let query = ListQuery {
        kind: query.kind.map(|kind| match kind {
            HistoryKind::Reading => Kind::Reading,
            HistoryKind::Dictation => Kind::Dictation,
        }),
        favorites_only: query.favorites,
        search: UserText::new(query.search),
        after,
    };
    let page = history.list(&query, PAGE).map_err(|e| failed(&e))?;
    Ok(HistoryPage {
        entries: page
            .entries
            .into_iter()
            .map(|entry| HistoryEntry {
                id: entry.id.0.to_string(),
                kind: match entry.kind {
                    Kind::Reading => HistoryKind::Reading,
                    Kind::Dictation => HistoryKind::Dictation,
                },
                text: entry.preview.expose().to_owned(),
                truncated: entry.truncated,
                at: entry.at.to_string(),
                favorite: entry.favorite,
                has_audio: entry.has_audio,
                was_edited: entry.was_edited,
                file: entry.file,
            })
            .collect(),
        next: page.next.map(write_cursor),
    })
}

/// The whole text of an entry. None when it is gone.
pub(crate) fn text(history: &History, id: &str) -> Result<Option<String>, AppError> {
    let entry = history.get(read_id(id)?).map_err(|e| failed(&e))?;
    Ok(entry.map(|entry| entry.text.expose().to_owned()))
}

/// What the model heard, before the clean-up. None when it is not a dictation, or is gone.
pub(crate) fn heard(history: &History, id: &str) -> Result<Option<String>, AppError> {
    let entry = history.get(read_id(id)?).map_err(|e| failed(&e))?;
    Ok(entry.and_then(|entry| match entry.content {
        Content::Dictation { raw, .. } => Some(raw.into_exposed()),
        Content::Reading { .. } => None,
    }))
}

pub(crate) fn sound(history: &History, id: &str) -> Result<SoundFile, AppError> {
    entry_and_sound(history, id).map(|(_, sound)| sound)
}

pub(crate) fn track(history: &History, id: &str) -> Result<HistoryTrack, AppError> {
    let (entry, sound) = entry_and_sound(history, id)?;
    let duration = millis(sound.samples(), sound.rate());
    let timeline = history.timeline(entry.id).map_err(|e| failed(&e))?;
    Ok(match timeline {
        Some(timeline) => HistoryTrack {
            words: words(&timeline),
            text: timeline.display_text,
            duration,
        },
        None => HistoryTrack {
            words: Vec::new(),
            text: entry.text.into_exposed(),
            duration,
        },
    })
}

fn entry_and_sound(history: &History, id: &str) -> Result<(Entry, SoundFile), AppError> {
    let gone = || AppError::new("history_sound_gone");
    let entry = history
        .get(read_id(id)?)
        .map_err(|e| failed(&e))?
        .ok_or_else(gone)?;
    let path = entry.audio.as_deref().ok_or_else(gone)?;
    match SoundFile::open(path) {
        Ok(sound) => Ok((entry, sound)),
        // The person can delete the file by hand.
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(gone()),
        Err(error) => Err(failed(&error.into())),
    }
}

/// The words in order, with the sentence where no word is known.
fn words(timeline: &HistoryTimeline) -> Vec<HistoryWord> {
    let mut words: Vec<HistoryWord> = Vec::new();
    for chunk in &timeline.chunks {
        let spans = if chunk.words.is_empty() {
            &chunk.sentences
        } else {
            &chunk.words
        };
        for span in spans {
            // A long sentence is in every chunk that speaks a part of it.
            if words.last().is_none_or(|last| last.end <= span.text_start) {
                words.push(HistoryWord {
                    start: span.text_start,
                    end: span.text_end,
                    at: millis(chunk.start + span.start, timeline.sample_rate),
                });
            }
        }
    }
    words
}

pub(crate) fn set_favorite(history: &History, id: &str, favorite: bool) -> Result<(), AppError> {
    history
        .set_favorite(read_id(id)?, favorite)
        .map_err(|e| failed(&e))?;
    Ok(())
}

pub(crate) fn remove(history: &History, id: &str) -> Result<(), AppError> {
    history.delete(read_id(id)?).map_err(|e| failed(&e))?;
    Ok(())
}

pub(crate) fn clear(history: &History) -> Result<(), AppError> {
    history.delete_all().map_err(|e| failed(&e))
}

fn add_reading(history: &History, read: ReadText) -> Option<EntryId> {
    let added = history.add_reading(NewReading {
        at: Timestamp::now(),
        text: read.text,
        source: None,
        voice: read.voice,
        language: Some(read.language.tag().to_owned()),
        timeline: None,
        audio: None,
    });
    added
        .inspect_err(|error| tracing::error!(%error, "a reading did not get into the history"))
        .ok()
}

fn add_dictation(history: &History, dictated: Dictated) -> Option<EntryId> {
    let added = history.add_dictation(NewDictation {
        at: Timestamp::now(),
        raw: dictated.raw,
        text: dictated.text,
        language: dictated.language,
        duration: dictated.duration,
        file: None,
        audio: None,
    });
    added
        .inspect_err(|error| tracing::error!(%error, "a dictation did not get into the history"))
        .ok()
}

/// Adds what a file says, with its sound.
pub(crate) fn add_file(
    history: &History,
    name: String,
    dictated: Dictated,
    sound: Option<SoundDraft>,
) -> Result<(), AppError> {
    let audio = sound.map(SoundDraft::finish).transpose();
    let audio = audio.unwrap_or_else(|error| {
        tracing::error!(%error, "the sound of a file was not kept");
        None
    });
    let added = history.add_dictation(NewDictation {
        at: Timestamp::now(),
        raw: dictated.raw,
        text: dictated.text,
        language: dictated.language,
        duration: dictated.duration,
        file: Some(name),
        audio,
    });
    added.map(drop).map_err(|error| failed(&error))
}

struct ReadingTape(Tape);

impl audie_core::Tape for ReadingTape {
    fn push(&mut self, pcm: &[f32]) {
        self.0.push(pcm);
    }

    fn finish(self: Box<Self>, timeline: HistoryTimeline) {
        self.0.finish(Some(timeline));
    }
}

/// Adds a reading, if the person keeps them, and answers with where its sound goes, if they keep that
/// too. `changed` is called now, and again when the entry has the sound.
pub(crate) fn keep_reading(
    history: &Arc<History>,
    settings: &Settings,
    read: ReadText,
    changed: impl Fn() + Send + 'static,
) -> Option<Box<dyn audie_core::Tape>> {
    if !settings.reading.keep_history {
        return None;
    }
    let id = add_reading(history, read)?;
    changed();
    if !settings.history.keep_audio {
        return None;
    }
    let tape = start_tape(history, id, TAPE_RATE, changed)?;
    Some(Box::new(ReadingTape(tape)))
}

/// The same for a dictation, whose sound is already whole.
pub(crate) fn keep_dictation(
    history: &Arc<History>,
    settings: &Settings,
    dictated: Dictated,
    Recording(pcm): Recording,
    changed: impl Fn() + Send + 'static,
) {
    // Without its text, the sound is all there is to keep.
    let is_worth = !dictated.text.is_blank() || settings.history.keep_audio;
    if !settings.dictation.keep_history || !is_worth {
        return;
    }
    let Some(id) = add_dictation(history, dictated) else {
        return;
    };
    changed();
    if settings.history.keep_audio
        && let Some(mut tape) = start_tape(history, id, TRANSCRIPTION_RATE, changed)
    {
        tape.push_whole(pcm);
        tape.finish(None);
    }
}

fn start_tape(
    history: &Arc<History>,
    id: EntryId,
    rate: u32,
    kept: impl FnOnce() + Send + 'static,
) -> Option<Tape> {
    Tape::start(Arc::clone(history), id, rate, kept)
        .inspect_err(|error| tracing::error!(%error, "no thread to keep a sound"))
        .ok()
}

/// Deletes what is too old. Says whether anything went.
pub(crate) fn trim(history: &History, keep: HistoryKeep) -> bool {
    let retention = match keep {
        HistoryKeep::Week => Retention::For(DAY * 7),
        HistoryKeep::Month => Retention::For(DAY * 31),
        HistoryKeep::Year => Retention::For(DAY * 366),
        HistoryKeep::Forever => Retention::Everything,
    };
    let mut gone = 0;
    for kind in [Kind::Reading, Kind::Dictation] {
        match history.retain(kind, retention, Timestamp::now()) {
            Ok(count) => gone += count,
            Err(error) => tracing::error!(%error, "old entries of the history were not deleted"),
        }
    }
    gone > 0
}

fn failed(error: &HistoryError) -> AppError {
    tracing::error!(%error, "the history failed");
    AppError::new(error.code())
}

fn read_id(id: &str) -> Result<EntryId, AppError> {
    id.parse()
        .map(EntryId)
        .map_err(|_| AppError::new("history_failed"))
}

fn write_cursor(Cursor { at, id }: Cursor) -> String {
    format!("{}/{}", at, id.0)
}

fn read_cursor(cursor: &str) -> Option<Cursor> {
    let (at, id) = cursor.split_once('/')?;
    Some(Cursor {
        at: at.parse().ok()?,
        id: EntryId(id.parse().ok()?),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use audie_text::language::Lang;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(10);

    fn open() -> (tempfile::TempDir, Arc<History>) {
        let folder = tempfile::tempdir().unwrap();
        let history = Arc::new(History::open(folder.path()).unwrap());
        (folder, history)
    }

    fn told() -> (impl Fn() + Send + 'static, Receiver<()>) {
        let (tell, told) = channel();
        (move || tell.send(()).unwrap(), told)
    }

    /// Hears of the entry, and then of its sound.
    fn wait_for_sound(told: &Receiver<()>) {
        told.recv_timeout(PATIENCE).unwrap();
        told.recv_timeout(PATIENCE).unwrap();
    }

    fn newest(history: &History) -> HistoryEntry {
        list(history, HistoryQuery::default()).unwrap().entries[0].clone()
    }

    fn dictated() -> (Dictated, Recording) {
        let dictated = Dictated {
            raw: UserText::new("é bom dia"),
            text: UserText::new("Bom dia."),
            language: None,
            duration: Duration::from_secs(1),
        };
        (dictated, Recording(vec![0.1; 16_000]))
    }

    fn read(text: &str) -> ReadText {
        ReadText {
            text: UserText::new(text),
            language: Lang::PtBr,
            voice: Some("ana".to_owned()),
        }
    }

    /// `(start, end, moment)` of each span, in a chunk that starts at one second.
    fn timeline(words: &[(u32, u32, u64)], sentences: &[(u32, u32, u64)]) -> HistoryTimeline {
        let spans = |spans: &[(u32, u32, u64)], granularity: &str| -> Vec<serde_json::Value> {
            let span = |&(start, end, at): &(u32, u32, u64)| {
                serde_json::json!({
                    "text_start": start, "text_end": end, "start": at, "end": null,
                    "source": "engine", "granularity": granularity
                })
            };
            spans.iter().map(span).collect()
        };
        let chunk = |start: u64, words, sentences| {
            serde_json::json!({
                "read_id": 1, "document_id": 1, "segment": 0, "chunk": 0, "revision": 0,
                "sample_rate": TAPE_RATE, "start": start, "end": null, "text_start": 0,
                "text_end": 8, "sentences": sentences, "words": words, "fallback": null
            })
        };
        let first = chunk(24_000, spans(words, "word"), spans(sentences, "sentence"));
        // The rest of the last sentence, with no word known.
        let last = sentences.last().copied().unwrap_or_default();
        let second = chunk(
            48_000,
            Vec::new(),
            spans(&[(last.0, last.1, 0), (20, 30, 2_400)], "sentence"),
        );
        HistoryTimeline {
            version: audie_timeline::HISTORY_TIMELINE_VERSION,
            display_text: "Bom dia.".to_owned(),
            sample_rate: TAPE_RATE,
            chunks: serde_json::from_value(vec![first, second].into()).unwrap(),
        }
    }

    #[test]
    fn a_reading_that_was_kept_can_be_followed_word_by_word() {
        let (_folder, history) = open();
        let (tell, told) = told();
        let mut tape =
            keep_reading(&history, &Settings::default(), read("Bom dia."), tell).unwrap();
        tape.push(&vec![0.1; 72_000]);
        tape.finish(timeline(&[(0, 3, 0), (4, 8, 12_000)], &[(0, 8, 0)]));
        wait_for_sound(&told);
        let id = newest(&history).id;
        let track = track(&history, &id).unwrap();
        assert_eq!((track.text.as_str(), track.duration), ("Bom dia.", 3_000));
        let words: Vec<_> = track.words.iter().map(|w| (w.start, w.end, w.at)).collect();
        // The sentence that was already told by its words does not come again.
        assert_eq!(words, [(0, 3, 1_000), (4, 8, 1_500), (20, 30, 2_100)]);
        let voice = history.get(read_id(&id).unwrap()).unwrap().unwrap().content;
        assert!(matches!(voice, Content::Reading { voice: Some(voice), .. } if voice == "ana"));
    }

    #[test]
    fn a_dictation_keeps_its_recording_and_what_was_heard() {
        let (_folder, history) = open();
        let (tell, told) = told();
        let (text, recording) = dictated();
        keep_dictation(&history, &Settings::default(), text, recording, tell);
        wait_for_sound(&told);
        let entry = newest(&history);
        assert!(entry.has_audio && entry.was_edited);
        let track = track(&history, &entry.id).unwrap();
        assert_eq!((track.text.as_str(), track.duration), ("Bom dia.", 1_000));
        let heard = heard(&history, &entry.id).unwrap();
        assert_eq!(heard.as_deref(), Some("é bom dia"));
    }

    #[test]
    fn a_dictation_that_became_no_text_is_kept_only_with_its_sound() {
        let (_folder, history) = open();
        let (tell, told) = told();
        let mut settings = Settings::default();
        let failed = || {
            let (mut dictated, recording) = dictated();
            dictated.raw = UserText::new("");
            dictated.text = UserText::new("");
            (dictated, recording)
        };
        settings.history.keep_audio = false;
        let (text, recording) = failed();
        keep_dictation(&history, &settings, text, recording, || {});
        let kept = list(&history, HistoryQuery::default()).unwrap().entries;
        assert!(kept.is_empty());

        settings.history.keep_audio = true;
        let (text, recording) = failed();
        keep_dictation(&history, &settings, text, recording, tell);
        wait_for_sound(&told);
        let entry = newest(&history);
        assert!(entry.has_audio && entry.text.is_empty() && !entry.was_edited);
    }

    #[test]
    fn only_what_the_person_keeps_is_kept() {
        let (folder, history) = open();
        let mut settings = Settings::default();
        settings.history.keep_audio = false;
        let keep = |settings: &Settings| {
            let (text, recording) = dictated();
            keep_dictation(&history, settings, text, recording, || {});
            let tape = keep_reading(&history, settings, read("Bom dia."), || {});
            assert!(tape.is_none());
            list(&history, HistoryQuery::default())
                .unwrap()
                .entries
                .len()
        };
        assert_eq!(keep(&settings), 2);
        settings.history.keep_audio = true;
        settings.reading.keep_history = false;
        settings.dictation.keep_history = false;
        assert_eq!(keep(&settings), 2);
        // A thread that writes a sound makes its file at once.
        std::thread::sleep(Duration::from_millis(100));
        let files = std::fs::read_dir(folder.path().join("history-audio")).unwrap();
        assert_eq!(files.count(), 0);
    }

    #[test]
    fn a_sound_the_person_deleted_by_hand_says_so() {
        let (folder, history) = open();
        let (tell, told) = told();
        let mut tape =
            keep_reading(&history, &Settings::default(), read("Bom dia."), tell).unwrap();
        tape.push(&[0.1; 100]);
        tape.finish(timeline(&[], &[]));
        wait_for_sound(&told);
        let id = newest(&history).id;
        std::fs::remove_dir_all(folder.path().join("history-audio")).unwrap();
        let error = track(&history, &id).unwrap_err();
        assert_eq!(error.code, "history_sound_gone");
    }

    #[test]
    fn the_favorites_can_be_listed_alone() {
        let (_folder, history) = open();
        let favorite = add_reading(&history, read("um")).unwrap();
        add_reading(&history, read("dois")).unwrap();
        history.set_favorite(favorite, true).unwrap();
        let query = HistoryQuery {
            favorites: true,
            ..HistoryQuery::default()
        };
        let page = list(&history, query).unwrap();
        let texts: Vec<_> = page.entries.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(texts, ["um"]);
    }

    #[test]
    fn a_cursor_comes_back_as_it_went() {
        let cursor = Cursor {
            at: Timestamp::from_millisecond(1_798_000_000_123).unwrap_or_default(),
            id: EntryId(42),
        };
        assert_eq!(read_cursor(&write_cursor(cursor)), Some(cursor));
        assert_eq!(read_cursor("nonsense"), None);
    }
}
