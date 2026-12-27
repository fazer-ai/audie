//! The real catalog, from the real servers. The first test downloads 1.3 GB.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use audie_model_store::{
    HttpOptions, ModelState, ModelStore, Observer, StoreError, StoreOptions, audie_catalog,
};

const ENOUGH_TO_RESUME: u64 = 3_000_000;

fn folder(variable: &str) -> Option<PathBuf> {
    std::env::var_os(variable).map(PathBuf::from)
}

fn open(look_in: Vec<PathBuf>, observer: Observer) -> Option<ModelStore> {
    let http = HttpOptions::new("audie-model-store-test/1");
    let mut options = StoreOptions::new(folder("MODEL_STORE_ROOT")?, http);
    options.look_in = look_in;
    ModelStore::open(audie_catalog().ok()?, options, observer).ok()
}

/// Each download is cancelled after some of it arrived, and another store finishes it.
#[test]
#[ignore = "downloads 1.3 GB: MODEL_STORE_ROOT=<empty folder> cargo test -p audie-model-store --test real every -- --ignored --nocapture"]
fn every_model_is_cancelled_resumed_and_installed() {
    let store = open(Vec::new(), Box::new(|_, _| {})).expect("set MODEL_STORE_ROOT");
    for model in store.catalog().models() {
        let id = &model.id;
        if store.state(id).unwrap() == ModelState::Installed {
            println!("{id}: already there");
            continue;
        }
        let slot: Arc<OnceLock<ModelStore>> = Arc::default();
        let inside = Arc::clone(&slot);
        // Files of another model may be in place from the start.
        let first = OnceLock::new();
        let cancel_midway = move |id: &str, state| {
            if let ModelState::Downloading(progress) = state
                && progress.done > first.get_or_init(|| progress.done) + ENOUGH_TO_RESUME
            {
                inside.get().unwrap().cancel(id);
            }
        };
        let cancelled = slot.get_or_init(|| open(Vec::new(), Box::new(cancel_midway)).unwrap());
        let result = cancelled.install(id);
        assert!(matches!(result, Err(StoreError::Cancelled)), "{result:?}");
        println!("{id}: cancelled at {:?}", store.state(id).unwrap());

        let start = Instant::now();
        store.install(id).unwrap();
        println!("{id}: installed in {:?}", start.elapsed());
        assert_eq!(store.verify(id).unwrap(), ModelState::Installed);
    }
}

#[test]
#[ignore = "needs a copy of the models of audie 0.4.1: AUDIE_MODELS=<copy> MODEL_STORE_ROOT=<empty folder> cargo test -p audie-model-store --test real earlier -- --ignored --nocapture"]
fn the_models_of_an_earlier_audie_are_adopted() {
    let old = folder("AUDIE_MODELS").expect("set AUDIE_MODELS");
    let store = open(vec![old], Box::new(|_, _| {})).expect("set MODEL_STORE_ROOT");
    let start = Instant::now();
    store.adopt("kokoro").unwrap();
    println!("adopted in {:?}", start.elapsed());
    assert_eq!(store.verify("kokoro").unwrap(), ModelState::Installed);
}
