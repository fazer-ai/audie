//! Downloads from a server on this computer that behaves, and from one that does not.

#![allow(
    clippy::unwrap_used,
    reason = "clippy does not see that this is only for tests"
)]

mod support;

use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use audie_model_store::{ModelState, Progress, RetryPolicy, StoreError};
use support::{Answer, Bench, LONG, Server, content, file, good_answer, model};

const SIZE: usize = 300_000;
const PART: &str = ".staging/m/a.bin.part";

fn resumable(bytes: usize) -> ModelState {
    ModelState::NotInstalled {
        resumable: bytes as u64,
    }
}

#[test]
fn a_model_arrives_whole_and_is_told_about() {
    let (first, second) = (content(SIZE), content(1000));
    let bodies = (first.clone(), second.clone());
    let server = Server::new(move |_, request| {
        let body = if request.path == "/a" {
            &bodies.0
        } else {
            &bodies.1
        };
        good_answer(body, request)
    });
    let bench = Bench::new();
    let files = vec![
        file("a.bin", server.url("a"), &first),
        file("b.bin", server.url("b"), &second),
    ];
    let store = bench.open(vec![model("m", files)], bench.options());
    assert_eq!(store.state("m").unwrap(), resumable(0));
    assert!(matches!(
        store.installed_folder("m"),
        Err(StoreError::NotInstalled)
    ));

    store.install("m").unwrap();

    assert_eq!(store.state("m").unwrap(), ModelState::Installed);
    assert_eq!(store.installed_folder("m").unwrap(), bench.root().join("m"));
    assert_eq!(bench.read("m/a.bin"), Some(first));
    assert_eq!(bench.read("m/b.bin"), Some(second));
    assert!(!bench.exists(".staging/m"));

    let states = bench.states();
    assert_eq!(states.first(), Some(&ModelState::Verifying));
    assert_eq!(states.last(), Some(&ModelState::Installed));
    let total = SIZE as u64 + 1000;
    let whole = ModelState::Downloading(Progress { done: total, total });
    assert_eq!(states[states.len() - 2], whole);
    let done: Vec<u64> = states
        .iter()
        .filter_map(|s| match s {
            ModelState::Downloading(progress) => Some(progress.done),
            _ => None,
        })
        .collect();
    assert!(done.is_sorted(), "{done:?}");

    store.install("m").unwrap();
    assert_eq!(
        server.requests().len(),
        2,
        "an installed model is left alone"
    );
}

#[test]
fn a_connection_that_drops_goes_on_from_where_it_was() {
    let body = content(SIZE);
    let sent = body.clone();
    let server = Server::new(move |number, request| {
        let answer = good_answer(&sent, request);
        if number == 0 {
            answer.cut_at(1000)
        } else {
            answer
        }
    });
    let bench = Bench::new();
    bench.one_file(&server, &body).install("m").unwrap();
    assert_eq!(server.starts(), [None, Some(1000)]);
    assert_eq!(bench.read("m/a.bin"), Some(body));
}

#[test]
fn a_connection_that_goes_silent_is_dropped_and_tried_again() {
    let body = content(SIZE);
    let sent = body.clone();
    let server = Server::new(move |number, request| {
        let answer = good_answer(&sent, request);
        if number == 0 {
            answer.stall_at(1000)
        } else {
            answer
        }
    });
    let bench = Bench::new();
    bench.one_file(&server, &body).install("m").unwrap();
    assert_eq!(server.starts(), [None, Some(1000)]);
}

#[test]
fn a_server_that_stays_silent_ends_the_download_and_keeps_the_bytes() {
    let body = content(SIZE);
    let sent = body.clone();
    let server = Server::new(move |_, request| good_answer(&sent, request).stall_at(0));
    let bench = Bench::new();
    bench.put(PART, &body[..500]);
    let store = bench.one_file(&server, &body);
    assert!(matches!(store.install("m"), Err(StoreError::Stalled)));
    assert_eq!(server.starts(), [Some(500); 3]);
    assert_eq!(store.state("m").unwrap(), resumable(500));
    assert_eq!(bench.states().last(), Some(&resumable(500)));
}

#[test]
fn small_pieces_finish_a_file_however_many_it_takes() {
    let body = content(SIZE);
    let sent = body.clone();
    let server = Server::new(move |_, request| good_answer(&sent, request).cut_at(SIZE / 20));
    let bench = Bench::new();
    bench.one_file(&server, &body).install("m").unwrap();
    assert_eq!(server.requests().len(), 20);
}

