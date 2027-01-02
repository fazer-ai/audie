//! Tries the real thing by hand, since no test can. From `desktop/`:
//!
//! ```text
//! cargo run -p audie-platform-windows --example try -- state
//! cargo run -p audie-platform-windows --example try -- read
//! cargo run -p audie-platform-windows --example try -- around
//! cargo run -p audie-platform-windows --example try -- insert "texto de teste"
//! cargo run -p audie-platform-windows --example try -- settings
//! cargo run -p audie-platform-windows --example try -- bar
//! cargo run -p audie-platform-windows --example try -- screen
//! ```
//!
//! `read`, `around` and `insert` wait five seconds, to change to another app and select or click.
//! `bar` shows a rectangle for fifteen seconds: its left half answers to the pointer, and a click on
//! its right half goes to the app below. `state` changes nothing.
//! `screen` reads what is written in the part of the screen that is drawn.
#![allow(clippy::print_stdout, reason = "it is a program for the terminal")]

#[cfg(target_os = "windows")]
fn main() {
    pc::run();
}

#[cfg(not(target_os = "windows"))]
fn main() {
    println!("only on Windows");
}

#[cfg(target_os = "windows")]
mod pc {
    use std::thread;
    use std::time::{Duration, Instant};

    use audie_overlay::{BarWindow, Picture, Spot};
    use audie_platform::{Permission, Permissions, ScreenReader, SelectionReader, TextInserter};
    use audie_platform_windows::{
        WindowsBar, WindowsPermissions, WindowsPlatform, WindowsScreenReader,
    };
    use audie_user_text::UserText;

    pub fn run() {
        let mut args = std::env::args().skip(1);
        let (command, argument) = (args.next().unwrap_or_default(), args.next());
        match (command.as_str(), argument) {
            ("state", None) => println!("microphone: {:?}", WindowsPermissions.microphone()),
            ("read", None) => read(),
            ("around", None) => around(),
            ("insert", Some(text)) => insert(&UserText::new(text)),
            ("settings", None) => {
                println!(
                    "{:?}",
                    WindowsPermissions.open_settings(Permission::Microphone)
                );
            }
            ("bar", None) => bar(),
            ("screen", None) => screen(),
            _ => println!("state | read | around | insert <text> | settings | bar | screen"),
        }
    }

    fn read() {
        wait();
        let started = Instant::now();
        let read = WindowsPlatform::new().selection_reader().read();
        println!("took {:?}", started.elapsed());
        match read {
            Ok(selection) => {
                println!("from process {:?}", selection.process);
                println!("{:?}", selection.text.expose());
            }
            Err(error) => println!("{}: {error}", error.code()),
        }
    }

    fn around() {
        wait();
        match WindowsPlatform::new().text_inserter().surroundings() {
            Some(text) => println!("{:?} | {:?}", text.before.expose(), text.after.expose()),
            None => println!("the app does not say, or it is a password"),
        }
    }

    fn insert(text: &UserText) {
        wait();
        let windows = WindowsPlatform::new();
        let started = Instant::now();
        let inserted = windows.text_inserter().insert(text, None);
        println!("{inserted:?} in {:?}", started.elapsed());
        windows.close();
        println!("the clipboard is back after {:?}", started.elapsed());
    }

    fn screen() {
        let read = WindowsScreenReader.read(&|| false, &|| println!("chosen"));
        match read {
            Ok(Some(read)) => println!("{}", read.text.expose()),
            Ok(None) => println!("nothing was chosen"),
            Err(error) => println!("{}: {error}", error.code()),
        }
    }

    fn bar() {
        let mut bar = match WindowsBar::open(|event| println!("{event:?}")) {
            Ok(bar) => bar,
            Err(error) => return println!("{error}"),
        };
        println!("scale {}", bar.scale());
        let (width, height) = (400, 80);
        // Half of a dark blue, and nothing.
        let row = [[8, 16, 60, 128], [0; 4]]
            .map(|pixel| pixel.repeat(200))
            .concat();
        let picture = Picture {
            width,
            height,
            pixels: row.repeat(80),
        };
        bar.show(picture, Vec::new(), Spot::BOTTOM);
        thread::sleep(Duration::from_secs(15));
        bar.hide();
    }

    fn wait() {
        println!("go to the other app, five seconds");
        thread::sleep(Duration::from_secs(5));
    }
}
