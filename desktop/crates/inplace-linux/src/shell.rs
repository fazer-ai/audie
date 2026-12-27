//! The windows, as GNOME Shell describes them: it is itself an app of the accessibility tree, and
//! the only one that says where every window is and what is over what.

use audie_inplace::gnome::{CoordType, Display, Reading};
use audie_inplace::space::{AtSpi, Rect, Stage};

use crate::host::{Answer, Node, Silence, Tree};

/// How the Shell is called in the tree.
pub(crate) const SHELL: &str = "gnome-shell";

/// The object that holds the windows, the lowest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Windows(Node);

/// What is where, at one moment.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Placed {
    pub(crate) frame: Rect<Stage>,
    /// The windows over it.
    pub(crate) above: Vec<Rect<Stage>>,
}

impl Windows {
    /// The first child of the first child of the Shell's stage, on GNOME 46 to 50. Unnamed on 46.
    pub(crate) fn of(tree: &impl Tree, apps: &[Node]) -> Option<Self> {
        let shell = apps
            .iter()
            .find(|app| tree.app_info(app).is_ok_and(|info| info.name == SHELL))?;
        let first = |node: &Node| tree.children(node).ok()?.into_iter().next();
        let stage = first(shell)?;
        let interface = first(&stage)?;
        first(&interface).map(Self)
    }

    /// The windows, without the wallpaper, which is the lowest one.
    fn all(&self, tree: &impl Tree) -> Answer<Vec<Node>> {
        let mut windows = tree.children(&self.0)?;
        if !windows.is_empty() {
            windows.remove(0);
        }
        Ok(windows)
    }

    /// The highest window that can be the app's, by its size. Called while the user is in the app,
    /// whose window is then over the others of the same size.
    pub(crate) fn find(
        &self,
        tree: &impl Tree,
        reading: Reading,
        app: (f64, f64),
        display_of: impl Fn(&Rect<Stage>) -> Option<Display>,
    ) -> Option<Node> {
        self.all(tree).ok()?.into_iter().rev().find(|window| {
            frame(tree, window).ok().flatten().is_some_and(|frame| {
                display_of(&frame).is_some_and(|display| reading.is_window(app, &frame, &display))
            })
        })
    }

    /// Where `window` is. `None` when it does not show: minimized, on another workspace, or behind
    /// the overview.
    pub(crate) fn place(&self, tree: &impl Tree, window: &Node) -> Answer<Option<Placed>> {
        let all = self.all(tree)?;
        let Some(at) = all.iter().position(|w| w == window) else {
            return Ok(None);
        };
        let Some(own) = frame(tree, window)? else {
            return Ok(None);
        };
        let mut above = Vec::new();
        for other in &all[at + 1..] {
            above.extend(frame(tree, other)?.filter(|r| r.intersects(&own)));
        }
        Ok(Some(Placed { frame: own, above }))
    }
}

/// The frame of a window that shows, its shadow included. A window that closed in between shows
/// nowhere.
fn frame(tree: &impl Tree, window: &Node) -> Answer<Option<Rect<Stage>>> {
    let answer = tree.states(window).and_then(|states| {
        Ok(match states.showing {
            true => Some(on_stage(tree.extents(window, CoordType::Screen)?)),
            false => None,
        })
    });
    match answer {
        Err(Silence::Gone) => Ok(None),
        other => Ok(other?.filter(|frame| !frame.is_empty())),
    }
}

/// The Shell is the one app whose screen is the stage.
fn on_stage(answer: Rect<AtSpi>) -> Rect<Stage> {
    Rect::new(answer.x, answer.y, answer.w, answer.h)
}
