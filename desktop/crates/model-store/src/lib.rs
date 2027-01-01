//! The files of the models an app runs on the device.
//!
//! A [`Catalog`] says which models exist, under which licence, and the exact bytes of each file. A
//! [`ModelStore`] brings them to the disk and says what is there: it resumes a download that was cut,
//! refuses a file that is not the one of the catalog, and never lets two jobs write the same model.
//!
//! ```text
//! <root>/<model id>/<file>                the installed model, which appears whole or not at all
//! <root>/.staging/<model id>/<file>       a file already checked, waiting for the others
//! <root>/.staging/<model id>/<file>.part  a file still arriving
//! ```
//!
//! The calls block, and the caller gives them a thread. [`ModelStore::cancel`] and
//! [`ModelStore::state`] answer at once from any other thread.

mod audie;
mod catalog;
mod digest;
mod disk;
mod error;
mod http;
mod install;
mod jobs;
mod layout;
mod local;
mod partial;
mod retry;
mod state;
mod store;

pub use audie::{DICTATION, PICTURES, READING, RETIRED, audie_catalog};
pub use catalog::{Catalog, CatalogError, Licence, ModelEntry, ModelFile};
pub use digest::Sha256Digest;
pub use disk::{DiskSpace, SystemDisk};
pub use error::StoreError;
pub use http::HttpOptions;
pub use retry::RetryPolicy;
pub use state::{ModelState, Progress};
pub use store::{ModelStore, Observer, StoreOptions};
