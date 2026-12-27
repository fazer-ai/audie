//! Where the panel goes among the windows.
//!
//! Right above the window of the text, so that whatever covers the text covers the highlight. Windows
//! only takes "after this other window". Asked to put a window at the top of the normal ones for a
//! program that is not in front, it answers that it did and leaves the window below.

use crate::host::Window;

/// What is around the window of the text now.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stack {
    /// The panel is already there.
    pub in_place: bool,
    /// The window over that of the text, the panel aside.
    pub above: Option<Window>,
    /// Which of the two are in the group that is always on top.
    pub source_topmost: bool,
    pub panel_topmost: bool,
}

/// One change to the place of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Out of the windows that are always on top, where an earlier text had it.
    LeaveTopmost,
    After(Window),
    /// Over everything, when nothing is over the text.
    Topmost,
}

/// How the panel gets right above the window of the text, in order.
pub(crate) fn steps(stack: Stack) -> Vec<Step> {
    if stack.in_place {
        return Vec::new();
    }
    let Some(above) = stack.above else {
        return vec![Step::Topmost];
    };
    let leave = stack.panel_topmost && !stack.source_topmost;
    leave
        .then_some(Step::LeaveTopmost)
        .into_iter()
        .chain([Step::After(above)])
        .collect()
}
