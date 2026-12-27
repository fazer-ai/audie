//! A file server on this computer that misbehaves on request, and a store that uses it.

#![allow(dead_code, reason = "each test file uses its own part of it")]
#![allow(
    clippy::unwrap_used,
    reason = "clippy does not see that this is only for tests"
)]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use audie_model_store::{
    Catalog, HttpOptions, Licence, ModelEntry, ModelFile, ModelState, ModelStore, RetryPolicy,
    StoreOptions,
};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

/// Longer than any test that works takes.
pub const LONG: Duration = Duration::from_secs(60);

/// What the server does with one request.
pub struct Answer {
    status: &'static str,
    headers: Vec<String>,
    body: Vec<u8>,
    /// Keeps the connection open and silent after the body.
    hang: bool,
}

impl Answer {
    pub fn new(status: &'static str, body: &[u8]) -> Self {
        Self {
            status,
            headers: vec![format!("Content-Length: {}", body.len())],
            body: body.to_vec(),
            hang: false,
        }
    }

    /// The whole file, whatever was asked.
    pub fn whole(body: &[u8]) -> Self {
        Self::new("200 OK", body)
    }

    /// The file from `from`, as a good server does.
    pub fn rest(body: &[u8], from: usize) -> Self {
        let range = format!("bytes {from}-{}/{}", body.len() - 1, body.len());
        Self::new("206 Partial Content", &body[from..]).header("Content-Range", &range)
    }

    /// Not even a status, with the connection open.
    pub fn silent() -> Self {
        Self::new("", b"").stall_at(0)
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push(format!("{name}: {value}"));
        self
    }

    /// Says nothing about the size.
    pub fn without_length(mut self) -> Self {
        self.headers.retain(|h| !h.starts_with("Content-Length"));
        self
    }

    /// Sends only the first bytes of the body and closes the connection.
    pub fn cut_at(mut self, bytes: usize) -> Self {
        self.body.truncate(bytes);
        self
    }

    /// Sends only the first bytes of the body and then nothing, with the connection open.
    pub fn stall_at(mut self, bytes: usize) -> Self {
        self.hang = true;
        self.cut_at(bytes)
    }
}

/// A request: its path, and the first byte asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub path: String,
    pub from: Option<usize>,
}

pub struct Server {
    address: String,
    requests: Arc<Mutex<Vec<Request>>>,
    sent: Receiver<bool>,
}

impl Server {
    /// `answer` gets the number of the request, from zero, and the request.
    pub fn new(answer: impl Fn(usize, &Request) -> Answer + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        let (tell, sent) = mpsc::channel();
        thread::spawn(move || {
            let mut open = Vec::new();
            for connection in listener.incoming() {
                let mut connection = connection.unwrap();
                let Some(request) = read_request(&connection) else {
                    continue;
                };
                let number = {
                    let mut seen = seen.lock().unwrap();
                    seen.push(request.clone());
                    seen.len() - 1
                };
                let answer = answer(number, &request);
                let whole = send(&mut connection, &answer);
                // Only one test asks.
                tell.send(whole).ok();
                if answer.hang {
                    open.push(connection);
                }
            }
        });
        Self {
            address,
            requests,
            sent,
        }
    }

    /// Answers every request for `body` as it should.
    pub fn good(body: Vec<u8>) -> Self {
        Self::new(move |_, request| good_answer(&body, request))
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}/{path}", self.address)
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }

    /// Whether the client stayed until the end of the next answer.
    pub fn was_sent_whole(&self) -> bool {
        self.sent.recv_timeout(LONG).unwrap()
    }

    /// The first byte asked for by each request.
    pub fn starts(&self) -> Vec<Option<usize>> {
        self.requests().iter().map(|r| r.from).collect()
    }
}

pub fn good_answer(body: &[u8], request: &Request) -> Answer {
    match request.from {
        Some(from) => Answer::rest(body, from),
        None => Answer::whole(body),
    }
}

