//! The shortcuts on Ubuntu with Wayland, where the app cannot register them by itself: the person
//! agrees once, and GNOME has them from then on.
//!
//! GNOME waits for the person's answer, so all of it runs on a thread.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use audie_contract::Access;
use audie_platform_linux::{
    Accelerator, CustomShortcuts, PortalShortcuts, Session, Shortcut, ShortcutError, ShortcutRoute,
    current_session,
};
use audie_session::Shortcut as Action;
use tauri::{AppHandle, Manager as _};

use super::Does;
use crate::native_text::NativeText;
use crate::permissions;
use crate::state::AppState;
use crate::system;

type Wanted = Vec<(String, Does)>;

enum Job {
    Apply(Wanted),
    Allow,
    Release,
}

pub(super) struct Gnome {
    jobs: Sender<Job>,
    access: Arc<Mutex<Access>>,
}

impl Gnome {
    pub(super) fn apply(&self, wanted: Wanted) {
        self.send(Job::Apply(wanted));
    }

    pub(super) fn allow(&self) {
        self.send(Job::Allow);
    }

    pub(super) fn release(&self) {
        self.send(Job::Release);
    }

    pub(super) fn access(&self) -> Access {
        *self.access.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn send(&self, job: Job) {
        if self.jobs.send(job).is_err() {
            tracing::error!("the thread of the shortcuts is gone");
        }
    }
}

/// None on X11, where the app registers them.
pub(super) fn of(app: &AppHandle) -> Option<tauri::State<'_, Gnome>> {
    app.try_state::<Gnome>()
}

pub(super) fn can_hold() -> bool {
    current_session() == Session::X11 || route() == ShortcutRoute::Portal
}

/// It does not change while the session lasts.
fn route() -> ShortcutRoute {
    static ROUTE: OnceLock<ShortcutRoute> = OnceLock::new();
    *ROUTE.get_or_init(ShortcutRoute::detect)
}

pub(super) fn start(app: &AppHandle) -> std::io::Result<()> {
    if current_session() == Session::X11 {
        return Ok(());
    }
    let access = Arc::new(Mutex::new(Access::Unknown));
    let (jobs, inbox) = channel();
    let worker = Worker {
        app: app.clone(),
        agreed: app
            .path()
            .app_config_dir()
            .ok()
            .map(|to| to.join("shortcuts-allowed")),
        access: Arc::clone(&access),
        wanted: Vec::new(),
        applied: None,
        portal: None,
    };
    std::thread::Builder::new()
        .name("shortcuts".to_owned())
        .spawn(move || worker.run(&inbox))?;
    app.manage(Gnome { jobs, access });
    Ok(())
}

struct Worker {
    app: AppHandle,
    /// This file is there once the person agreed.
    agreed: Option<PathBuf>,
    access: Arc<Mutex<Access>>,
    wanted: Wanted,
    /// What GNOME has.
    applied: Option<Wanted>,
    portal: Option<PortalShortcuts>,
}

impl Worker {
    fn run(mut self, inbox: &Receiver<Job>) {
        while let Ok(job) = inbox.recv() {
            match job {
                Job::Apply(wanted) => {
                    self.wanted = wanted;
                    if self.has_agreed() {
                        self.put();
                    } else {
                        self.say(Access::NotAsked);
                    }
                }
                Job::Allow => {
                    self.keep_answer(true);
                    self.applied = None;
                    self.put();
                }
                // Commands stay: GNOME keeps the keys, and the app still hears what they run.
                Job::Release => {
                    if self.portal.take().is_some() {
                        self.applied = None;
                    }
                }
            }
        }
    }

