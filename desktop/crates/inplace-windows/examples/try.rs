//! Tries the highlight over a real app, since no test can. Copy a text in the app, then in
//! PowerShell:
//!
//! ```text
//! Get-Clipboard -Raw | .\try.exe
//! ```
//!
//! and go back to the app within five seconds, with the text still selected. It is marked word by
//! word, with no sound, at three words a second. With `screen` there is nothing to copy: it marks the
//! text in the part of the screen that is drawn around. Any other argument draws the underline instead
//! of the marker.
#![allow(clippy::print_stdout, reason = "it is a program for the terminal")]

#[cfg(not(target_os = "windows"))]
fn main() {
    println!("only on Windows");
}

#[cfg(target_os = "windows")]
fn main() -> std::io::Result<()> {
    windows::run()
}

#[cfg(target_os = "windows")]
mod windows {
    use std::io::{self, Read};
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant};

    use audie_inplace::palette::HighlightStyle;
    use audie_inplace::{HighlightOptions, ReadingEvent};
    use audie_inplace_windows::{capability, start};
    use audie_platform::{ScreenReader, Selection};
    use audie_platform_windows::WindowsScreenReader;
    use audie_text::markdown::to_display_text;
    use audie_timeline::{
        ChunkTimeline, Granularity, PlaybackState, ReadingEndReason, ReadingEnded, ReadingProgress,
        ReadingSegment, TimedSpan, TimingSource,
    };
    use audie_user_text::UserText;

    /// Samples in a second, and in a word.
    const RATE: u32 = 24_000;
    const WORD: u64 = 8_000;

    pub fn run() -> io::Result<()> {
        println!("{:?}", capability());
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mut options = HighlightOptions::default();
        if args.iter().any(|arg| arg != "screen") {
            options.style = HighlightStyle::Underline;
        }
        let selection = if args.iter().any(|arg| arg == "screen") {
            println!("draw around a text");
            let chosen = || println!("looking for the text");
            match WindowsScreenReader.read(&|| false, &chosen) {
                Ok(Some(selection)) => selection,
                other => {
                    println!("{other:?}");
                    return Ok(());
                }
            }
        } else {
            let mut text = String::new();
            io::stdin().read_to_string(&mut text)?;
            println!("go to the app, five seconds");
            thread::sleep(Duration::from_secs(5));
            Selection::new(UserText::new(text.trim()), None)
        };
        let text = selection.text.expose();
        let begin = Instant::now();
        let highlight = start(options, move |change| {
            println!("{:?}: over the app: {}", begin.elapsed(), change.active);
        })?;
        match &selection.picture {
            Some(picture) => highlight.capture_picture(text, Arc::clone(picture)),
            None => highlight.capture(None, text),
        }
        // The time a voice takes to say the first word.
        thread::sleep(Duration::from_millis(500));
        let shown = to_display_text(text);
        let words = words(&shown);
        let end = words.len() as u64 * WORD;
        highlight.reading(ReadingEvent::Segment(ReadingSegment {
            read_id: 1,
            document_id: 1,
            segment: 0,
            display_text: shown.clone(),
            spoken_from: 0,
            word_highlight: true,
        }));
        highlight.reading(ReadingEvent::Chunk(chunk(&shown, words, end)));
        for played in (0..end).step_by(RATE as usize / 10) {
            highlight.reading(ReadingEvent::Progress(ReadingProgress {
                read_id: 1,
                played,
                sample_rate: RATE,
                state: PlaybackState::Playing,
                latency_samples: 0,
            }));
            thread::sleep(Duration::from_millis(100));
        }
        highlight.reading(ReadingEvent::Ended(ReadingEnded {
            read_id: 1,
            reason: ReadingEndReason::Finished,
        }));
        Ok(())
    }

    fn chunk(text: &str, words: Vec<TimedSpan>, end: u64) -> ChunkTimeline {
        let length = text.encode_utf16().count() as u32;
        ChunkTimeline {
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
            sentences: vec![span(0..length, 0, end, Granularity::Sentence)],
            words,
            fallback: None,
        }
    }

    fn words(text: &str) -> Vec<TimedSpan> {
        let mut at = 0;
        let mut words = Vec::new();
        for piece in text.split_inclusive(char::is_whitespace) {
            let word = piece.trim_end().encode_utf16().count() as u32;
            if word > 0 {
                let start = words.len() as u64 * WORD;
                words.push(span(at..at + word, start, start + WORD, Granularity::Word));
            }
            at += piece.encode_utf16().count() as u32;
        }
        words
    }

    fn span(
        text: std::ops::Range<u32>,
        start: u64,
        end: u64,
        granularity: Granularity,
    ) -> TimedSpan {
        TimedSpan {
            text_start: text.start,
            text_end: text.end,
            start,
            end: Some(end),
            source: TimingSource::Estimated,
            granularity,
        }
    }
}
