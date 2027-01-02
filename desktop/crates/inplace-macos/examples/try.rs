//! Tries the highlight by hand over other apps, since no test can. From `desktop/`:
//!
//! ```text
//! cargo run -p audie-inplace-macos --example try -- state
//! cargo run -p audie-inplace-macos --example try -- read
//! cargo run -p audie-inplace-macos --example try -- read underline blue
//! cargo run -p audie-inplace-macos --example try -- screen
//! ```
//!
//! `read` waits five seconds, to change to another app and select a text. Then it goes over the
//! words as if it read them aloud, without a sound, a word every 300 ms. While it goes: scroll, move
//! the window, cover it, switch spaces. `screen` waits for a part of the screen to be drawn around,
//! and does the same over the text in it. The permission is that of the terminal it runs in. `state`
//! changes nothing and asks nothing.
#![allow(clippy::print_stdout, reason = "it is a program for the terminal")]

#[cfg(target_os = "macos")]
fn main() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

    // The panel is drawn by the loop of the main thread, as in the app.
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(main);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    std::thread::spawn(|| {
        mac::run();
        std::process::exit(0);
    });
    app.run();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("only on macOS");
}

#[cfg(target_os = "macos")]
mod mac {
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant};

    use audie_inplace::palette::{HighlightColor, HighlightStyle};
    use audie_inplace::{HighlightOptions, ReadingEvent};
    use audie_inplace_macos::{Highlight, capability, start};
    use audie_platform::{ScreenReader, Selection, SelectionReader};
    use audie_platform_macos::{MacPlatform, MacScreenReader};
    use audie_text::markdown::to_display_text;
    use audie_timeline::{
        ChunkTimeline, Granularity, PlaybackState, ReadingEndReason, ReadingEnded, ReadingProgress,
        ReadingSegment, TimedSpan, TimingSource,
    };

    const READ: u64 = 1;
    /// A millisecond is a sample.
    const RATE: u32 = 1000;
    const WORD: u64 = 300;

    pub fn run() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        match args.first().map(String::as_str) {
            Some("state") => println!("{:?}", capability()),
            Some("read") => read(options(&args)),
            Some("screen") => screen(options(&args)),
            _ => println!("state | read | screen [underline] [blue|green|pink|orange|purple]"),
        }
    }

    fn options(args: &[String]) -> HighlightOptions {
        let has = |name: &str| args.iter().any(|arg| arg == name);
        let color = [
            ("blue", HighlightColor::Blue),
            ("green", HighlightColor::Green),
            ("pink", HighlightColor::Pink),
            ("orange", HighlightColor::Orange),
            ("purple", HighlightColor::Purple),
        ];
        let color = color.into_iter().find(|(name, _)| has(name));
        HighlightOptions {
            enabled: true,
            style: if has("underline") {
                HighlightStyle::Underline
            } else {
                HighlightStyle::Marker
            },
            color: color.map_or(HighlightColor::Yellow, |(_, color)| color),
        }
    }

    fn screen(options: HighlightOptions) {
        println!("draw around a text");
        let chosen = || println!("looking for the text");
        match MacScreenReader.read(&|| false, &chosen) {
            Ok(Some(selection)) => mark(options, &selection),
            Ok(None) => println!("gave up"),
            Err(error) => println!("{}: {error}", error.code()),
        }
    }

    fn read(options: HighlightOptions) {
        println!("{:?}", capability());
        println!("select a text in the other app, five seconds");
        thread::sleep(Duration::from_secs(5));
        let mac = MacPlatform::new();
        let read = mac.selection_reader().read();
        mac.close();
        match read {
            Ok(selection) => mark(options, &selection),
            Err(error) => println!("{}: {error}", error.code()),
        }
    }

    fn mark(options: HighlightOptions, selection: &Selection) {
        let text = selection.text.expose();
        let begin = Instant::now();
        let highlight = start(options, move |change| {
            println!("{:?}: over the app: {}", begin.elapsed(), change.active);
        });
        match highlight {
            Ok(highlight) => {
                match &selection.picture {
                    Some(picture) => highlight.capture_picture(text, Arc::clone(picture)),
                    None => highlight.capture(selection.process, text),
                }
                follow(&highlight, &to_display_text(text));
                // The complete mode of a Chromium app is turned off here.
                drop(highlight);
                println!("done in {:?}", begin.elapsed());
            }
            Err(error) => println!("{error}"),
        }
    }

    /// Sends what the app sends while it reads, at the pace of a voice.
    fn follow(highlight: &Highlight, text: &str) {
        let words = words(text);
        let end = words.len() as u64 * WORD;
        let length = u32::try_from(text.encode_utf16().count()).unwrap_or(u32::MAX);
        highlight.reading(ReadingEvent::Segment(ReadingSegment {
            read_id: READ,
            document_id: READ,
            segment: 0,
            display_text: text.to_owned(),
            spoken_from: 0,
            word_highlight: true,
        }));
        highlight.reading(ReadingEvent::Chunk(ChunkTimeline {
            read_id: READ,
            document_id: READ,
            segment: 0,
            chunk: 0,
            revision: 0,
            sample_rate: RATE,
            start: 0,
            end: Some(end),
            text_start: 0,
            text_end: length,
            sentences: vec![span(0, length, 0, end, Granularity::Sentence)],
            words,
            fallback: None,
        }));
        let begin = Instant::now();
        loop {
            let played = u64::try_from(begin.elapsed().as_millis()).unwrap_or(u64::MAX);
            if played >= end {
                break;
            }
            highlight.reading(ReadingEvent::Progress(ReadingProgress {
                read_id: READ,
                played,
                sample_rate: RATE,
                state: PlaybackState::Playing,
                latency_samples: 0,
            }));
            thread::sleep(Duration::from_millis(100));
        }
        highlight.reading(ReadingEvent::Ended(ReadingEnded {
            read_id: READ,
            reason: ReadingEndReason::Finished,
        }));
    }

    /// The words of a text, one after the other, each as long as the last.
    fn words(text: &str) -> Vec<TimedSpan> {
        let mut at = 0;
        let mut words = Vec::new();
        for piece in text.split_inclusive(char::is_whitespace) {
            let word = piece.trim_end();
            let units = |text: &str| u32::try_from(text.encode_utf16().count()).unwrap_or(0);
            if !word.is_empty() {
                let start = words.len() as u64 * WORD;
                words.push(span(
                    at,
                    at + units(word),
                    start,
                    start + WORD,
                    Granularity::Word,
                ));
            }
            at += units(piece);
        }
        words
    }

    fn span(
        text_start: u32,
        text_end: u32,
        start: u64,
        end: u64,
        granularity: Granularity,
    ) -> TimedSpan {
        TimedSpan {
            text_start,
            text_end,
            start,
            end: Some(end),
            source: TimingSource::Estimated,
            granularity,
        }
    }
}
