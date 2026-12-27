use std::time::Duration;

use audie_history::{Kind, NewReading, Retention};

use crate::support::{Fixture, at, dictation, reading, texts};

fn five_readings_and_an_old_dictation() -> Fixture {
    let fixture = Fixture::new();
    fixture
        .history
        .add_dictation(dictation(0, "ditado"))
        .unwrap();
    for n in 1..=5 {
        let new = NewReading {
            audio: Some(fixture.audio_with(b"sound")),
            ..reading(n * 10, &n.to_string())
        };
        let id = fixture.history.add_reading(new).unwrap();
        // The oldest reading is a favorite.
        fixture.history.set_favorite(id, n == 1).unwrap();
    }
    fixture
}

#[test]
fn the_newest_stay_by_count_and_a_favorite_does_not_take_a_place() {
    let fixture = five_readings_and_an_old_dictation();
    let gone = fixture
        .history
        .retain(Kind::Reading, Retention::Newest(2), at(50))
        .unwrap();
    assert_eq!(gone, 2);
    assert_eq!(texts(&fixture.history), ["5", "4", "1", "ditado"]);
    assert_eq!(fixture.audio_files().len(), 3);
}

#[test]
fn what_is_too_old_goes_by_age() {
    let fixture = five_readings_and_an_old_dictation();
    let age = Retention::For(Duration::from_secs(20));
    let gone = fixture.history.retain(Kind::Reading, age, at(60)).unwrap();
    // The one that is exactly that old stays.
    assert_eq!(gone, 2);
    assert_eq!(texts(&fixture.history), ["5", "4", "1", "ditado"]);
}

#[test]
fn each_kind_is_kept_apart() {
    let fixture = five_readings_and_an_old_dictation();
    let gone = fixture
        .history
        .retain(Kind::Dictation, Retention::Newest(0), at(50))
        .unwrap();
    assert_eq!(gone, 1);
    assert_eq!(texts(&fixture.history), ["5", "4", "3", "2", "1"]);
}

#[test]
fn nothing_goes_when_everything_is_kept() {
    let fixture = five_readings_and_an_old_dictation();
    for retention in [Retention::Everything, Retention::For(Duration::MAX)] {
        let gone = fixture
            .history
            .retain(Kind::Reading, retention, at(i64::from(u32::MAX)));
        assert_eq!(gone.unwrap(), 0);
    }
    assert_eq!(texts(&fixture.history).len(), 6);
}
