use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use audie_history::{EntryId, History, Kind, ListQuery, Retention, SoundFile, Tape};
use audie_timeline::{HISTORY_TIMELINE_VERSION, HistoryTimeline};
use tempfile::TempDir;

use crate::support::{at, dictation, reading};

const RATE: u32 = 24_000;
const PATIENCE: Duration = Duration::from_secs(10);

fn open() -> (TempDir, Arc<History>) {
    let folder = tempfile::tempdir().unwrap();
    let history = Arc::new(History::open(folder.path()).unwrap());
    (folder, history)
}

/// The receiver hears when the entry has the sound, and closes when the tape is over.
fn tape(history: &Arc<History>, id: EntryId) -> (Tape, Receiver<()>) {
    let (tell, kept) = channel();
    let tape = Tape::start(Arc::clone(history), id, RATE, move || {
        tell.send(()).unwrap()
    });
    (tape.unwrap(), kept)
}

fn files(folder: &TempDir) -> usize {
    let folder = folder.path().join("history-audio");
    std::fs::read_dir(folder).unwrap().count()
}

fn timeline() -> HistoryTimeline {
    let chunk = |start: u64| {
        serde_json::json!({
            "read_id": 1, "document_id": 1, "segment": 0, "chunk": 0, "revision": 0,
            "sample_rate": RATE, "start": start, "end": start + 1_000,
            "text_start": 0, "text_end": 3, "sentences": [], "words": [], "fallback": null
        })
    };
    HistoryTimeline {
        version: HISTORY_TIMELINE_VERSION,
        display_text: "Bom dia.".into(),
        sample_rate: RATE,
        chunks: serde_json::from_value([chunk(0), chunk(5_000)].into()).unwrap(),
    }
}

#[test]
fn a_reading_gets_its_sound_when_it_is_over_and_the_times_end_with_it() {
    let (_folder, history) = open();
    let id = history.add_reading(reading(0, "Bom dia.")).unwrap();
    let (mut tape, kept) = tape(&history, id);
    tape.push(&[0.5; 700]);
    tape.push(&[0.5; 800]);
    let has_audio = || history.list(&ListQuery::default(), 1).unwrap().entries[0].has_audio;
    assert!(!has_audio());
    tape.finish(Some(timeline()));
    kept.recv_timeout(PATIENCE).unwrap();
    assert!(has_audio());
    let path = history.get(id).unwrap().unwrap().audio.unwrap();
    let sound = SoundFile::open(&path).unwrap();
    assert_eq!((sound.rate(), sound.samples()), (RATE, 1_500));
    // The second part would start at sample 5000.
    assert_eq!(history.timeline(id).unwrap().unwrap().chunks.len(), 1);
}

#[test]
fn an_entry_deleted_while_it_was_read_does_not_come_back_and_leaves_no_file() {
    let (folder, history) = open();
    let id = history.add_reading(reading(0, "Bom dia.")).unwrap();
    let (mut tape, kept) = tape(&history, id);
    tape.push(&[0.5; 700]);
    history.delete_all().unwrap();
    tape.finish(Some(timeline()));
    assert!(kept.recv_timeout(PATIENCE).is_err());
    assert_eq!(files(&folder), 0);
}

#[test]
fn a_tape_with_nothing_on_it_or_never_finished_leaves_nothing() {
    let (folder, history) = open();
    let id = history.add_dictation(dictation(0, "Bom dia.")).unwrap();
    let (empty, kept) = tape(&history, id);
    empty.finish(None);
    assert!(kept.recv_timeout(PATIENCE).is_err());
    let (mut dropped, kept) = tape(&history, id);
    dropped.push(&[0.5; 700]);
    drop(dropped);
    assert!(kept.recv_timeout(PATIENCE).is_err());
    assert_eq!(files(&folder), 0);
    assert_eq!(history.get(id).unwrap().unwrap().audio, None);
}

#[test]
fn a_disk_that_stops_ends_the_sound_there_and_does_not_fill_the_memory() {
    let (_folder, history) = open();
    let id = history.add_reading(reading(0, "Bom dia.")).unwrap();
    let (mut tape, kept) = tape(&history, id);
    // One push over the limit is refused whether or not the disk is fast, and so is what follows it.
    tape.push(&[0.5; 700]);
    tape.push(&vec![0.5; 1_000_001]);
    tape.push(&[0.5; 700]);
    tape.finish(None);
    kept.recv_timeout(PATIENCE).unwrap();
    let path = history.get(id).unwrap().unwrap().audio.unwrap();
    assert_eq!(SoundFile::open(&path).unwrap().samples(), 700);
}

#[test]
fn the_sound_goes_with_its_entry() {
    let (folder, history) = open();
    let ids: Vec<_> = (0..3)
        .map(|n| {
            let id = history.add_dictation(dictation(n * 100, "ditado")).unwrap();
            let (mut tape, kept) = tape(&history, id);
            tape.push_whole(vec![0.5; 100]);
            tape.finish(None);
            kept.recv_timeout(PATIENCE).unwrap();
            id
        })
        .collect();
    assert_eq!(files(&folder), 3);
    history.delete(ids[1]).unwrap();
    assert_eq!(files(&folder), 2);
    let age = Retention::For(Duration::from_secs(50));
    history.retain(Kind::Dictation, age, at(210)).unwrap();
    assert_eq!(files(&folder), 1);
    history.delete_all().unwrap();
    assert_eq!(files(&folder), 0);
}
