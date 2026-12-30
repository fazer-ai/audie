use std::fs;
use std::time::Duration;

use audie_history::{
    Content, Entry, EntryId, ListQuery, NewDictation, NewReading, SoundDraft, SoundFile,
};
use audie_timeline::{HISTORY_TIMELINE_VERSION, HistoryTimeline};
use audie_user_text::UserText;

use crate::support::{Fixture, at, dictation, reading, texts};

fn timeline() -> HistoryTimeline {
    HistoryTimeline {
        version: HISTORY_TIMELINE_VERSION,
        display_text: "Bom dia.".into(),
        sample_rate: 24_000,
        chunks: Vec::new(),
    }
}

#[test]
fn a_reading_comes_back_whole_after_a_restart() {
    let fixture = Fixture::new();
    let id = fixture
        .history
        .add_reading(NewReading {
            source: Some("com.example.editor".into()),
            voice: Some("pf_dora".into()),
            language: Some("pt-BR".into()),
            timeline: Some(timeline()),
            audio: Some(fixture.audio_with(b"sound")),
            ..reading(5, "Bom dia.")
        })
        .unwrap();

    let fixture = fixture.restart();
    let entry = fixture.history.get(id).unwrap().unwrap();
    assert_eq!(fs::read(entry.audio.as_ref().unwrap()).unwrap(), b"sound");
    assert_eq!(
        entry,
        Entry {
            id,
            at: at(5),
            favorite: false,
            text: UserText::new("Bom dia."),
            language: Some("pt-BR".into()),
            audio: entry.audio.clone(),
            content: Content::Reading {
                source: Some("com.example.editor".into()),
                voice: Some("pf_dora".into()),
            },
        }
    );
    assert_eq!(fixture.history.timeline(id).unwrap(), Some(timeline()));
}

#[test]
fn a_dictation_keeps_what_was_heard_and_what_was_written() {
    let fixture = Fixture::new();
    let id = fixture
        .history
        .add_dictation(NewDictation {
            raw: UserText::new("é tipo bom dia"),
            language: Some("pt".into()),
            duration: Duration::from_millis(1_250),
            audio: Some(fixture.audio_with(b"voice")),
            ..dictation(1, "Bom dia.")
        })
        .unwrap();

    let entry = fixture.history.get(id).unwrap().unwrap();
    assert_eq!(entry.text.expose(), "Bom dia.");
    assert_eq!(entry.language.as_deref(), Some("pt"));
    assert_eq!(fs::read(entry.audio.unwrap()).unwrap(), b"voice");
    assert_eq!(
        entry.content,
        Content::Dictation {
            raw: UserText::new("é tipo bom dia"),
            duration: Duration::from_millis(1_250),
            file: None,
        }
    );
    assert_eq!(fixture.history.timeline(id).unwrap(), None);
}

#[test]
fn deleting_an_entry_deletes_its_file_and_only_its_file() {
    let fixture = Fixture::new();
    let mut ids = Vec::new();
    for text in ["um", "dois"] {
        let audio = Some(fixture.audio_with(text.as_bytes()));
        let new = NewReading {
            audio,
            timeline: Some(timeline()),
            ..reading(0, text)
        };
        ids.push(fixture.history.add_reading(new).unwrap());
    }

    assert!(fixture.history.delete(ids[0]).unwrap());
    assert!(!fixture.history.delete(ids[0]).unwrap());

    assert_eq!(fixture.history.get(ids[0]).unwrap(), None);
    assert_eq!(fixture.history.timeline(ids[0]).unwrap(), None);
    let left = fixture.history.get(ids[1]).unwrap().unwrap();
    assert_eq!(fixture.audio_files(), [left.audio.unwrap()]);
}

#[test]
fn an_entry_whose_file_is_already_gone_can_be_deleted() {
    let fixture = Fixture::new();
    let new = NewReading {
        audio: Some(fixture.audio_with(b"sound")),
        ..reading(0, "um")
    };
    let id = fixture.history.add_reading(new).unwrap();
    fs::remove_file(&fixture.audio_files()[0]).unwrap();
    assert!(fixture.history.delete(id).unwrap());
}

#[test]
fn an_audio_file_no_entry_took_is_deleted() {
    let fixture = Fixture::new();
    let file = fixture.audio_with(b"sound");
    assert_eq!(fixture.audio_files(), [file.path()]);
    drop(file);
    assert!(fixture.audio_files().is_empty());
}

