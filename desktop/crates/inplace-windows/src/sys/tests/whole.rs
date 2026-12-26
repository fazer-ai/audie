#![allow(unsafe_code, reason = "windows are looked at by handle")]

use std::sync::mpsc;

use audie_inplace::capability::Capability;
use audie_inplace::space::Rect;
use audie_inplace::{HighlightOptions, InPlaceHighlight, ReadingEvent};
use audie_text::markdown::to_display_text;
use audie_timeline::{
    ChunkTimeline, Granularity, PlaybackState, ReadingEndReason, ReadingEnded, ReadingProgress,
    ReadingSegment, TimedSpan, TimingSource,
};
use windows::Win32::UI::WindowsAndMessaging::{GW_HWNDPREV, GetWindow};

use super::super::windows::{state, visible};
use super::hidden::{Hidden, LIMIT, turn, until};
use super::text::locate_in;
use crate::host::Window;
use crate::{capability, start};

const TEXT: &str = "Um dois.";

fn word(range: std::ops::Range<u32>, start: u64) -> TimedSpan {
    TimedSpan {
        text_start: range.start,
        text_end: range.end,
        start,
        end: Some(start + 1_000),
        source: TimingSource::Engine,
        granularity: Granularity::Word,
    }
}

fn paused_at(played: u64) -> ReadingEvent {
    ReadingEvent::Progress(ReadingProgress {
        read_id: 1,
        played,
        sample_rate: 1_000,
        state: PlaybackState::Paused,
        latency_samples: 0,
    })
}

#[test]
fn ui_automation_is_here() {
    assert_eq!(capability(), Capability::Works);
}

#[test]
fn a_reading_is_followed_word_by_word() {
    let _turn = turn();
    let app = Hidden::open("RICHEDIT50W", TEXT);
    let (changed, changes) = mpsc::channel();
    let highlight = start(HighlightOptions::default(), move |change| {
        // The last one may come when the test is over.
        changed.send(change).ok();
    })
    .unwrap();
    let (found, wait) = mpsc::channel();
    let (window, control) = (app.window, app.control);
    highlight.capture_with(TEXT, move |computer, text| {
        let located = locate_in(window, control, computer, text);
        found.send(()).unwrap();
        located
    });
    wait.recv_timeout(LIMIT).unwrap();
    let event = |event| highlight.reading(event);
    event(ReadingEvent::Segment(ReadingSegment {
        read_id: 1,
        document_id: 1,
        segment: 0,
        display_text: to_display_text(TEXT),
        spoken_from: 0,
        word_highlight: true,
    }));
    event(ReadingEvent::Chunk(ChunkTimeline {
        read_id: 1,
        document_id: 1,
        segment: 0,
        chunk: 0,
        revision: 0,
        sample_rate: 1_000,
        start: 0,
        end: Some(2_000),
        text_start: 0,
        text_end: 8,
        sentences: vec![word(0..8, 0)],
        words: vec![word(0..2, 0), word(3..8, 1_000)],
        fallback: None,
    }));
    event(paused_at(500));
    let active = |active| InPlaceHighlight { read_id: 1, active };
    assert_eq!(changes.recv_timeout(LIMIT), Ok(active(true)));

    // SAFETY: the window is alive, and the first one of all is an error.
    let above = || unsafe { GetWindow(app.window.handle(), GW_HWNDPREV) }.map(Window::from);
    let panel = || above().ok().filter(|w| visible(w.handle()) && is_small(*w));
    until("the first word is marked", || panel().is_some());
    let panel = panel().unwrap();
    let first = state(panel).frame.unwrap();
    println!("the first word: {first:?}");

    event(paused_at(1_500));
    until("the second word is marked", || {
        state(panel)
            .frame
            .is_some_and(|f| f.x >= first.max_x() - 6.0 && f.w > first.w)
    });
    println!("the second word: {:?}", state(panel).frame);

    event(ReadingEvent::Ended(ReadingEnded {
        read_id: 1,
        reason: ReadingEndReason::Finished,
    }));
    until("the panel hides", || !visible(panel.handle()));
}

/// The size of a word, which no other window of these tests has.
fn is_small(window: Window) -> bool {
    state(window)
        .frame
        .is_some_and(|f: Rect<_>| f.w < 100.0 && f.h < 60.0)
}
