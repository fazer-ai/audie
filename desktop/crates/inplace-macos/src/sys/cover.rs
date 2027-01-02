//! Which of the windows over a text hide it. The list of windows does not say what is drawn in one, and
//! some apps keep a clear one over each window of another app. Where such a window is clear, or lets
//! the mouse through, a click goes to what is behind.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use audie_inplace::space::{AxPoints, Rect};
use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2_app_kit::NSWindow;
use objc2_core_foundation::CGPoint;

use super::windows::main_height;
use crate::host::{Candidate, WindowNumber};

/// How long an answer about the same windows is good for.
const RENEW: Duration = Duration::from_millis(250);

static ANSWERS: Mutex<Answers> = Mutex::new(Answers {
    asked: Vec::new(),
    at: None,
    hide: Vec::new(),
});

struct Answers {
    asked: Vec<WindowNumber>,
    at: Option<Instant>,
    hide: Vec<WindowNumber>,
}

/// The frames of the candidates known to hide what is behind them. A new one is known by the next
/// call: AppKit answers only on the main thread, and nobody waits for it here.
pub(super) fn covering(candidates: Vec<Candidate>) -> Vec<Rect<AxPoints>> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let mut answers = ANSWERS.lock().unwrap_or_else(PoisonError::into_inner);
    let hide = |candidate: &&Candidate| answers.hide.contains(&candidate.window);
    let frames = candidates.iter().filter(hide).map(|c| c.frame).collect();
    let is_known = candidates.iter().map(|c| &c.window).eq(&answers.asked);
    if !is_known || answers.at.is_none_or(|at| at.elapsed() >= RENEW) {
        answers.asked = candidates.iter().map(|c| c.window).collect();
        answers.at = Some(Instant::now());
        DispatchQueue::main().exec_async(move || {
            let Some(main) = MainThreadMarker::new() else {
                return;
            };
            let hide = candidates.iter().filter(|c| takes_a_click(c, main));
            let hide = hide.map(|c| c.window).collect();
            ANSWERS.lock().unwrap_or_else(PoisonError::into_inner).hide = hide;
        });
    }
    frames
}

fn takes_a_click(candidate: &Candidate, main: MainThreadMarker) -> bool {
    let (x, y) = candidate.at;
    let at = CGPoint::new(x, main_height() - y);
    let after = candidate.after.map_or(0, |window| window.0 as isize);
    let hit = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(at, after, main);
    hit == candidate.window.0 as isize
}
