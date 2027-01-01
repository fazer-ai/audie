//! The picture of all the screen, from the Screenshot portal.
//!
//! Without `interactive`, because GNOME's own tool to choose an area also puts the picture on the
//! clipboard. GNOME asks the person the first time.
//!
//! What happens to a refusal is in [`refusal`](crate::screen::refusal).

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use ashpd::desktop::ResponseError;
use ashpd::desktop::screenshot::Screenshot;
use async_io::Timer;
use audie_platform::PlatformError;
use futures_lite::future;
use zbus::Connection;
use zbus::wire::OwnedVariant;

use super::portal::connect_named;
use crate::screen::refusal::{self, Answers, NO_NAME, unless_refused};
use crate::screen::shot::file_of;

/// How soon it notices that nobody wants the picture any more.
const LOOK: Duration = Duration::from_millis(30);

/// For a picture that was already on its way when the person gave up, or its file would stay behind.
/// A question that is still up takes longer.
const ON_ITS_WAY: Duration = Duration::from_secs(1);

pub(super) enum Shot {
    File(PathBuf),
    /// It came after the person gave up, and has to go.
    Late(PathBuf),
    GivenUp,
}

/// Waits for the person to answer GNOME, for as long as it takes.
pub(super) fn shoot(app_id: &str, is_cancelled: &dyn Fn() -> bool) -> Result<Shot, PlatformError> {
    let store = Store::open(app_id)?;
    let shot = unless_refused(&store, || {
        match zbus::block_on(shot_or_given_up(&store.connection, is_cancelled)) {
            Err(ashpd::Error::Response(ResponseError::Cancelled)) => Ok(Shot::GivenUp),
            shot => shot.map_err(failed),
        }
    });
    store.close();
    shot
}

/// The refusal GNOME keeps, when there is one.
pub(super) fn refusal(app_id: &str) -> Option<PlatformError> {
    let store = Store::open(app_id).ok()?;
    let refusal = refusal::refusal(&store);
    store.close();
    refusal
}

pub(super) fn ask_again(app_id: &str) -> Result<(), PlatformError> {
    let store = Store::open(app_id)?;
    let done = refusal::ask_again(&store);
    store.close();
    done
}

fn failed(error: impl fmt::Display) -> PlatformError {
    PlatformError::Failed {
        detail: format!("the picture of the screen: {error}"),
    }
}

const STORE: &str = "org.freedesktop.impl.portal.PermissionStore";
const STORE_PATH: &str = "/org/freedesktop/impl/portal/PermissionStore";
/// The table and the entry, which have the same name.
const SCREENSHOT: &str = "screenshot";

/// Where GNOME keeps the answers, with the connection the pictures are asked on.
struct Store<'a> {
    connection: Connection,
    names: Vec<&'a str>,
}

impl<'a> Store<'a> {
    fn open(app_id: &'a str) -> Result<Self, PlatformError> {
        let (connection, is_known) = zbus::block_on(connect_named(app_id)).map_err(failed)?;
        let mut names = vec![app_id];
        // Where the portals know the app, the answer with no name is only of others.
        if !is_known {
            names.push(NO_NAME);
        }
        Ok(Self { connection, names })
    }

    /// This takes away a question nobody answered.
    fn close(self) {
        if let Err(error) = zbus::block_on(self.connection.close()) {
            tracing::debug!(%error, "the connection was already closed");
        }
    }
}

impl Answers for Store<'_> {
    fn names(&self) -> &[&str] {
        &self.names
    }

    fn is_refused(&self, name: &str) -> bool {
        let answer = zbus::block_on(self.connection.call_method(
            Some(STORE),
            STORE_PATH,
            Some(STORE),
            "Lookup",
            &(SCREENSHOT, SCREENSHOT),
        ));
        // Nothing was answered yet, which is an error there.
        let Ok(answer) = answer else { return false };
        type Kept = (HashMap<String, Vec<String>>, OwnedVariant);
        let body = answer.body();
        let Ok((answers, _)) = body.deserialize::<Kept>() else {
            return false;
        };
        answers
            .get(name)
            .is_some_and(|answer| answer.iter().any(|word| word == "no"))
    }

    fn forget(&self, name: &str) -> Result<(), PlatformError> {
        zbus::block_on(self.connection.call_method(
            Some(STORE),
            STORE_PATH,
            Some(STORE),
            "DeletePermission",
            &(SCREENSHOT, SCREENSHOT, name),
        ))
        .map(drop)
        .map_err(failed)
    }
}

async fn shot_or_given_up(
    connection: &Connection,
    is_cancelled: &dyn Fn() -> bool,
) -> Result<Shot, ashpd::Error> {
    let mut picture = std::pin::pin!(async {
        let request = Screenshot::request()
            .interactive(false)
            .modal(false)
            .connection(Some(connection.clone()));
        let shot = request.send().await?.response()?;
        Ok::<_, ashpd::Error>(file_of(shot.uri().as_str()))
    });
    let given_up = async {
        while !is_cancelled() {
            Timer::after(LOOK).await;
        }
        Ok(None)
    };
    let no_file = || ashpd::Error::from(std::io::Error::other("the picture is in no file"));
    let came = async { picture.as_mut().await.map(Some) };
    if let Some(file) = future::or(came, given_up).await? {
        return file.map(Shot::File).ok_or_else(no_file);
    }
    let late = async { picture.as_mut().await.ok().flatten() };
    let gone = async {
        Timer::after(ON_ITS_WAY).await;
        None
    };
    Ok(future::or(late, gone)
        .await
        .map_or(Shot::GivenUp, Shot::Late))
}
