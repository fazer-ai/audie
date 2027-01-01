//! The bar on this Mac.
//!
//! `cargo run -p audie-overlay-macos --example try -- check` runs the real panel with every pixel
//! clear, so nothing shows, and tells what it takes from the system: focus, memory and time.
//! `-- demo` shows the bar in each of its states, to look at and to click on.
#![allow(clippy::print_stdout, reason = "a program to be read on a terminal")]
#![cfg_attr(
    not(target_os = "macos"),
    allow(unused, reason = "it has nothing to show there")
)]

#[cfg(target_os = "macos")]
fn main() -> std::io::Result<()> {
    mac::run()
}

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
mod mac {
    use std::sync::Arc;
    use std::sync::mpsc::{self, Receiver};
    use std::thread;
    use std::time::Duration;

    use audie_overlay::{
        Bar, BarWindow, Control, Look, Notice, Passage, Picture, PointerSender, Spot, Tone, View,
        Words,
    };
    use audie_overlay_macos::MacBar;
    use dispatch2::run_on_main;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSWorkspace};

    const TEXT: &str = "O texto selecionado é lido em voz alta, e a palavra falada fica marcada. \
        Quando não dá para marcar por cima do aplicativo, ele aparece aqui, com três linhas por \
        vez, e segue a palavra até o fim da leitura.";

    /// The real window, shown nothing.
    struct Clear(MacBar);

    impl BarWindow for Clear {
        fn scale(&self) -> f64 {
            self.0.scale()
        }

        fn show(&mut self, mut picture: Picture, controls: Vec<Control>, spot: Spot) {
            picture.pixels.fill(0);
            self.0.show(picture, controls, spot);
        }

        fn hide(&mut self) {
            self.0.hide();
        }
    }

    pub(super) fn run() -> std::io::Result<()> {
        let Some(main) = MainThreadMarker::new() else {
            return Ok(());
        };
        let app = NSApplication::sharedApplication(main);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        let check = std::env::args().nth(1).as_deref() != Some("demo");
        report("nothing yet");

        let (pointer, events) = audie_overlay::pointer();
        let (clicked, clicks) = mpsc::channel();
        let bar = Bar::start(
            window(check, pointer),
            events,
            Look::default(),
            move |action| {
                println!("{action:?}");
                if clicked.send(()).is_err() {
                    println!("the demo has ended");
                }
            },
        )?;
        thread::spawn(move || {
            wait(1.0);
            if check {
                measure(&bar);
            } else {
                demo(&bar, &clicks);
            }
            std::process::exit(0);
        });
        app.run();
        Ok(())
    }

    fn window(check: bool, pointer: PointerSender) -> Box<dyn BarWindow> {
        let bar = MacBar::new(move |event| pointer.send(event));
        if check {
            Box::new(Clear(bar))
        } else {
            Box::new(bar)
        }
    }

    fn measure(bar: &Bar) {
        report("started");
        let front = front_app();
        bar.show(View::Listening {
            hands_free: false,
            hint: None,
        });
        speak(bar, 3.0);
        report("listening");
        bar.show(reading(Some(passage())));
        wait(1.0);
        report("reading with the text");
        wait(5.0);
        report("the same, 5 s later");
        run_on_main(|main| {
            let app = NSApplication::sharedApplication(main);
            for window in app.windows() {
                println!(
                    "window {}: visible {}, key {}, ignores the mouse {}, level {}, {:?}",
                    window.class(),
                    window.isVisible(),
                    window.isKeyWindow(),
                    window.ignoresMouseEvents(),
                    window.level(),
                    window.frame(),
                );
            }
            println!("the app is active: {}", app.isActive());
        });
        println!("the app in front is the same: {}", front == front_app());
        bar.hide();
        wait(2.0);
        report("hidden");
        wait(5.0);
        report("the same, 5 s later");
    }

    fn demo(bar: &Bar, clicks: &Receiver<()>) {
        for hands_free in [false, true] {
            let hint = hands_free.then(|| "Pode soltar a tecla".to_owned());
            bar.show(View::Listening { hands_free, hint });
            speak(bar, 4.0);
        }
        bar.show(View::Transcribing {
            label: "Transcrevendo".into(),
        });
        wait(3.0);
        bar.show(reading(None));
        wait(3.0);
        bar.show(reading(Some(passage())));
        let mut start = 0;
        for word in TEXT.split_inclusive(' ') {
            bar.word(Some(start..start + word.trim_end().len()));
            start += word.len();
            wait(0.25);
        }
        bar.notice(
            Notice {
                text: "Não foi possível inserir o texto neste aplicativo.".into(),
                tone: Tone::Error,
                copy: Some("Copiar".into()),
            },
            Duration::from_secs(30),
        );
        bar.hide();
        println!("click on the button");
        if clicks.recv_timeout(Duration::from_secs(30)).is_ok() {
            let text = "Copiado".into();
            let copied = Notice {
                text,
                tone: Tone::Done,
                copy: None,
            };
            bar.notice(copied, Duration::from_secs(2));
            wait(3.0);
        }
    }

    fn reading(passage: Option<Passage>) -> View {
        View::Reading {
            paused: false,
            words: passage.map_or(Words::Elsewhere, Words::Open),
        }
    }

    fn passage() -> Passage {
        Passage {
            text: Arc::new(audie_user_text::UserText::new(TEXT)),
            word: Some(2..7),
        }
    }

    fn speak(bar: &Bar, seconds: f64) {
        for step in 0..(seconds * 30.0) as u32 {
            bar.level(0.5 + 0.4 * (f64::from(step) * 0.7).sin() as f32);
            wait(1.0 / 30.0);
        }
    }

    fn wait(seconds: f64) {
        thread::sleep(Duration::from_secs_f64(seconds));
    }

    fn front_app() -> Option<i32> {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|app| app.processIdentifier())
    }

    fn report(when: &str) {
        let (memory, time) = usage();
        println!("{when:24} {memory:6.1} MB  {time:7.1} ms of processor so far");
    }

    /// The memory Activity Monitor shows, in MB, and the processor time, in ms.
    #[allow(unsafe_code, reason = "the system fills a struct in")]
    fn usage() -> (f64, f64) {
        // SAFETY: a struct of integers, for which zero is a value.
        let mut usage: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
        // SAFETY: takes nothing and cannot fail.
        let process = unsafe { libc::getpid() };
        // SAFETY: the pointer is to a struct of the version asked for.
        let answer = unsafe {
            libc::proc_pid_rusage(process, libc::RUSAGE_INFO_V4, (&raw mut usage).cast())
        };
        if answer != 0 {
            return (0.0, 0.0);
        }
        // SAFETY: the same.
        let mut clock: libc::rusage = unsafe { std::mem::zeroed() };
        // SAFETY: the pointer is to a struct that lives through the call.
        unsafe { libc::getrusage(libc::RUSAGE_SELF, &raw mut clock) };
        let ms =
            |time: libc::timeval| time.tv_sec as f64 * 1_000.0 + f64::from(time.tv_usec) / 1_000.0;
        (
            usage.ri_phys_footprint as f64 / 1_048_576.0,
            ms(clock.ru_utime) + ms(clock.ru_stime),
        )
    }
}
