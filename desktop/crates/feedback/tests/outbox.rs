#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]

use std::fs::{self, File};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::path::Path;
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

use audie_feedback::{
    Failure, FeedbackError, Kind, Outbox, Outcome, SignUp, Submission, System, Why,
};
use serde_json::Value;

/// A hub that answers one status per request, and hands over what it was sent.
fn hub(statuses: &'static [u16]) -> (String, JoinHandle<Vec<Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let serving = std::thread::spawn(move || {
        let answer = |status: &u16| {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let line = line.trim().to_ascii_lowercase();
                if let Some(value) = line.strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                if line.is_empty() {
                    break;
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let head = format!("HTTP/1.1 {status} X\r\ncontent-length: 0\r\nconnection: close\r\n");
            let mut stream = reader.into_inner();
            write!(stream, "{head}location: http://localhost:1/\r\n\r\n").unwrap();
            serde_json::from_slice(&body).unwrap()
        };
        statuses.iter().map(answer).collect()
    });
    (format!("http://localhost:{port}/"), serving)
}

fn problem(message: &str) -> Submission {
    Submission {
        kind: Kind::Problem,
        message: message.to_owned(),
        email: None,
        app_version: "1.0.0".to_owned(),
        os: System {
            name: "macos",
            version: "27.3".to_owned(),
            arch: "aarch64",
        },
        locale: Some("pt-BR".to_owned()),
        errors: vec![Failure {
            code: "speech_failed".to_owned(),
            at: "2026-12-25T12:00:00Z".to_owned(),
        }],
    }
}

fn waiting(folder: &Path) -> usize {
    fs::read_dir(folder).unwrap().count()
}

#[test]
fn a_sign_up_has_only_what_the_waitlist_asks_for_and_waits_for_a_connection() {
    let folder = tempfile::tempdir().unwrap();
    let (address, hub) = hub(&[503, 429, 200]);
    let outbox = Outbox::new(folder.path().into(), &address);
    let sign_up = SignUp {
        email: "ana@example.com".to_owned(),
        locale: "pt-BR".to_owned(),
    };
    let not_taken = Outcome::Waiting(Why::NotTaken);
    assert_eq!(outbox.sign_up(&sign_up).unwrap(), not_taken);
    assert_eq!(waiting(folder.path()), 1);
    outbox.send_waiting();
    assert_eq!(waiting(folder.path()), 1);
    outbox.send_waiting();
    assert_eq!(waiting(folder.path()), 0);
    let asked = serde_json::json!({
        "product": "audie",
        "email": "ana@example.com",
        "locale": "pt-BR",
    });
    assert_eq!(hub.join().unwrap(), [asked.clone(), asked.clone(), asked]);
}

#[test]
fn the_hub_gets_what_its_route_asks_for() {
    let folder = tempfile::tempdir().unwrap();
    let (address, hub) = hub(&[201]);
    let outcome = Outbox::new(folder.path().into(), &address)
        .send(&problem("A voz parou"))
        .unwrap();
    assert_eq!(outcome, Outcome::Sent);
    assert_eq!(waiting(folder.path()), 0);
    let mut sent = hub.join().unwrap().remove(0);
    let id = sent.as_object_mut().unwrap().remove("id").unwrap();
    assert_eq!(id.as_str().unwrap().len(), 36);
    assert_eq!(
        sent,
        serde_json::json!({
            "app": "audie",
            "kind": "problem",
            "message": "A voz parou",
            "appVersion": "1.0.0",
            "os": {"name": "macos", "version": "27.3", "arch": "aarch64"},
            "locale": "pt-BR",
            "errors": [{"code": "speech_failed", "at": "2026-12-25T12:00:00Z"}],
        })
    );
}

/// No connection, too many at once, the switch of the hub off, a route it does not have yet, and a
/// network that sends every page to its own.
#[test]
fn what_the_hub_does_not_take_now_goes_later_with_the_same_id() {
    let folder = tempfile::tempdir().unwrap();
    let nobody = Outbox::new(folder.path().into(), "http://localhost:1/");
    let not_taken = Outcome::Waiting(Why::NotTaken);
    assert_eq!(nobody.send(&problem("um")).unwrap(), not_taken);
    let (address, hub) = hub(&[503, 429, 404, 302, 200]);
    let outbox = Outbox::new(folder.path().into(), &address);
    for _ in 0..4 {
        outbox.send_waiting();
        assert_eq!(waiting(folder.path()), 1);
    }
    outbox.send_waiting();
    assert_eq!(waiting(folder.path()), 0);
    let sent = hub.join().unwrap();
    assert!(sent.iter().all(|body| body == &sent[0]));
}

/// Only the first is for the person to solve, and only the second goes away with some patience.
#[test]
fn what_waits_says_why() {
    let folder = tempfile::tempdir().unwrap();
    let why = |address: &str| {
        let outbox = Outbox::new(folder.path().into(), address);
        outbox.send(&problem("um")).unwrap()
    };
    let nowhere = "https://nobody.invalid/";
    assert_eq!(why(nowhere), Outcome::Waiting(Why::Offline));
    let (address, hub) = hub(&[429, 503, 500, 302]);
    assert_eq!(why(&address), Outcome::Waiting(Why::TooMany));
    for _ in 0..3 {
        assert_eq!(why(&address), Outcome::Waiting(Why::NotTaken));
    }
    hub.join().unwrap();
    // The hub is down, and the connection of the person is fine.
    assert_eq!(why(&address), Outcome::Waiting(Why::NotTaken));
}

#[test]
fn what_the_hub_refuses_is_not_sent_again() {
    let folder = tempfile::tempdir().unwrap();
    let (address, hub) = hub(&[422]);
    let refused = Outbox::new(folder.path().into(), &address).send(&problem("um"));
    assert!(matches!(refused, Err(FeedbackError::Refused)));
    assert_eq!(waiting(folder.path()), 0);
    hub.join().unwrap();
}

#[test]
fn a_month_later_it_is_given_up() {
    let folder = tempfile::tempdir().unwrap();
    let outbox = Outbox::new(folder.path().into(), "http://localhost:1/");
    outbox.send(&problem("velho")).unwrap();
    let file = fs::read_dir(folder.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    let month = Duration::from_secs(31 * 24 * 60 * 60);
    File::options()
        .write(true)
        .open(file.path())
        .unwrap()
        .set_modified(SystemTime::now() - month)
        .unwrap();
    outbox.send_waiting();
    assert_eq!(waiting(folder.path()), 0);
}
