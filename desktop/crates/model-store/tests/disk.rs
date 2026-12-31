//! What is on the disk before and after: files found elsewhere, damage, removal, leftovers, space.

mod support;

use std::io;
use std::path::Path;

use audie_model_store::{DiskSpace, ModelState, StoreError};
use support::{Answer, Bench, Server, content, file, model};

const NOTHING: ModelState = ModelState::NotInstalled { resumable: 0 };
const SIZE: usize = 50_000;

#[test]
fn the_same_bytes_elsewhere_are_copied_with_no_connection() {
    let (first, second) = (content(SIZE), content(700));
    let bench = Bench::new();
    // Other names, and a file of the same size that is not the one.
    let old = bench.elsewhere("old-model/weights.onnx", &first);
    bench.elsewhere("old-model/another", &[1; 700]);
    bench.elsewhere("voices/old-name", &second);
    let mut options = bench.options();
    options.look_in = vec![old.clone(), bench.root().join("missing")];
    let nobody = "http://127.0.0.1:1/x".to_owned();
    let files = vec![
        file("a.bin", nobody.clone(), &first),
        file("b.bin", nobody, &second),
    ];
    let store = bench.open(vec![model("m", files)], options);

    store.adopt("m").unwrap();

    assert_eq!(store.state("m").unwrap(), ModelState::Installed);
    assert_eq!(bench.read("m/a.bin"), Some(first.clone()));
    assert_eq!(bench.read("m/b.bin"), Some(second));
    let original = std::fs::read(old.join("old-model/weights.onnx")).unwrap();
    assert_eq!(original, first, "the other app still has its file");
}

#[test]
fn adopting_an_incomplete_model_changes_nothing() {
    let body = content(SIZE);
    let server = Server::good(body.clone());
    let bench = Bench::new();
    let old = bench.elsewhere("small", &body[..700]);
    let mut options = bench.options();
    options.look_in = vec![old];
    let files = vec![
        file("a.bin", server.url("a"), &body),
        file("b.bin", server.url("b"), &body[..700]),
    ];
    let store = bench.open(vec![model("m", files)], options);
    assert!(matches!(store.adopt("m"), Err(StoreError::NotInstalled)));
    assert_eq!(store.state("m").unwrap(), NOTHING);
    assert!(server.requests().is_empty());
}

#[test]
fn an_install_downloads_only_what_is_not_here() {
    let (big, small) = (content(SIZE), content(700));
    let server = Server::good(small.clone());
    let bench = Bench::new();
    let mut options = bench.options();
    options.look_in = vec![bench.elsewhere("weights", &big)];
    let files = vec![
        file("a.bin", server.url("a"), &big),
        file("b.bin", server.url("b"), &small),
    ];
    let store = bench.open(vec![model("m", files)], options);
    store.install("m").unwrap();
    let paths: Vec<_> = server.requests().into_iter().map(|r| r.path).collect();
    assert_eq!(paths, ["/b"]);
}

#[test]
fn a_damaged_file_is_found_and_only_it_is_fetched_again() {
    let (big, small) = (content(SIZE), content(700));
    let server = Server::good(small.clone());
    let bench = Bench::new();
    bench.put("m/a.bin", &big);
    bench.put("m/b.bin", &[0; 700]);
    let files = vec![
        file("a.bin", server.url("a"), &big),
        file("b.bin", server.url("b"), &small),
    ];
    let store = bench.open(vec![model("m", files)], bench.options());
    assert_eq!(store.state("m").unwrap(), ModelState::Installed);

    assert_eq!(store.verify("m").unwrap(), ModelState::Damaged);
    assert_eq!(bench.states(), [ModelState::Verifying, ModelState::Damaged]);
    assert!(matches!(
        store.installed_folder("m"),
        Err(StoreError::NotInstalled)
    ));

    store.install("m").unwrap();
    assert_eq!(store.verify("m").unwrap(), ModelState::Installed);
    assert_eq!(bench.read("m/a.bin"), Some(big));
    let paths: Vec<_> = server.requests().into_iter().map(|r| r.path).collect();
    assert_eq!(paths, ["/b"]);
}

/// With its only file deleted, the folder still says that the person had the model.
#[test]
fn a_model_of_one_bad_file_stays_damaged() {
    let body = content(SIZE);
    let server = Server::good(body.clone());
    let bench = Bench::new();
    bench.put("m/a.bin", &[0; SIZE]);
    let store = bench.one_file(&server, &body);
    assert_eq!(store.verify("m").unwrap(), ModelState::Damaged);
    assert_eq!(store.state("m").unwrap(), ModelState::Damaged);
}

