//! Whether the schema holds 100 thousand entries.

use std::time::{Duration, Instant};

use audie_history::{Kind, ListQuery, Retention};
use audie_user_text::UserText;
use rusqlite::Connection;

use crate::support::{Fixture, at};

const ENTRIES: i64 = 100_000;

/// Fills the database with SQL, because one transaction per entry is what the app does in months.
fn full() -> Fixture {
    Fixture::new().restart_after(|folder| {
        let database = Connection::open(folder.join("history.sqlite3")).unwrap();
        database
            .execute_batch(&format!(
                "WITH RECURSIVE n (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM n WHERE n < {ENTRIES})
                 INSERT INTO entry (kind, at, text, favorite, raw_text, duration_ms)
                 SELECT iif(n % 5 = 0, 'dictation', 'reading'), 1800000000000 + n * 1000,
                        'número' || n || ' ' || replace(hex(zeroblob(50)), '00', 'palavra comum '),
                        n % 1000 = 0, '', 0
                 FROM n;"
            ))
            .unwrap();
    })
}

#[test]
#[ignore = "takes about 10 s: cargo test --release -p audie-history scale -- --ignored --nocapture"]
fn a_hundred_thousand_entries_stay_fast() {
    let fixture = full();
    let history = &fixture.history;
    let query = |search: &str, kind, favorites_only| ListQuery {
        search: UserText::new(search),
        kind,
        favorites_only,
        after: None,
    };
    let timed = |name: &str, limit: Duration, work: &dyn Fn() -> usize| {
        let start = Instant::now();
        let found = work();
        let took = start.elapsed();
        println!("{name}: {found} in {took:?}");
        assert!(took < limit, "{name} took {took:?}");
    };
    let page = |query: ListQuery| history.list(&query, 50).unwrap().entries.len();
    let quick = Duration::from_millis(100);
    let slow = Duration::from_secs(1);
    timed("first page", quick, &|| page(query("", None, false)));
    let kind = Some(Kind::Dictation);
    timed("dictations", quick, &|| page(query("", kind, false)));
    timed("favorites", quick, &|| page(query("", None, true)));
    timed("rare word", quick, &|| {
        page(query("numero777", None, false))
    });
    timed("word in all", slow, &|| page(query("palavra", None, false)));
    let retain = |retention| history.retain(Kind::Reading, retention, at(0)).unwrap();
    timed("retain, nothing to do", quick, &|| {
        retain(Retention::Newest(100_000))
    });
    let slowest = Duration::from_secs(30);
    timed("retain half", slowest, &|| {
        retain(Retention::Newest(40_000))
    });
    timed("delete all", slowest, &|| {
        history.delete_all().map(|()| 0).unwrap()
    });
    drop(fixture.restart());
}
