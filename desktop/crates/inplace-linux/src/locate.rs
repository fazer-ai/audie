//! From a text that is about to be read to where it is: the app, the object in focus, the
//! selection in it and the window of it all.

use std::cmp::Reverse;
use std::time::Duration;

use audie_inplace::gnome::{Reading, Toolkit, Windowing};

use crate::host::{Answer, AppInfo, Deadline, Host, Node, Silence};
use crate::letters::Letters;
use crate::selection::placed;
use crate::shell::{SHELL, Windows};
use crate::toolkit::{objects, starts_late, toolkit};

/// How long the first look for a text may take. The reading waits half a second for it, and one
/// that ends later is lost, while one that gives up in time is followed by others.
pub(crate) const FIRST_LOOK: Duration = Duration::from_millis(300);
/// How long each of the others may take. Nothing is on screen meanwhile.
pub(crate) const NEXT_LOOK: Duration = Duration::from_millis(800);

/// How far up from the focus the selection may be: a click on a page can leave the focus on a link
/// inside what is selected.
const HIGHEST: usize = 32;

/// A text that was found.
#[derive(Debug)]
pub(crate) struct Anchor {
    pub(crate) toolkit: Toolkit,
    /// How it says where a word is.
    pub(crate) reading: Reading,
    /// How it says where an object is.
    pub(crate) objects: Reading,
    pub(crate) letters: Letters,
    /// The window as the app describes it.
    pub(crate) frame: Node,
    /// The same window as the Shell does.
    pub(crate) window: Node,
    pub(crate) windows: Windows,
}

/// What a lookup ends with.
#[derive(Debug)]
pub(crate) enum Lookup {
    Found(Box<Anchor>),
    /// The app is busy, or it is a browser that does not describe its page yet, and does soon after
    /// it is asked.
    NotYet,
    NotHere,
}

/// Looks for `text`, selected in the app the user is in. `process` is that app, when the caller
/// knows: it is only looked at first, since a sandboxed app has another number on the bus.
pub(crate) fn locate(
    host: &impl Host,
    process: Option<u32>,
    windowing: Windowing,
    text: &str,
    limit: Duration,
) -> Lookup {
    let deadline = Deadline(host.now() + limit);
    let Ok(apps) = host.apps() else {
        return Lookup::NotHere;
    };
    let Some(windows) = Windows::of(host, &apps) else {
        tracing::debug!("in-place highlight: GNOME Shell does not describe its windows");
        return Lookup::NotHere;
    };
    let (in_use, mut may_come) = in_use(host, &apps, process);
    for InUse { app, frame, .. } in in_use {
        let Some(kind) = toolkit(&app, windowing, host.shell_version()) else {
            continue;
        };
        tracing::debug!(app = %app.name, ?kind, ?windowing, "in-place highlight: looking");
        match selected(host, &frame, text, &deadline) {
            Ok(Some(letters)) => {
                let reading = Reading::of(kind, windowing);
                let window = window_of(host, &windows, &frame, reading);
                return window.map_or(Lookup::NotHere, |window| {
                    Lookup::Found(Box::new(Anchor {
                        toolkit: kind,
                        reading,
                        objects: objects(&app, windowing, reading),
                        letters,
                        frame,
                        window,
                        windows,
                    }))
                });
            }
            Ok(None) => tracing::debug!("in-place highlight: the text is not selected there"),
            Err(silence) => {
                tracing::debug!(?silence, "in-place highlight: the app did not answer");
                may_come |= silence == Silence::TimedOut;
            }
        }
        if starts_late(&app) {
            wake(host, &frame, &deadline);
            may_come = true;
        }
    }
    if may_come {
        Lookup::NotYet
    } else {
        Lookup::NotHere
    }
}

/// A window the text can be in.
struct InUse {
    app: AppInfo,
    frame: Node,
    active: bool,
    asked_for: bool,
}

/// The windows the text can be in, the likeliest first: the active one, then those of `process`.
/// Chromium does not say that its window is active when it was so before it started to describe it,
/// so with none active it is one of Chromium's. Says too whether an app was too busy to be known.
fn in_use(host: &impl Host, apps: &[Node], process: Option<u32>) -> (Vec<InUse>, bool) {
    let own = std::process::id();
    let mut found = Vec::new();
    let mut busy = false;
    for node in apps {
        let number = host.process(node).ok();
        let app = match host.app_info(node) {
            Ok(app) => app,
            Err(silence) => {
                busy |= silence == Silence::TimedOut;
                continue;
            }
        };
        if number == Some(own) || app.name == SHELL {
            continue;
        }
        for frame in host.children(node).unwrap_or_default() {
            if let Ok(states) = host.states(&frame) {
                found.push(InUse {
                    app: app.clone(),
                    frame,
                    active: states.active,
                    asked_for: number.is_some() && number == process,
                });
            }
        }
    }
    let none_active = !found.iter().any(|w| w.active);
    found.retain(|w| w.active || w.asked_for || (none_active && starts_late(&w.app)));
    found.sort_by_key(|w| Reverse((w.active, w.asked_for)));
    (found, busy)
}

/// `text`, when it is what is selected around the focus of `frame`.
fn selected(
    host: &impl Host,
    frame: &Node,
    text: &str,
    deadline: &Deadline,
) -> Answer<Option<Letters>> {
    let mut at = focused(host, frame, deadline)?;
    for _ in 0..HIGHEST {
        let Some(node) = at else { break };
        match placed(host, &node, text, deadline) {
            Ok(Some(letters)) => return Ok(Some(letters)),
            Ok(None) | Err(Silence::Refused) => {}
            Err(silence) => return Err(silence),
        }
        at = host.parent(&node)?;
    }
    Ok(None)
}

/// The object in focus. An app that cannot look for it itself, any one on GTK 4, is walked through.
fn focused(host: &impl Host, frame: &Node, deadline: &Deadline) -> Answer<Option<Node>> {
    match host.find_focused(frame) {
        Ok(Some(node)) => return Ok(Some(node)),
        Err(Silence::TimedOut) => return Err(Silence::TimedOut),
        Ok(None) | Err(Silence::Gone | Silence::Refused) => {}
    }
    let mut ahead = vec![frame.clone()];
    while let Some(node) = ahead.pop() {
        if deadline.passed(host) {
            return Err(Silence::TimedOut);
        }
        let states = host.states(&node)?;
        if states.focused && &node != frame {
            return Ok(Some(node));
        }
        if states.showing || states.active {
            ahead.extend(host.children(&node)?.into_iter().rev());
        }
    }
    Ok(None)
}

/// Asks every object of a page for something Chromium does not know until it turns its complete
/// mode on.
fn wake(host: &impl Host, frame: &Node, deadline: &Deadline) {
    let mut ahead = vec![frame.clone()];
    while let Some(node) = ahead.pop() {
        if deadline.passed(host) || host.poke(&node) == Err(Silence::TimedOut) {
            return;
        }
        ahead.extend(host.children(&node).unwrap_or_default());
    }
}

/// The Shell's window for the app's `frame`.
fn window_of(host: &impl Host, windows: &Windows, frame: &Node, reading: Reading) -> Option<Node> {
    let size = host.extents(frame, reading.ask()).ok()?;
    let (monitors, width) = (host.monitors()?, host.x11_width());
    let window = windows.find(host, reading, (size.w, size.h), |window| {
        monitors.display_of(window, width)
    });
    if window.is_none() {
        tracing::debug!(app = ?size, "in-place highlight: no window of that size");
    }
    window
}