#[test]
fn a_file_of_another_size_is_damage_that_needs_no_reading() {
    let body = content(SIZE);
    let server = Server::good(body.clone());
    let bench = Bench::new();
    bench.put("m/a.bin", &body[..SIZE - 1]);
    let store = bench.one_file(&server, &body);
    assert_eq!(store.state("m").unwrap(), ModelState::Damaged);
}

#[test]
fn a_failed_repair_leaves_the_model_where_it_was() {
    let body = content(SIZE);
    let server = Server::new(|_, _| Answer::new("404 Not Found", b""));
    let bench = Bench::new();
    bench.put("m/a.bin", b"old");
    let store = bench.one_file(&server, &body);
    assert!(store.install("m").is_err());
    assert_eq!(bench.read("m/a.bin").as_deref(), Some(&b"old"[..]));
    assert_eq!(store.state("m").unwrap(), ModelState::Damaged);
}

#[test]
fn removal_takes_the_model_and_the_rest_of_its_download() {
    let body = content(SIZE);
    let server = Server::good(body.clone());
    let bench = Bench::new();
    let store = bench.one_file(&server, &body);
    store.install("m").unwrap();
    bench.put("m/cache-of-an-engine", b"x");
    bench.put(".staging/m/a.bin.part", b"x");
    bench.put("other/file", b"x");
    store.remove("m").unwrap();
    assert_eq!(store.state("m").unwrap(), NOTHING);
    assert_eq!(bench.states().last(), Some(&NOTHING));
    for gone in ["m", ".staging/m", ".trash/m"] {
        assert!(!bench.exists(gone), "{gone}");
    }
    assert!(bench.exists("other/file"));
    store.remove("m").unwrap();
}

#[test]
fn opening_deletes_only_what_nothing_will_finish() {
    let body = content(SIZE);
    let server = Server::good(body.clone());
    let bench = Bench::new();
    let gone = [
        ".staging/forgotten/a.bin.part",
        ".staging/m/renamed.bin.part",
        ".staging/m/a.bin.copy.part",
        ".trash/m/a.bin",
    ];
    let kept = [".staging/m/a.bin.part", "forgotten/a.bin"];
    for path in gone.iter().chain(&kept) {
        bench.put(path, b"1234");
    }
    let store = bench.one_file(&server, &body);
    assert!(gone.iter().all(|path| !bench.exists(path)));
    assert!(kept.iter().all(|path| bench.exists(path)));
    let waiting = ModelState::NotInstalled { resumable: 4 };
    assert_eq!(store.state("m").unwrap(), waiting);
}

struct Disk(u64);

impl DiskSpace for Disk {
    fn available(&self, _: &Path) -> io::Result<u64> {
        Ok(self.0)
    }
}

#[test]
fn a_model_that_does_not_fit_is_not_started() {
    const KEPT_FREE: u64 = 200 * 1024 * 1024;
    let body = content(SIZE);
    let server = Server::good(body.clone());
    let bench = Bench::new();
    // What arrived before does not have to fit again.
    bench.put(".staging/m/a.bin.part", &body[..1000]);
    let needs = SIZE as u64 - 1000 + KEPT_FREE;
    let with = |available| {
        let mut options = bench.options();
        options.disk = Box::new(Disk(available));
        let entry = model("m", vec![file("a.bin", server.url("a"), &body)]);
        bench.open(vec![entry], options)
    };
    assert!(matches!(
        with(needs - 1).install("m"),
        Err(StoreError::NotEnoughSpace { needed, available }) if needed == needs && available == needs - 1
    ));
    assert!(server.requests().is_empty());
    with(needs).install("m").unwrap();
}

#[test]
fn an_unknown_model_is_an_error() {
    let bench = Bench::new();
    let store = bench.open(Vec::new(), bench.options());
    assert!(matches!(
        store.install("x"),
        Err(StoreError::UnknownModel { id }) if id == "x"
    ));
}

#[test]
fn a_retired_model_is_deleted_with_its_download_and_nothing_else_is() {
    let body = content(700);
    let bench = Bench::new();
    let nobody = "http://127.0.0.1:1/x".to_owned();
    bench.put("old/model.onnx", &body);
    bench.put(".staging/old/model.onnx.part", &body);
    bench.put("m/a.bin", &body);
    bench.put("unknown/file", &body);
    let mut options = bench.options();
    options.retired = vec!["old".to_owned(), "never-installed".to_owned()];
    let store = bench.open(
        vec![model("m", vec![file("a.bin", nobody, &body)])],
        options,
    );
    assert!(!bench.root().join("old").exists());
    assert!(!bench.root().join(".staging/old").exists());
    assert!(!bench.root().join(".trash/old").exists());
    assert_eq!(store.state("m").unwrap(), ModelState::Installed);
    assert_eq!(bench.read("unknown/file"), Some(body));
}
