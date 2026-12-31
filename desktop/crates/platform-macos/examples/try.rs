//! Tries the real thing by hand, since no test can. From `desktop/`:
//!
//! ```text
//! cargo run -p audie-platform-macos --example try -- state
//! cargo run -p audie-platform-macos --example try -- read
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

    use audie_platform::{Permission, Permissions, SelectionReader, TextInserter};
    use audie_platform_macos::{MacPermissions, MacPlatform};
    use audie_user_text::UserText;

    pub fn run() {
        let mut args = std::env::args().skip(1);
        let (command, argument) = (args.next().unwrap_or_default(), args.next());
        match (command.as_str(), argument) {
            ("state", None) => state(),
            ("read", None) => read(),
            ("around", None) => around(),
            ("insert", Some(text)) => insert(&UserText::new(text)),
            ("ask", Some(name)) => MacPermissions.request(permission(&name)),
            ("settings", Some(name)) => {
                println!("{:?}", MacPermissions.open_settings(permission(&name)));
            }
            _ => println!("state | read | around | insert <text> | ask <what> | settings <what>"),
        }
    }

    fn permission(name: &str) -> Permission {
        match name {
            "microphone" => Permission::Microphone,
            _ => Permission::Accessibility,
        }
    }

    fn state() {
        println!("accessibility: {:?}", MacPermissions.accessibility());
        println!("microphone: {:?}", MacPermissions.microphone());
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
