//! `fazer-ai-audie --read` asks the running copy to read, and the same for the others. It is also how
//! a system shortcut works where the desktop has no API for global shortcuts (Ubuntu 24.04).

use audie_contract::Trigger;
use tauri::{AppHandle, Manager as _};

use crate::onboarding::{self, Use};
use crate::state::AppState;
use crate::windows;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Request {
    Trigger(Trigger),
    /// Dictates, and the AI goes over the text.
    DictateTidy,
    /// Started by the system at login: stay in the tray.
    Quiet,
    OpenWindow,
}

fn parse(args: &[String]) -> Request {
    args.iter()
        .skip(1)
        .find_map(|arg| match arg.as_str() {
            "--read" => Some(Request::Trigger(Trigger::Read)),
            "--read-screen" => Some(Request::Trigger(Trigger::ReadScreen)),
            "--dictate" => Some(Request::Trigger(Trigger::Dictate)),
            "--dictate-tidy" => Some(Request::DictateTidy),
            "--pause" => Some(Request::Trigger(Trigger::Pause)),
            "--cancel" => Some(Request::Trigger(Trigger::Cancel)),
            "--hidden" => Some(Request::Quiet),
            _ => None,
        })
        .unwrap_or(Request::OpenWindow)
}

/// Windows says it in the middle of whatever the main thread is doing, which may be the window being
/// made: WebView2 takes seconds the first time, and someone who sees nothing opens the app again.
/// Another window made inside that one hangs both, so this waits for its turn in the event loop.
pub(crate) fn from_another_copy(app: &AppHandle, args: Vec<String>) {
    let app = app.clone();
    // From another thread, because from the main one it would run right here.
    std::thread::spawn(move || {
        let main = app.clone();
        if let Err(error) = main.run_on_main_thread(move || handle(&app, &args)) {
            tracing::error!(%error, "nobody took what another copy asked");
        }
    });
}

pub(crate) fn handle(app: &AppHandle, args: &[String]) {
    let request = parse(args);
    let trigger = match request {
        Request::Trigger(trigger) => trigger,
        Request::DictateTidy => Trigger::Dictate,
        Request::Quiet => return,
        Request::OpenWindow => return windows::open_settings(app),
    };
    let wanted = match trigger {
        Trigger::Read => Some(Use::Reading),
        Trigger::ReadScreen => Some(Use::ReadingScreen),
        Trigger::Dictate => Some(Use::Dictation),
        Trigger::Pause | Trigger::Cancel => None,
    };
    if wanted.is_some_and(|wanted| onboarding::takes_over(app, wanted)) {
        return;
    }
    let state = app.state::<AppState>();
    if trigger == Trigger::Dictate {
        state.dictate_asked(request == Request::DictateTidy);
    }
    state.core().trigger(trigger);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Request {
        parse(&args.iter().map(|&arg| arg.to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn the_program_name_is_not_an_argument() {
        assert_eq!(parsed(&["--read"]), Request::OpenWindow);
        assert_eq!(
            parsed(&["audie", "--read"]),
            Request::Trigger(Trigger::Read)
        );
    }

    #[test]
    fn opening_the_app_again_shows_its_window_and_login_does_not() {
        assert_eq!(parsed(&["audie"]), Request::OpenWindow);
        assert_eq!(parsed(&["audie", "--hidden"]), Request::Quiet);
    }
}
