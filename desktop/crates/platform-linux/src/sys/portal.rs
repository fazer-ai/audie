//! The permission to press keys on Wayland, from the RemoteDesktop portal.
//!
//! GNOME shows in its top bar that something controls the computer for as long as a session is open,
//! so one is opened for each text and closed right after.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ashpd::desktop::remote_desktop::{DeviceType, KeyState, RemoteDesktop, SelectDevicesOptions};
use ashpd::desktop::{PersistMode, ResponseError, Session};
use async_io::Timer;
use audie_platform::{Access, PlatformError};
use futures_lite::future;
use zbus::Connection;

use super::xserver::Failure;
use crate::consent::{self, Consent, ConsentStore, Outcome};

/// To open a session the person already allowed. More than this and the system is asking again.
const RESTORE_TIME: Duration = Duration::from_secs(3);

/// For the person to answer.
const ANSWER_TIME: Duration = Duration::from_secs(300);

pub(crate) struct Portal {
    app_id: String,
    store: Arc<dyn ConsentStore>,
    connection: Mutex<Option<Connection>>,
    /// Kept open while the app runs, when the person allowed it for this time only.
    kept: Mutex<Option<Typing>>,
    /// One question or restore at a time: the token is good for one.
    asking: Mutex<()>,
}

/// An open session.
#[derive(Clone)]
pub(crate) struct Typing {
    portal: Arc<RemoteDesktop>,
    session: Arc<Session<RemoteDesktop>>,
}

impl Typing {
    /// `key` is a keysym, which GNOME finds in the layout in use.
    pub(super) fn key(&self, key: u32, down: bool) -> Result<(), Failure> {
        let state = if down {
            KeyState::Pressed
        } else {
            KeyState::Released
        };
        zbus::block_on(self.portal.notify_keyboard_keysym(
            &self.session,
            i32::try_from(key)?,
            state,
            Default::default(),
        ))?;
        Ok(())
    }

    fn close(&self) {
        if let Err(error) = zbus::block_on(self.session.close()) {
            tracing::debug!(%error, "the session was already closed");
        }
    }
}

impl Portal {
    pub(crate) fn new(app_id: String, store: Arc<dyn ConsentStore>) -> Self {
        Self {
            app_id,
            store,
            connection: Mutex::default(),
            kept: Mutex::default(),
            asking: Mutex::default(),
        }
    }

    pub(crate) fn access(&self) -> Access {
        consent::access(&self.store.load(), self.kept().is_some())
    }

    /// Asks the person, and returns when they answer. Whatever was allowed before is asked again.
    pub(crate) fn ask(&self) -> Result<(), PlatformError> {
        let _alone = self.asking.lock().unwrap_or_else(PoisonError::into_inner);
        let (outcome, typing) = self.start(None, ANSWER_TIME)?;
        self.store.save(&outcome.to_remember());
        // Whatever the answer is, it takes the place of the one before.
        let keep = matches!(outcome, Outcome::Allowed { token: None });
        let (kept, over) = if keep { (typing, None) } else { (None, typing) };
        let before = self.keep(kept);
        for typing in [over, before].into_iter().flatten() {
            typing.close();
        }
        Ok(())
    }

    /// The keys did not go: the person or the system ended the session, and the next time asks for
    /// the permission again instead of failing for as long as the app runs.
    pub(super) fn forget(&self) {
        if let Some(typing) = self.keep(None) {
            typing.close();
        }
    }

    /// Gives the one that was kept.
    fn keep(&self, typing: Option<Typing>) -> Option<Typing> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *kept, typing)
    }

    /// Never asks: with no permission it fails, and a question that shows up all the same, because
    /// the system lost the permission, is taken away.
    pub(super) fn open(&self) -> Result<Typing, PlatformError> {
        if let Some(typing) = self.kept() {
            return Ok(typing);
        }
        let _alone = self.asking.lock().unwrap_or_else(PoisonError::into_inner);
        let Consent::Granted { token } = self.store.load() else {
            return Err(PlatformError::NotAllowed);
        };
        let (outcome, typing) = self.start(Some(&token), RESTORE_TIME)?;
        self.store.save(&outcome.to_remember());
        typing.ok_or(PlatformError::NotAllowed)
    }

    pub(super) fn close(&self, typing: Typing) {
        if self.kept().is_none() {
            typing.close();
        }
    }

    fn kept(&self) -> Option<Typing> {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn start(
        &self,
        token: Option<&str>,
        patience: Duration,
    ) -> Result<(Outcome, Option<Typing>), PlatformError> {
        zbus::block_on(async {
            let connection = self.connected().await?;
            start(connection, token, patience).await
        })
        .map_err(|error| {
            *self
                .connection
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = None;
            PlatformError::Failed {
                detail: format!("the portal: {error}"),
            }
        })
    }

    async fn connected(&self) -> Result<Connection, ashpd::Error> {
        let kept = self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(connection) = kept {
            return Ok(connection);
        }
        let connection = connect(&self.app_id).await?;
        *self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(connection.clone());
        Ok(connection)
    }
}

/// A connection the portals know as the app's, on a system where they ask.
pub(super) async fn connect(app_id: &str) -> Result<Connection, ashpd::Error> {
    Ok(connect_named(app_id).await?.0)
}

/// The same, and whether they know which app it is. Those of Ubuntu 24.04 cannot be told.
pub(super) async fn connect_named(app_id: &str) -> Result<(Connection, bool), ashpd::Error> {
    let connection = Connection::session().await?;
    let app = ashpd::AppID::try_from(app_id)?;
    let named = ashpd::register_host_app_with_connection(connection.clone(), app).await;
    if let Err(error) = &named {
        tracing::debug!(%error, "the portals do not know which app this is");
    }
    Ok((connection, named.is_ok()))
}

async fn start(
    connection: Connection,
    token: Option<&str>,
    patience: Duration,
) -> Result<(Outcome, Option<Typing>), ashpd::Error> {
    let portal = RemoteDesktop::with_connection(connection).await?;
    let session = portal.create_session(Default::default()).await?;
    let options = SelectDevicesOptions::default()
        .set_devices(DeviceType::KEYBOARD)
        .set_persist_mode(PersistMode::ExplicitlyRevoked)
        .set_restore_token(token);
    let started = async {
        portal.select_devices(&session, options).await?.response()?;
        portal
            .start(&session, None, Default::default())
            .await?
            .response()
            .map(Some)
    };
    let late = async {
        Timer::after(patience).await;
        Ok(None)
    };
    let outcome = match future::or(started, late).await {
        Ok(Some(given)) if given.devices().contains(DeviceType::KEYBOARD) => Outcome::Allowed {
            token: given.restore_token().map(ToOwned::to_owned),
        },
        Ok(Some(_)) | Err(ashpd::Error::Response(ResponseError::Cancelled)) => Outcome::Refused,
        Ok(None) => Outcome::Unanswered,
        Err(error) => {
            close_quietly(&session).await;
            return Err(error);
        }
    };
    if matches!(outcome, Outcome::Allowed { .. }) {
        let typing = Typing {
            portal: Arc::new(portal),
            session: Arc::new(session),
        };
        return Ok((outcome, Some(typing)));
    }
    // This also takes the question away.
    close_quietly(&session).await;
    Ok((outcome, None))
}

async fn close_quietly(session: &Session<RemoteDesktop>) {
    if let Err(error) = session.close().await {
        tracing::debug!(%error, "the session was already closed");
    }
}