fn read_request(connection: &TcpStream) -> Option<Request> {
    let mut lines = BufReader::new(connection).lines().map_while(Result::ok);
    let path = lines.next()?.split(' ').nth(1)?.to_owned();
    let mut from = None;
    for line in lines.take_while(|line| !line.is_empty()) {
        if let Some(range) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
            from = range.trim_end_matches('-').parse().ok();
        }
    }
    Some(Request { path, from })
}

/// Says whether the client took all of it.
fn send(connection: &mut TcpStream, answer: &Answer) -> bool {
    if answer.status.is_empty() {
        return true;
    }
    let mut head = format!("HTTP/1.1 {}\r\nConnection: close\r\n", answer.status);
    for header in &answer.headers {
        head.push_str(header);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    let sent = connection.write_all(head.as_bytes());
    // In pieces: Windows takes a write of any size at once, whether the client reads it or not.
    sent.and_then(|()| {
        answer
            .body
            .chunks(64 * 1024)
            .try_for_each(|piece| connection.write_all(piece))
    })
    .is_ok()
}

/// Bytes that differ along the file, so a piece in the wrong place is a wrong file.
pub fn content(size: usize) -> Vec<u8> {
    (0..size).map(|i| (i * 7 + i / 251) as u8).collect()
}

pub fn file(name: &str, url: String, body: &[u8]) -> ModelFile {
    ModelFile {
        name: name.into(),
        url,
        size: body.len() as u64,
        sha256: <[u8; 32]>::from(Sha256::digest(body)).into(),
    }
}

pub fn model(id: &str, files: Vec<ModelFile>) -> ModelEntry {
    ModelEntry {
        id: id.into(),
        kind: "test".into(),
        name: id.into(),
        source: String::new(),
        languages: Vec::new(),
        recommended_for: Vec::new(),
        licence: Licence {
            id: "MIT".into(),
            url: String::new(),
            credit: String::new(),
        },
        files,
    }
}

pub type News = Arc<Mutex<Vec<(String, ModelState)>>>;

/// A folder, and stores opened on it.
pub struct Bench {
    folder: TempDir,
    pub news: News,
}

impl Bench {
    pub fn new() -> Self {
        Self {
            folder: TempDir::new().unwrap(),
            news: News::default(),
        }
    }

    pub fn root(&self) -> PathBuf {
        self.folder.path().join("models")
    }

    /// A folder of something else, with one file in it.
    pub fn elsewhere(&self, path: &str, body: &[u8]) -> PathBuf {
        let root = self.folder.path().join("elsewhere");
        write(&root.join(path), body);
        root
    }

    /// Writes a file under the root.
    pub fn put(&self, path: &str, body: &[u8]) {
        write(&self.root().join(path), body);
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root().join(path)).ok()
    }

    pub fn exists(&self, path: &str) -> bool {
        self.root().join(path).exists()
    }

    /// Quick to give up, for tests about failures.
    pub fn options(&self) -> StoreOptions {
        let mut http = HttpOptions::new("test/1");
        http.stall_timeout = Duration::from_millis(200);
        let mut options = StoreOptions::new(self.root(), http);
        options.retry = RetryPolicy {
            give_up_after: 3,
            first_wait: Duration::ZERO,
            longest_wait: Duration::ZERO,
        };
        options.patience = LONG;
        options
    }

    pub fn open(&self, models: Vec<ModelEntry>, options: StoreOptions) -> ModelStore {
        let news = Arc::clone(&self.news);
        let catalog = Catalog::new(models).unwrap();
        let observer = move |id: &str, state| news.lock().unwrap().push((id.into(), state));
        ModelStore::open(catalog, options, Box::new(observer)).unwrap()
    }

    /// A store with the model `m`, whose only file is `body` at `server`.
    pub fn one_file(&self, server: &Server, body: &[u8]) -> ModelStore {
        let entry = model("m", vec![file("a.bin", server.url("a"), body)]);
        self.open(vec![entry], self.options())
    }

    pub fn states(&self) -> Vec<ModelState> {
        self.news.lock().unwrap().iter().map(|(_, s)| *s).collect()
    }
}

fn write(path: &Path, body: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}