#[test]
fn a_server_that_always_starts_over_is_given_up_on() {
    let body = content(SIZE);
    let sent = body.clone();
    let server = Server::new(move |_, _| Answer::whole(&sent).cut_at(1000));
    let bench = Bench::new();
    let result = bench.one_file(&server, &body).install("m");
    assert!(matches!(result, Err(StoreError::Connection { .. })));
    assert_eq!(server.requests().len(), 3);
}

#[test]
fn a_server_that_ignores_the_range_sends_the_file_only_once() {
    let body = content(SIZE);
    let sent = body.clone();
    let server = Server::new(move |_, _| Answer::whole(&sent));
    let bench = Bench::new();
    bench.put(PART, &body[..5000]);
    bench.one_file(&server, &body).install("m").unwrap();
    assert_eq!(server.starts(), [Some(5000)]);
    assert_eq!(bench.read("m/a.bin"), Some(body));
}

#[test]
fn a_range_that_begins_elsewhere_is_not_glued_on() {
    let body = content(SIZE);
    let sent = body.clone();
    let server = Server::new(move |number, request| match number {
        0 => Answer::rest(&sent, 7000),
        1 => Answer::new("416 Range Not Satisfiable", b""),
        _ => good_answer(&sent, request),
    });
    let bench = Bench::new();
    bench.put(PART, &body[..5000]);
    bench.one_file(&server, &body).install("m").unwrap();
    assert_eq!(server.starts(), [Some(5000), None, None]);
}

#[test]
fn wrong_bytes_are_never_installed() {
    let body = content(SIZE);
    let mut other = body.clone();
    other[SIZE / 2] ^= 1;
    let server = Server::good(other);
    let bench = Bench::new();
    let store = bench.one_file(&server, &body);
    assert!(matches!(
        store.install("m"),
        Err(StoreError::WrongContent { file }) if file == "a.bin"
    ));
    assert_eq!(
        server.requests().len(),
        1,
        "the same bytes would come again"
    );
    assert_eq!(store.state("m").unwrap(), resumable(0));
}

#[test]
fn a_bad_piece_from_before_costs_a_clean_start() {
    let body = content(SIZE);
    let server = Server::good(body.clone());
    let bench = Bench::new();
    bench.put(PART, &[0; 5000]);
    bench.one_file(&server, &body).install("m").unwrap();
    assert_eq!(server.starts(), [Some(5000), None]);
}

#[test]
fn a_complete_piece_from_before_needs_no_connection() {
    let body = content(SIZE);
    let server = Server::good(body.clone());
    let bench = Bench::new();
    bench.put(PART, &body);
    bench.one_file(&server, &body).install("m").unwrap();
    assert!(server.requests().is_empty());

    let longer = Bench::new();
    longer.put(PART, &content(SIZE + 1));
    longer.one_file(&server, &body).install("m").unwrap();
    assert_eq!(server.starts(), [None]);
}

#[test]
fn a_page_in_place_of_the_file_leaves_what_arrived_before() {
    let body = content(SIZE);
    let server = Server::new(|_, _| Answer::whole(b"<html>log in to use this network</html>"));
    let bench = Bench::new();
    bench.put(PART, &body[..5000]);
    let store = bench.one_file(&server, &body);
    assert!(matches!(
        store.install("m"),
        Err(StoreError::WrongContent { .. })
    ));
    assert_eq!(store.state("m").unwrap(), resumable(5000));
}

#[test]
fn a_server_that_never_ends_does_not_fill_the_disk() {
    let body = content(SIZE);
    let endless = body.repeat(100);
    let server = Server::new(move |_, _| Answer::whole(&endless).without_length());
    let bench = Bench::new();
    let store = bench.one_file(&server, &body);
    assert!(matches!(
        store.install("m"),
        Err(StoreError::WrongContent { .. })
    ));
    assert!(!server.was_sent_whole());
    assert_eq!(store.state("m").unwrap(), resumable(0));
}