#[test]
fn a_favorite_is_set_and_unset() {
    let fixture = Fixture::new();
    let id = fixture.history.add_reading(reading(0, "um")).unwrap();
    for favorite in [true, false] {
        assert!(fixture.history.set_favorite(id, favorite).unwrap());
        assert_eq!(fixture.history.get(id).unwrap().unwrap().favorite, favorite);
    }
    assert!(!fixture.history.set_favorite(EntryId(99), true).unwrap());
}

#[test]
fn delete_all_leaves_nothing_behind() {
    let fixture = Fixture::new();
    let new = NewReading {
        audio: Some(fixture.audio_with(b"sound")),
        timeline: Some(timeline()),
        ..reading(0, "segredo")
    };
    let favorite = fixture.history.add_reading(new).unwrap();
    fixture.history.set_favorite(favorite, true).unwrap();
    fixture
        .history
        .add_dictation(dictation(1, "outro segredo"))
        .unwrap();
    let damaged = fixture.path().join("history-damaged");
    fs::create_dir(&damaged).unwrap();
    fs::write(damaged.join("history.sqlite3"), b"segredo").unwrap();

    fixture.history.delete_all().unwrap();

    assert!(texts(&fixture.history).is_empty());
    assert!(fixture.audio_files().is_empty());
    assert!(!damaged.exists());
    assert!(!fixture.holds("segredo"));

    // The history goes on, and still erases what it deletes.
    let id = fixture.history.add_reading(reading(2, "novidade")).unwrap();
    assert!(fixture.holds("novidade"));
    fixture.history.delete(id).unwrap();
    assert!(!fixture.holds("novidade"));
}

/// Looks for the text in the bytes of the files, the index and the write-ahead log included.
#[test]
fn a_deleted_text_is_gone_from_the_disk() {
    let fixture = Fixture::new();
    let id = fixture
        .history
        .add_reading(reading(0, "minha senhasecreta de teste"))
        .unwrap();
    for n in 1..50 {
        let text = format!("texto comum {n}");
        fixture.history.add_reading(reading(n, &text)).unwrap();
    }
    assert!(fixture.holds("senhasecreta"));

    fixture.history.delete(id).unwrap();

    assert!(!fixture.holds("senhasecreta"));
    assert!(fixture.holds("texto comum 49"));
}

#[test]
fn nothing_prints_the_text() {
    let fixture = Fixture::new();
    let new = dictation(0, "minha senha");
    let mut shown = format!("{new:?} {:?}", reading(0, "minha senha"));
    let id = fixture.history.add_dictation(new).unwrap();
    let entry = fixture.history.get(id).unwrap();
    let page = fixture.history.list(&Default::default(), 10).unwrap();
    shown.push_str(&format!("{entry:?} {page:?}"));
    assert!(!shown.contains("senha"), "{shown}");
}

#[test]
fn what_a_file_says_has_its_name_and_a_reading_keeps_its_app_to_itself() {
    let fixture = Fixture::new();
    let mut sound = SoundDraft::start(&fixture.history, 16_000).unwrap();
    sound.push(&[0.1; 8_000]).unwrap();
    let id = fixture
        .history
        .add_dictation(NewDictation {
            file: Some("aula.mp4".into()),
            audio: Some(sound.finish().unwrap()),
            ..dictation(2, "Bom dia.")
        })
        .unwrap();
    fixture
        .history
        .add_reading(NewReading {
            source: Some("com.apple.Safari".into()),
            ..reading(1, "Bom dia.")
        })
        .unwrap();

    let page = fixture.history.list(&ListQuery::default(), 9).unwrap();
    let files: Vec<_> = page.entries.iter().map(|e| e.file.as_deref()).collect();
    assert_eq!(files, [Some("aula.mp4"), None]);
    let audio = fixture.history.get(id).unwrap().unwrap().audio.unwrap();
    assert_eq!(SoundFile::open(&audio).unwrap().samples(), 8_000);
}

#[test]
fn a_sound_given_up_leaves_no_file() {
    let fixture = Fixture::new();
    let mut sound = SoundDraft::start(&fixture.history, 16_000).unwrap();
    sound.push(&[0.1; 8_000]).unwrap();
    assert_eq!(fixture.audio_files().len(), 1);
    drop(sound);
    assert!(fixture.audio_files().is_empty());
}
