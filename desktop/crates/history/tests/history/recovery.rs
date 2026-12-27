use std::fs;

use audie_history::{NewReading, Origin};
use rusqlite::Connection;

use crate::support::{Fixture, reading, texts};

const DATABASE: &str = "history.sqlite3";

fn with_a_reading() -> Fixture {
    let fixture = Fixture::new();
    let new = NewReading {
        audio: Some(fixture.audio_with(b"sound")),
        ..reading(0, "um")
    };
    fixture.history.add_reading(new).unwrap();
    fixture
}

#[test]
fn a_restart_finds_what_was_saved() {
    let fixture = with_a_reading();
    assert_eq!(fixture.history.origin(), Origin::New);
    let fixture = fixture.restart();
    assert_eq!(fixture.history.origin(), Origin::File);
    assert_eq!(texts(&fixture.history), ["um"]);
    assert_eq!(fixture.audio_files().len(), 1);
}

#[test]
fn the_files_a_crash_left_are_deleted_on_the_next_start() {
    let fixture = with_a_reading();
    let kept = fixture.audio_files();
    let fixture = fixture.restart_after(|folder| {
        fs::write(folder.join("history-audio/left.wav"), b"half").unwrap();
    });
    assert_eq!(fixture.audio_files(), kept);
}

#[test]
fn a_damaged_history_is_set_aside_with_its_files() {
    let fixture = with_a_reading().restart_after(|folder| {
        fs::write(folder.join(DATABASE), vec![7; 8192]).unwrap();
    });
    assert_eq!(fixture.history.origin(), Origin::Reset);
    assert!(texts(&fixture.history).is_empty());
    fixture.history.add_reading(reading(1, "dois")).unwrap();

    let aside = fixture.path().join("history-damaged");
    assert_eq!(fs::read(aside.join(DATABASE)).unwrap(), vec![7; 8192]);
    assert_eq!(
        fs::read_dir(aside.join("history-audio")).unwrap().count(),
        1
    );

    // It can happen twice.
    let fixture = fixture.restart_after(|folder| {
        fs::write(
            folder.join(DATABASE),
            b"not a database, and longer than a header",
        )
        .unwrap();
    });
    assert_eq!(fixture.history.origin(), Origin::Reset);
}

#[test]
fn a_history_from_a_newer_version_still_opens() {
    let fixture = with_a_reading().restart_after(|folder| {
        let newer = Connection::open(folder.join(DATABASE)).unwrap();
        newer
            .execute_batch(
                "ALTER TABLE entry ADD COLUMN added_later TEXT; PRAGMA user_version = 9;",
            )
            .unwrap();
    });
    fixture.history.add_reading(reading(1, "dois")).unwrap();
    assert_eq!(texts(&fixture.history), ["dois", "um"]);
}

#[test]
fn a_timeline_from_a_newer_version_is_no_timeline() {
    let fixture = with_a_reading().restart_after(|folder| {
        let newer = Connection::open(folder.join(DATABASE)).unwrap();
        newer
            .execute_batch(r#"INSERT INTO timeline VALUES (1, '{"version":2,"tracks":[]}');"#)
            .unwrap();
    });
    let id = fixture
        .history
        .list(&Default::default(), 1)
        .unwrap()
        .entries[0]
        .id;
    assert_eq!(fixture.history.timeline(id).unwrap(), None);
}
