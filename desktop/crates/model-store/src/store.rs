use std::fs;
use std::iter;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::http::Http;
use crate::install::Installation;
use crate::jobs::{Jobs, Task};
use crate::layout::Layout;
use crate::local::LocalFiles;
use crate::partial::file_digest;
use crate::{
    Catalog, DiskSpace, HttpOptions, ModelEntry, ModelState, RetryPolicy, StoreError, SystemDisk,
};

/// Told of every change of a model, on the thread that does the work. The last call of a job comes
/// before the model is free for another one, so the news of two jobs never mix.
pub type Observer = Box<dyn Fn(&str, ModelState) + Send + Sync>;

/// How a [`ModelStore`] is set up.
pub struct StoreOptions {
    /// The folder of the models, which this store owns. It is made if needed.
    pub root: PathBuf,
    /// Folders of other apps, or of an earlier version, that may already hold some of the files. They
    /// are only read.
    pub look_in: Vec<PathBuf>,
    /// Ids that left the catalog, whose folders in the root are deleted. Any other folder is left
    /// alone.
    pub retired: Vec<String>,
    pub http: HttpOptions,
    pub retry: RetryPolicy,
    /// How long a job waits for a cancelled one of the same model to end.
    pub patience: Duration,
    pub disk: Box<dyn DiskSpace>,
}

/// Brings models to the disk, checks them and removes them.
pub struct ModelStore {
    catalog: Catalog,
    layout: Layout,
    options: StoreOptions,
    jobs: Arc<Jobs>,
    observer: Observer,
}

impl StoreOptions {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>, http: HttpOptions) -> Self {
        Self {
            root: root.into(),
            look_in: Vec::new(),
            retired: Vec::new(),
            http,
            retry: RetryPolicy::default(),
            // A cancel is noticed at once, except while a server is being looked for.
            patience: Duration::from_secs(30),
            disk: Box::new(SystemDisk),
        }
    }
}

impl ModelStore {
    /// Opens the folder and deletes what earlier runs left that nothing will finish. The rest of an
    /// interrupted download stays for the next one.
    pub fn open(
        catalog: Catalog,
        options: StoreOptions,
        observer: Observer,
    ) -> Result<Self, StoreError> {
        let layout = Layout::new(options.root.clone());
        layout.create()?;
        if let Err(error) = layout.sweep(&catalog, &options.retired) {
            // Only space is lost, and the next start tries again.
            tracing::warn!(%error, "leftovers of the models were not deleted");
        }
        Ok(Self {
            catalog,
            layout,
            options,
            jobs: Arc::default(),
            observer,
        })
    }

    #[must_use]
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// What the model is doing, or what the names and sizes on the disk say. [`verify`](Self::verify)
    /// reads the bytes.
    pub fn state(&self, id: &str) -> Result<ModelState, StoreError> {
        let model = self.model(id)?;
        let phase = self.jobs.phase(id);
        Ok(phase.unwrap_or_else(|| self.layout.state(model)))
    }

    /// The folder of an installed model, for the engine that loads it.
    pub fn installed_folder(&self, id: &str) -> Result<PathBuf, StoreError> {
        let model = self.model(id)?;
        match self.layout.state(model) {
            ModelState::Installed => Ok(self.layout.installed(model)),
            _ => Err(StoreError::NotInstalled),
        }
    }

    /// Installs a model, or repairs a damaged one. Files already on this computer are copied and
    /// checked, and only the others are downloaded. Does nothing when it is installed.
    ///
    /// A failure or a cancel keeps what arrived, and the next call goes on from there.
    pub fn install(&self, id: &str) -> Result<(), StoreError> {
        self.run(id, |task| {
            if self.layout.state(task.model) == ModelState::Installed {
                return Ok(());
            }
            let http = Http::new(&self.options.http)?;
            let waiting = http.clone();
            task.job().on_cancel(move || waiting.shut_down());
            self.installation(task)
                .with_downloads(&http, self.options.retry)
        })
    }

    /// Installs a model only from files already on this computer, with no connection. Fails with
    /// [`StoreError::NotInstalled`] when they are not all here.
    pub fn adopt(&self, id: &str) -> Result<(), StoreError> {
        self.run(id, |task| {
            if self.layout.state(task.model) == ModelState::Installed {
                return Ok(());
            }
            self.installation(task).without_network()
        })
    }

    /// Reads every byte of an installed model. A file that is not the one of the catalog is deleted,
    /// so the model stays [`ModelState::Damaged`] until it is installed again.
    pub fn verify(&self, id: &str) -> Result<ModelState, StoreError> {
        self.run(id, |task| {
            task.tell(ModelState::Verifying);
            let folder = self.layout.installed(task.model);
            for file in &task.model.files {
                let path = folder.join(&file.name);
                if path.is_file() && file_digest(&path, task.job())? != file.sha256 {
                    tracing::warn!(model = id, file = file.name, "deleting a damaged file");
                    fs::remove_file(&path)?;
                }
            }
            Ok(self.layout.state(task.model))
        })
    }

    /// Deletes a model and whatever a download of it left. The engine that has it loaded must let go
    /// first: Windows does not delete an open file.
    pub fn remove(&self, id: &str) -> Result<(), StoreError> {
        self.run(id, |task| Ok(self.layout.remove(task.model)?))
    }

    /// Asks the job of a model to end, and returns at once. Says whether there was one. The job
    /// returns [`StoreError::Cancelled`], or its result when it was already ending.
    pub fn cancel(&self, id: &str) -> bool {
        self.jobs.cancel(id)
    }

    /// Runs `work` as the only job of the model, and tells where it left the model.
    fn run<T>(
        &self,
        id: &str,
        work: impl FnOnce(&Task<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let model = self.model(id)?;
        let task = Task {
            model,
            claim: self.jobs.claim(id, self.options.patience)?,
            observer: &self.observer,
        };
        let result = work(&task);
        task.end(self.layout.state(model));
        result
    }

    fn installation<'a>(&'a self, task: &'a Task<'a>) -> Installation<'a> {
        // The root comes first: it has the good files of a damaged model, and those of the others.
        let folders = iter::once(&self.options.root).chain(&self.options.look_in);
        Installation {
            task,
            layout: &self.layout,
            disk: self.options.disk.as_ref(),
            local: LocalFiles::under(folders.map(PathBuf::as_path)),
        }
    }

    fn model(&self, id: &str) -> Result<&ModelEntry, StoreError> {
        let unknown = || StoreError::UnknownModel { id: id.to_owned() };
        self.catalog.get(id).ok_or_else(unknown)
    }
}