#[test]
fn a_busy_server_is_tried_again_and_a_missing_file_is_not() {
    let body = content(SIZE);
    let sent = body.clone();
    let busy = Server::new(move |number, request| match number {
        0 => Answer::new("503 Service Unavailable", b""),
        _ => good_answer(&sent, request),
    });
    let bench = Bench::new();
    bench.one_file(&busy, &body).install("m").unwrap();
    assert_eq!(busy.requests().len(), 2);

    let gone = Server::new(|_, _| Answer::new("404 Not Found", b"no"));
    let result = Bench::new().one_file(&gone, &body).install("m");
    assert!(matches!(result, Err(StoreError::Refused { status: 404 })));
    assert_eq!(gone.requests().len(), 1);

    let later =
        Server::new(|_, _| Answer::new("429 Too Many Requests", b"").header("Retry-After", "3600"));
    let result = Bench::new().one_file(&later, &body).install("m");
    assert!(matches!(result, Err(StoreError::Refused { status: 429 })));
    assert_eq!(later.requests().len(), 1);
}

#[test]
fn a_proxy_of_the_options_is_used() {
    let body = content(1000);
    let proxy = Server::new(|_, _| Answer::new("403 Forbidden", b""));
    let origin = Server::good(body.clone());
    let bench = Bench::new();
    let mut options = bench.options();
    options.http.proxy = Some(proxy.address().into());
    let entry = model("m", vec![file("a.bin", origin.url("a"), &body)]);
    assert!(bench.open(vec![entry], options).install("m").is_err());
    assert!(!proxy.requests().is_empty());
    assert!(origin.requests().is_empty());
}

/// Cancels a download that waits, in a store where nothing else ends a wait before `LONG`. With one
/// try, what the cancel does to the connection could also end the download as a failure.
fn cancel_while_waiting(answer: impl Fn(&[u8]) -> Answer + Send + 'static, tries: u32) {
    let body = content(SIZE);
    let sent = body.clone();
    let (arrived, asked) = mpsc::channel();
    let server = Server::new(move |number, request| {
        arrived.send(()).unwrap();
        match number {
            0 => answer(&sent),
            _ => good_answer(&sent, request),
        }
    });
    let bench = Bench::new();
    let mut options = bench.options();
    options.http.stall_timeout = LONG;
    options.retry = RetryPolicy {
        give_up_after: tries,
        first_wait: LONG,
        longest_wait: LONG,
    };
    let entry = model("m", vec![file("a.bin", server.url("a"), &body)]);
    let store = bench.open(vec![entry], options);
    let (ended, end) = mpsc::channel();
    let start = Instant::now();
    thread::scope(|scope| {
        scope.spawn(|| ended.send(store.install("m")).unwrap());
        asked.recv_timeout(LONG).unwrap();
        assert!(matches!(store.install("m"), Err(StoreError::Busy)));
        assert!(matches!(store.remove("m"), Err(StoreError::Busy)));
        assert!(store.cancel("m"));
        // The next one waits for the cancelled one to let go of the files.
        store.install("m").unwrap();
    });
    assert!(start.elapsed() < LONG, "the wait ran to its end");
    let first = end.recv_timeout(LONG).unwrap();
    assert!(matches!(first, Err(StoreError::Cancelled)), "{first:?}");
    assert_eq!(bench.read("m/a.bin"), Some(body));
    assert!(!store.cancel("m"));

    // The news of the first job end before those of the second begin.
    let states = bench.states();
    let ends = states
        .iter()
        .position(|s| matches!(s, ModelState::NotInstalled { .. }));
    let begins = states.iter().rposition(|s| *s == ModelState::Verifying);
    assert!(ends < begins, "{states:?}");
}

#[test]
fn a_cancel_ends_the_wait_for_an_answer() {
    cancel_while_waiting(|_| Answer::silent(), 1);
}

#[test]
fn a_cancel_ends_the_wait_for_more_bytes() {
    cancel_while_waiting(|body| Answer::whole(body).stall_at(1000), 1);
}

#[test]
fn a_cancel_ends_the_wait_between_tries() {
    cancel_while_waiting(|_| Answer::new("503 Service Unavailable", b""), 2);
}

#[test]
fn two_models_download_at_the_same_time() {
    let body = content(SIZE);
    let server = Server::good(body.clone());
    let slow = Server::new(|_, _| Answer::silent());
    let bench = Bench::new();
    let mut options = bench.options();
    options.http.stall_timeout = LONG;
    let models = vec![
        model("slow", vec![file("a.bin", slow.url("a"), &content(10))]),
        model("quick", vec![file("a.bin", server.url("a"), &body)]),
    ];
    let store = bench.open(models, options);
    thread::scope(|scope| {
        let waiting = scope.spawn(|| store.install("slow"));
        store.install("quick").unwrap();
        while !store.cancel("slow") {
            thread::yield_now();
        }
        assert!(matches!(
            waiting.join().unwrap(),
            Err(StoreError::Cancelled)
        ));
    });
}
