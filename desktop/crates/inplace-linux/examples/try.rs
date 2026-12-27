//! Tries the real thing by hand, since no test can. From `desktop/`:
//!
//! ```text
//! cargo run -p audie-inplace-linux --example try -- state
//! xclip -o | cargo run -p audie-inplace-linux --example try -- read
//! xclip -o | cargo run -p audie-inplace-linux --example try -- read lazy
//! ```
//!
//! `read` takes a text from the standard input, which has to be what is selected in the app in
//! focus, and follows it with no sound. With a word it stops on it for 20 seconds.
//! `RUST_LOG=debug` says what the lookup found. It changes nothing, but `state` and `read` may start XWayland.
#![allow(clippy::print_stdout, reason = "it is a program for the terminal")]

#[cfg(not(target_os = "linux"))]
fn main() {
    println!("only on Linux");
}

#[cfg(target_os = "linux")]
fn main() -> std::io::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("state") => println!("{:?}", audie_inplace_linux::capability()),
        Some("read") => read::run(args.next().as_deref())?,
        _ => println!("state or read [word]"),
    }
    Ok(())
}

#[cfg(target_os = "linux")]
mod read {
    use std::io::{self, Read as _};
    use std::thread;
    use std::time::{Duration, Instant};

    use audie_inplace::{HighlightOptions, ReadingEvent};
    use audie_text::markdown::to_display_text;
    use audie_timeline::{
        ChunkTimeline, Granularity, PlaybackState, ReadingEndReason, ReadingEnded, ReadingProgress,
        ReadingSegment, TimedSpan, TimingSource,
    };

    const RATE: u32 = 1000;
    /// What a word takes, in thousandths of a second.
    const WORD: u64 = 300;
    const HOLD: Duration = Duration::from_secs(20);

    pub fn run(stop_at: Option<&str>) -> io::Result<()> {
        let mut selection = String::new();
        io::stdin().read_to_string(&mut selection)?;
        let text = to_display_text(&selection);
        let words = words(&text);
        let started = Instant::now();
        let highlight = audie_inplace_linux::start(HighlightOptions::default(), move |change| {
            println!("{:?} active {}", started.elapsed(), change.active);
        })?;
        highlight.capture(None, &selection);
        highlight.reading(ReadingEvent::Segment(ReadingSegment {
            read_id: 1,
            document_id: 1,
            segment: 0,
            display_text: text.clone(),
            spoken_from: 0,
            word_highlight: true,
        }));
        let end = words.len() as u64 * WORD;
        let length = text.encode_utf16().count() as u32;
        highlight.reading(ReadingEvent::Chunk(ChunkTimeline {
            read_id: 1,
            document_id: 1,
            segment: 0,
            chunk: 0,
            revision: 0,
            sample_rate: RATE,
            start: 0,
            end: Some(end),
            text_start: 0,
            text_end: length,
            sentences: vec![span(0, length, 0, end, Granularity::Sentence)],
            words: words.clone(),
            fallback: None,
        }));
        let units: Vec<u16> = text.encode_utf16().collect();
        let stop = stop_at.and_then(|word| {
            words.iter().find(|w| {
                String::from_utf16_lossy(&units[w.text_start as usize..w.text_end as usize]) == word
            })
        });
        let progress = |state, position| {
            highlight.reading(ReadingEvent::Progress(ReadingProgress {
                read_id: 1,
                played: position,
                sample_rate: RATE,
                state,
                latency_samples: 0,
            }));
        };
        if let Some(word) = stop {
            progress(PlaybackState::Paused, word.start + 1);
            thread::sleep(HOLD);
        } else {
            // The highlight only trusts a position for a moment.
            for position in (0..end).step_by(100) {
                progress(PlaybackState::Playing, position);
                thread::sleep(Duration::from_millis(100));
            }
        }
        highlight.reading(ReadingEvent::Ended(ReadingEnded {
            read_id: 1,
            reason: ReadingEndReason::Finished,
        }));
        Ok(())
    }

    fn span(from: u32, to: u32, start: u64, end: u64, granularity: Granularity) -> TimedSpan {
        TimedSpan {
            text_start: from,
            text_end: to,
            start,
            end: Some(end),
            source: TimingSource::Engine,
            granularity,
        }
    }

    /// The words of the text, one after the other in time.
    fn words(text: &str) -> Vec<TimedSpan> {
        let mut found = Vec::new();
        let mut at = 0;
        for piece in text.split_inclusive(char::is_whitespace) {
            let length = piece.trim_end().encode_utf16().count() as u32;
            if length > 0 {
                let start = found.len() as u64 * WORD;
                found.push(span(
                    at,
                    at + length,
                    start,
                    start + WORD,
                    Granularity::Word,
                ));
            }
            at += piece.encode_utf16().count() as u32;
        }
        found
    }
}