    fn put(&mut self) {
        if self.applied.as_ref() == Some(&self.wanted) {
            return;
        }
        let texts = NativeText::new(
            self.app
                .state::<AppState>()
                .settings()
                .current()
                .settings
                .language,
        );
        let mut refused = Vec::new();
        let mut shortcuts = Vec::new();
        for (keys, action) in &self.wanted {
            match (keys.parse::<Accelerator>(), named(*action)) {
                (Ok(accelerator), Some((action, name))) => shortcuts.push(Shortcut {
                    action,
                    label: texts.shortcut(name).to_owned(),
                    keys: accelerator,
                }),
                _ => refused.push(keys.clone()),
            }
        }
        let answer = match route() {
            ShortcutRoute::Portal => self.through_portal(&shortcuts),
            ShortcutRoute::Command => self.as_commands(&shortcuts),
        };
        match answer {
            Ok(taken) => {
                refused.extend(self.wanted.iter().filter_map(|(keys, action)| {
                    let (action, _) = named(*action)?;
                    let was_asked = shortcuts.iter().any(|shortcut| shortcut.action == action);
                    (was_asked && !taken.contains(&action)).then(|| keys.clone())
                }));
                self.applied = Some(self.wanted.clone());
                self.say(Access::Full);
            }
            Err(ShortcutError::Refused) => {
                self.keep_answer(false);
                self.say(Access::Denied);
            }
            Err(error) => {
                tracing::error!(%error, "GNOME did not take the shortcuts");
                self.say(Access::NotAsked);
            }
        }
        self.app
            .state::<AppState>()
            .core()
            .set_refused_shortcuts(refused);
    }

    fn through_portal(
        &mut self,
        shortcuts: &[Shortcut],
    ) -> Result<Vec<audie_platform_linux::Action>, ShortcutError> {
        // The old ones first, or GNOME would see each twice.
        self.portal = None;
        if shortcuts.is_empty() {
            return Ok(Vec::new());
        }
        let app = self.app.clone();
        let portal =
            PortalShortcuts::bind(&self.app.config().identifier, shortcuts, move |event| {
                let action = match event.action {
                    audie_platform_linux::Action::Read => Does::Act(Action::Read),
                    audie_platform_linux::Action::ReadScreen => Does::Act(Action::ReadScreen),
                    audie_platform_linux::Action::Dictate => Does::Act(Action::Dictate),
                    audie_platform_linux::Action::DictateTidy => Does::DictateTidy,
                    audie_platform_linux::Action::Pause => Does::Act(Action::Pause),
                    audie_platform_linux::Action::Cancel => Does::Act(Action::Cancel),
                };
                super::press(&app, &app.state::<AppState>(), action, event.pressed);
            })?;
        let taken = portal.bound().iter().map(|bound| bound.action).collect();
        self.portal = Some(portal);
        Ok(taken)
    }

    fn as_commands(
        &self,
        shortcuts: &[Shortcut],
    ) -> Result<Vec<audie_platform_linux::Action>, ShortcutError> {
        let failed = |detail: &str| ShortcutError::Failed {
            detail: detail.to_owned(),
        };
        let program =
            system::program().ok_or_else(|| failed("the app does not know where it is"))?;
        let commands = CustomShortcuts::new(&self.app.config().identifier, &program)
            .ok_or_else(|| failed("the path of the app is not text"))?;
        let mut taken = Vec::new();
        for action in audie_platform_linux::Action::ALL {
            let Some(shortcut) = shortcuts.iter().find(|wanted| wanted.action == action) else {
                commands.remove(action)?;
                continue;
            };
            match commands.set(shortcut) {
                Ok(()) => taken.push(action),
                Err(ShortcutError::Taken) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(taken)
    }

    fn has_agreed(&self) -> bool {
        self.agreed.as_ref().is_some_and(|file| file.exists())
    }

    fn keep_answer(&self, agreed: bool) {
        let Some(file) = &self.agreed else {
            return;
        };
        let kept = if agreed {
            file.parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(file, ""))
        } else {
            std::fs::remove_file(file)
        };
        if let Err(error) = kept {
            tracing::warn!(%error, "the answer about the shortcuts was not kept");
        }
    }

    fn say(&self, access: Access) {
        *self.access.lock().unwrap_or_else(PoisonError::into_inner) = access;
        permissions::refresh(&self.app);
    }
}

/// The one of GNOME, and its name in the catalogs. None is not a shortcut to be kept.
fn named(does: Does) -> Option<(audie_platform_linux::Action, &'static str)> {
    Some(match does {
        Does::Act(Action::Read) => (audie_platform_linux::Action::Read, "read"),
        Does::Act(Action::ReadScreen) => (audie_platform_linux::Action::ReadScreen, "readScreen"),
        Does::Act(Action::Dictate) => (audie_platform_linux::Action::Dictate, "dictate"),
        Does::DictateTidy => (audie_platform_linux::Action::DictateTidy, "dictateTidy"),
        Does::Act(Action::Pause) => (audie_platform_linux::Action::Pause, "pause"),
        Does::Act(Action::Cancel) => return None,
    })
}
