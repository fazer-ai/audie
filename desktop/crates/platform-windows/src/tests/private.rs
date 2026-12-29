use std::fs;
use std::time::{Duration, SystemTime};

use crate::private::as_seen_outside;

#[test]
fn the_folder_is_the_private_one_when_the_last_file_is_there() {
    let local = tempfile::tempdir().unwrap();
    let local = local.path();
    let shown = local.join("ai.fazer.reader").join("logs");
    let private = local.join("Packages/audie_1/LocalCache/Local/ai.fazer.reader/logs");
    fs::create_dir_all(&shown).unwrap();
    fs::create_dir_all(&private).unwrap();
    // One of the normal app from before, which only the shared folder has.
    let old = fs::File::create(shown.join("audie.2026-12-01.log")).unwrap();
    old.set_modified(SystemTime::now() - Duration::from_secs(60))
        .unwrap();
    assert_eq!(as_seen_outside(&shown, local, "audie_1"), shown);

    // Inside the package, Windows shows both together.
    fs::write(shown.join("audie.2026-12-29.log"), "x").unwrap();
    fs::write(private.join("audie.2026-12-29.log"), "x").unwrap();
    assert_eq!(as_seen_outside(&shown, local, "audie_1"), private);
    assert_eq!(as_seen_outside(&shown, local, "other_1"), shown);
}
