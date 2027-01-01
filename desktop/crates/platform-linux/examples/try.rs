//! What this crate does in the session it runs in, one thing at a time, to be seen by a person.
//!
//! `cargo run -p audie-platform-linux --example try -- <command>`: `state`, `read`, `screen`, `around`, `ask`,
//! `insert <text>`, `bar`, `portal-shortcuts`, `set-shortcut <keys>`, `remove-shortcut`. The ones
//! about another app wait three seconds first, to put it in focus, or what `WAIT` says.
#![allow(
    clippy::print_stdout,
    clippy::unwrap_used,
    reason = "a program to be read in a terminal"
)]

#[cfg(not(target_os = "linux"))]
fn main() {
    println!("only on Linux");
}

#[cfg(target_os = "linux")]
fn main() {
    linux::main();
}

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use std::{env, fs, path::PathBuf, thread};

    use audie_overlay::{BarWindow as _, Picture, Spot};
    use audie_platform::{
        Permission, Permissions as _, ScreenReader as _, SelectionReader as _, TextInserter as _,
    };
    use audie_platform_linux::{
        Action, Consent, ConsentStore, CustomShortcuts, FindLines, LinuxBar, LinuxPlatform,
        LinuxScreenReader, PortalShortcuts, Shortcut, ShortcutRoute, current_session, reads_screen,
    };
    use audie_user_text::UserText;

    const APP: &str = "ai.fazer.audie";

    /// The answer in a file, as the app would keep it.
    struct File(PathBuf);

    impl ConsentStore for File {
        fn load(&self) -> Consent {
            match fs::read_to_string(&self.0).unwrap_or_default().as_str() {
                "" => Consent::NotAsked,
                "denied" => Consent::Denied,
                token => Consent::Granted {
                    token: token.to_owned(),
                },
            }
        }

        fn save(&self, consent: &Consent) {
            let text = match consent {
                Consent::NotAsked => "",
                Consent::Denied => "denied",
                Consent::Granted { token } => token,
            };
            fs::write(&self.0, text).unwrap();
        }
    }

    pub(super) fn main() {
        let mut arguments = env::args().skip(1);
        let command = arguments.next().unwrap_or_default();
        let argument = arguments.next().unwrap_or_default();
        let file = env::temp_dir().join("audie-try-consent");
        let platform = LinuxPlatform::new(APP, Arc::new(File(file)));
        match command.as_str() {
            "state" => {
                println!("session {:?}", current_session());
                println!("shortcuts {:?}", ShortcutRoute::detect());
                println!("typing {:?}", platform.permissions().accessibility());
                println!("microphone {:?}", platform.permissions().microphone());
            }
            "read" => {
                wait();
                let mut reader = platform.selection_reader();
                let (read, time) = timed(|| reader.read());
                let shown = read.map(|read| (read.text.into_exposed(), read.process));
                println!("{shown:?} in {time:?}");
            }
            "screen" => {
                println!("works {}", reads_screen());
                let find: FindLines = Box::new(|picture, _| {
                    println!("{picture:?}");
                    Ok(Some(Vec::new()))
                });
                let start = Instant::now();
                let given_up = || start.elapsed() > Duration::from_secs(20);
                let read =
                    LinuxScreenReader::new(APP, find).read(&given_up, &|| println!("chosen"));
                println!("{read:?} in {:?}", start.elapsed());
            }
            "around" => {
                wait();
                let mut inserter = platform.text_inserter();
                let (around, time) = timed(|| inserter.surroundings());
                let shown =
                    around.map(|sides| (sides.before.into_exposed(), sides.after.into_exposed()));
                println!("{shown:?} in {time:?}");
            }
            "ask" => {
                platform.permissions().request(Permission::Accessibility);
                wait_long();
                println!("typing {:?}", platform.permissions().accessibility());
            }
            "insert" => {
                wait();
                let mut inserter = platform.text_inserter();
                let (done, time) = timed(|| inserter.insert(&UserText::new(argument), None));
                println!("{done:?} in {time:?}");
                platform.close();
                // For the app that reads the clipboard next, while this one still has it.
                wait_long();
            }
            "bar" => bar(),
            "portal-shortcuts" => {
                let bound = PortalShortcuts::bind(APP, &shortcuts(), |event| println!("{event:?}"));
                println!("{:?}", bound.as_ref().map(PortalShortcuts::bound));
                wait_long();
            }
            "set-shortcut" => {
                let shortcut = Shortcut {
                    action: Action::Read,
                    label: "audie: ler a seleção".to_owned(),
                    keys: argument.parse().unwrap(),
                };
                println!("{:?}", custom().set(&shortcut));
                println!("{:?}", custom().keys(Action::Read));
            }
            "remove-shortcut" => println!("{:?}", custom().remove(Action::Read)),
            _ => println!("what to do?"),
        }
    }

    fn bar() {
        let (bar, time) = timed(|| LinuxBar::open(|event| println!("{event:?}")));
        let mut bar = match bar {
            Ok(bar) => bar,
            Err(error) => return println!("no bar: {error:?} in {time:?}"),
        };
        println!("open in {time:?}, scale {}", bar.scale());
        let size = |points: f64| (points * bar.scale()).round() as u32;
        let picture = capsule(size(240.0), size(48.0));
        let spot = match env::var("EDGE").as_deref() {
            Ok("top") => Spot::TOP,
            _ => Spot::BOTTOM,
        };
        let (_, time) = timed(|| bar.show(picture, Vec::new(), spot));
        println!("shown in {time:?}");
        wait_long();
        bar.hide();
        thread::sleep(Duration::from_millis(500));
        println!("hidden");
    }

    /// Half transparent, with round ends that let clicks through.
    fn capsule(width: u32, height: u32) -> Picture {
        let radius = f64::from(height) / 2.0;
        let inside = |x: u32, y: u32| {
            let (x, y) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            let center = x.clamp(radius, f64::from(width) - radius);
            (x - center).hypot(y - radius) <= radius
        };
        let pixels = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                if inside(x, y) {
                    [180, 40, 90, 200]
                } else {
                    [0; 4]
                }
            })
            .collect();
        Picture {
            width,
            height,
            pixels,
        }
    }

    fn shortcuts() -> Vec<Shortcut> {
        [
            (Action::Read, "ctrl+shift+s"),
            (Action::Dictate, "ctrl+alt+d"),
        ]
        .map(|(action, keys)| Shortcut {
            action,
            label: format!("audie {}", action.argument()),
            keys: keys.parse().unwrap(),
        })
        .to_vec()
    }

    fn custom() -> CustomShortcuts {
        CustomShortcuts::new(APP, &env::current_exe().unwrap()).unwrap()
    }

    fn timed<T>(run: impl FnOnce() -> T) -> (T, Duration) {
        let start = Instant::now();
        (run(), start.elapsed())
    }

    fn wait() {
        sleep_for("WAIT", 3.0);
    }

    fn wait_long() {
        sleep_for("STAY", 20.0);
    }

    fn sleep_for(name: &str, usual: f64) {
        let told = env::var(name).ok().and_then(|text| text.parse().ok());
        thread::sleep(Duration::from_secs_f64(told.unwrap_or(usual)));
    }
}
