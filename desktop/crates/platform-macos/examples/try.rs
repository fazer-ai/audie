//! Tries the real thing by hand, since no test can. From `desktop/`:
//!
//! ```text
//! cargo run -p audie-platform-macos --example try -- state
//! cargo run -p audie-platform-macos --example try -- read
//! cargo run -p audie-platform-macos --example try -- screen
//! cargo run -p audie-platform-macos --example try -- picture some.png
//! cargo run -p audie-platform-macos --example try -- around
//! cargo run -p audie-platform-macos --example try -- insert "texto de teste"
//! cargo run -p audie-platform-macos --example try -- ask accessibility
//! cargo run -p audie-platform-macos --example try -- settings microphone
//! ```
//!
//! `read`, `around` and `insert` wait five seconds, to change to another app and select or click.
//! The permission is that of the terminal it runs in. `state` changes nothing and asks nothing.
#![allow(clippy::print_stdout, reason = "it is a program for the terminal")]

#[cfg(target_os = "macos")]
fn main() {
    use objc2_core_foundation::CFRunLoop;

    // The front app and the keyboard layout come from the loop of the main thread, as in the app.
    std::thread::spawn(|| {
        mac::run();
        std::process::exit(0);
    });
    CFRunLoop::run();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("only on macOS");
}

#[cfg(target_os = "macos")]
mod mac {
    use std::thread;
    use std::time::{Duration, Instant};

    use audie_platform::{Permission, Permissions, ScreenReader, SelectionReader, TextInserter};
    use audie_platform_macos::{MacPermissions, MacPlatform, MacScreenReader};
    use audie_user_text::UserText;

    pub fn run() {
        let mut args = std::env::args().skip(1);
        let (command, argument) = (args.next().unwrap_or_default(), args.next());
        match (command.as_str(), argument) {
            ("state", None) => state(),
            ("read", None) => read(),
            ("screen", None) => screen(),
            ("picture", Some(file)) => picture(&file),
            ("warm-up", None) => {
                let started = Instant::now();
                MacScreenReader::warm_up();
                thread::sleep(Duration::from_millis(500));
                picture(&std::env::var("PICTURE").unwrap_or_default());
                println!("{:?} in all", started.elapsed());
            }
            ("around", None) => around(),
            ("insert", Some(text)) => insert(&UserText::new(text)),
            ("ask", Some(name)) => MacPermissions.request(permission(&name)),
            ("settings", Some(name)) => {
                println!("{:?}", MacPermissions.open_settings(permission(&name)));
            }
            _ => println!(
                "state | read | screen | picture <file> | around | insert <text> | ask <what> | settings <what>"
            ),
        }
    }

    fn permission(name: &str) -> Permission {
        match name {
            "microphone" => Permission::Microphone,
            "screen" => Permission::Screen,
            _ => Permission::Accessibility,
        }
    }

    fn state() {
        println!("accessibility: {:?}", MacPermissions.accessibility());
        println!("microphone: {:?}", MacPermissions.microphone());
        println!("screen: {:?}", MacPermissions.screen());
    }

    fn read() {
        wait();
        let started = Instant::now();
        let mac = MacPlatform::new();
        let read = mac.selection_reader().read();
        mac.close();
        println!("took {:?}", started.elapsed());
        match read {
            Ok(selection) => {
                println!("from process {:?}", selection.process);
                println!("{:?}", selection.text.expose());
            }
            Err(error) => println!("{}: {error}", error.code()),
        }
    }

    fn screen() {
        println!("choose a part of the screen, or press Escape");
        let chosen = std::cell::Cell::new(None);
        let read = MacScreenReader.read(&|| false, &|| chosen.set(Some(Instant::now())));
        if let Some(chosen) = chosen.get() {
            println!("took {:?} after the choice", chosen.elapsed());
        }
        match read {
            Ok(Some(read)) => println!("{}", read.text.expose()),
            Ok(None) => println!("gave up"),
            Err(error) => println!("{}: {error}", error.code()),
        }
    }

    fn picture(file: &str) {
        let started = Instant::now();
        let read = std::fs::read(file).map(|png| MacScreenReader::text_in(&png));
        println!("took {:?}", started.elapsed());
        match read {
            Ok(Ok(read)) => {
                println!("{}", read.text.expose());
                let units: Vec<u16> = read.text.expose().encode_utf16().collect();
                for word in read.picture.iter().flat_map(|picture| &picture.words) {
                    let text = units.get(word.range.clone()).map(String::from_utf16_lossy);
                    println!(
                        "{:>5.0} {:>5.0} {:>4.0} x {:<4.0} {}",
                        word.left,
                        word.top,
                        word.width,
                        word.height,
                        text.unwrap_or_default()
                    );
                }
            }
            Ok(Err(error)) => println!("{}: {error}", error.code()),
            Err(error) => println!("{error}"),
        }
    }

    fn around() {
        wait();
        match MacPlatform::new().text_inserter().surroundings() {
            Some(text) => println!("{:?} | {:?}", text.before.expose(), text.after.expose()),
            None => println!("the app does not say, or it is a password"),
        }
    }

    fn insert(text: &UserText) {
        wait();
        let mac = MacPlatform::new();
        let started = Instant::now();
        let inserted = mac.text_inserter().insert(text, None);
        println!("{inserted:?} in {:?}", started.elapsed());
        mac.close();
        println!("the clipboard is back after {:?}", started.elapsed());
    }

    fn wait() {
        println!("go to the other app, five seconds");
        thread::sleep(Duration::from_secs(5));
    }
}
