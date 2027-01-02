//! What is shown over the other apps: the mark on the word being read, and the bar.
//!
//! The session, the reading and the highlight each tell a part of it, on threads of their own.
//! [`Now`] keeps what they told, and [`Now::view`] is the only place that decides what is up.

use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use audie_contract::{
    Activity, AppStatus, BarPlace, HighlightColor, HighlightStyle, Notice, Settings, Topic, Trigger,
};
use audie_core::{Highlighter, Spoken};
use audie_inplace::palette::{self, Appearance};
use audie_inplace::{HighlightOptions, InPlaceHighlight, ReadingEvent};
use audie_overlay::{Action, Bar, Look, Names, Passage, Side, Spot, Tone, View, Words};
use audie_platform::Selection;
use audie_session::RunId;
use audie_timeline::{
    ChunkTimeline, ReadingEndReason, ReadingEnded, ReadingProgress, ReadingSegment, Utf16Index,
};
use audie_user_text::UserText;
use tauri::{AppHandle, Manager as _};
use tauri_plugin_clipboard_manager::ClipboardExt as _;

use crate::commands::announce;
use crate::native_text::NativeText;
use crate::state::AppState;
use crate::system::{self, Marks};

/// Long enough to read the longest one.
const NOTICE: Duration = Duration::from_secs(6);

pub(crate) struct OverApps {
    /// Empty until it opens, and for good when the system has no place for it. The app works, with
    /// nothing over the others.
    bar: Mutex<Option<Bar>>,
    /// The same.
    marks: Mutex<Option<Marks>>,
    now: Mutex<Now>,
}

impl OverApps {
    /// Opens on a thread: a system can take seconds to answer.
    pub(crate) fn start(app: &AppHandle, settings: &Settings) -> std::io::Result<Arc<Self>> {
        let over_apps = Arc::new(Self {
            bar: Mutex::default(),
            marks: Mutex::default(),
            now: Mutex::new(Now::new(settings)),
        });
        let opening = Arc::clone(&over_apps);
        let app = app.clone();
        std::thread::Builder::new()
            .name("over-apps".to_owned())
            .spawn(move || opening.open(&app))?;
        Ok(over_apps)
    }

    fn open(self: &Arc<Self>, app: &AppHandle) {
        let (mark, look) = {
            let now = self.now();
            (now.mark, now.look)
        };
        let listener = Arc::downgrade(self);
        let marks = system::start_marks(mark, move |change: InPlaceHighlight| {
            if let Some(over_apps) = listener.upgrade() {
                over_apps.change(|now| now.marked(change.read_id, change.active));
            }
        });
        match marks {
            Ok(marks) => *lock(&self.marks) = Some(marks),
            Err(error) => tracing::error!(%error, "reading goes on with no word highlight"),
        }
        if let Some(bar) = open_bar(app, look) {
            *lock(&self.bar) = Some(bar);
        }
        // What happened in the meantime.
        let (mark, look, names) = {
            let now = self.now();
            (now.mark, now.look, now.texts.bar_buttons())
        };
        self.dress(mark, look, names);
        self.change(|_| ());
    }

    fn dress(&self, mark: HighlightOptions, look: Look, names: Names) {
        if let Some(marks) = &*lock(&self.marks) {
            marks.set_options(mark);
        }
        if let Some(bar) = &*lock(&self.bar) {
            bar.look(look);
            bar.names(names);
        }
    }

    pub(crate) fn follow(&self, status: &AppStatus) {
        let notice = self.change(|now| {
            let news = now.follow(status)?;
            now.is_wanted.then(|| now.notice(&news))
        });
        if let (Some(notice), Some(bar)) = (notice, &*lock(&self.bar)) {
            bar.notice(notice, NOTICE);
        }
    }

    pub(crate) fn apply(&self, settings: &Settings) {
        let names = self.change(|now| {
            now.apply(settings);
            now.texts.bar_buttons()
        });
        self.dress(mark(settings), look(settings), names);
    }

    /// How loud the person is.
    pub(crate) fn level(&self, level: f32) {
        if level > 0.0 {
            self.change(|now| now.is_silent = false);
        }
        if let Some(bar) = &*lock(&self.bar) {
            bar.level(level);
        }
    }

    /// Kept until the next one, for the button of a dictation that was not typed.
    pub(crate) fn dictated(&self, text: &UserText) {
        self.now().dictated = Some(text.clone());
    }

    pub(crate) fn has_dictated(&self) -> bool {
        self.now().dictated.is_some()
    }

    pub(crate) fn copy_dictated(&self, app: &AppHandle) {
        let Some(text) = self.now().dictated.clone() else {
            return;
        };
        if let Err(error) = app.clipboard().write_text(text.into_exposed()) {
            tracing::error!(%error, "the dictation was not copied");
        }
    }

    /// What the bar shows is sent with the lock held, so it goes in the order things happened.
    /// Sending does not wait. Where two are locked, `now` comes first.
    fn change<T>(&self, change: impl FnOnce(&mut Now) -> T) -> T {
        let mut now = self.now();
        let answer = change(&mut now);
        if let Some(bar) = &*lock(&self.bar) {
            now.update(bar);
        }
        answer
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        lock(&self.now)
    }

    /// Before the app ends: what was turned on in other apps for the highlight is turned off.
    pub(crate) fn close(&self) {
        let marks = lock(&self.marks).take();
        let bar = lock(&self.bar).take();
        drop((marks, bar));
    }
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

fn open_bar(app: &AppHandle, look: Look) -> Option<Bar> {
    let (pointer, events) = audie_overlay::pointer();
    let window = match system::open_bar(move |event| pointer.send(event)) {
        Ok(window) => window,
        Err(error) => {
            tracing::error!(%error, "there is no window for the bar");
            return None;
        }
    };
    let app = app.clone();
    let act = move |action| act(&app, action);
    Bar::start(window, events, look, act)
        .inspect_err(|error| tracing::error!(%error, "the bar did not start"))
        .ok()
}

/// A click on the bar.
fn act(app: &AppHandle, action: Action) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let core = state.core();
    match action {
        Action::Stop if matches!(core.status().activity, Activity::Reading { .. }) => {
            core.trigger(Trigger::Read);
        }
        Action::Stop => core.trigger(Trigger::Dictate),
        Action::Pause | Action::Resume => core.trigger(Trigger::Pause),
        Action::Cancel => core.trigger(Trigger::Cancel),
        Action::Copy => state.over_apps().copy_dictated(app),
        Action::OpenText => keep_text(app, state.inner(), true),
        Action::CloseText => keep_text(app, state.inner(), false),
    }
}

/// For this reading and the next ones. It is the switch of the settings, which may be on the screen.
fn keep_text(app: &AppHandle, state: &AppState, is_open: bool) {
    match state
        .settings()
        .update(|settings| settings.bar_text = is_open)
    {
        Ok(saved) => {
            state.over_apps().apply(&saved.settings);
            announce(app, Topic::Settings);
        }
        Err(error) => tracing::error!(%error, "the text of the bar stays as it was"),
    }
}

/// The reading tells it here, and it reaches the highlight and the bar.
pub(crate) struct Follow {
    over_apps: Arc<OverApps>,
    reading: Option<RunId>,
}

impl Follow {
    pub(crate) fn new(over_apps: Arc<OverApps>) -> Self {
        Self {
            over_apps,
            reading: None,
        }
    }

    fn tell(&self, event: ReadingEvent) {
        if let Some(marks) = &*lock(&self.over_apps.marks) {
            marks.reading(event);
        }
    }
}

impl Highlighter for Follow {
    fn begin(&mut self, run: RunId, selection: &Selection, display: &UserText) {
        self.reading = Some(run);
        self.over_apps
            .change(|now| now.reading = Some(Reading::new(run.get(), display)));
        if let Some(marks) = &*lock(&self.over_apps.marks) {
            let text = selection.text.expose();
            match &selection.picture {
                Some(picture) => marks.capture_picture(text, Arc::clone(picture)),
                None => marks.capture(selection.process, text),
            }
        }
        self.tell(ReadingEvent::Segment(ReadingSegment {
            read_id: run.get(),
            document_id: run.get(),
            segment: 0,
            display_text: display.expose().to_owned(),
            spoken_from: 0,
            word_highlight: true,
        }));
    }

    fn chunk(&mut self, timeline: &ChunkTimeline) {
        self.tell(ReadingEvent::Chunk(timeline.clone()));
    }

    fn progress(&mut self, progress: &ReadingProgress) {
        self.tell(ReadingEvent::Progress(progress.clone()));
    }

    fn paused_before_sound(&mut self, is_paused: bool) {
        if let Some(run) = self.reading {
            let read_id = run.get();
            self.tell(ReadingEvent::PausedBefore { read_id, is_paused });
        }
    }

    fn show(&mut self, spoken: &Spoken) {
        self.over_apps.change(|now| {
            if let Some(reading) = &mut now.reading {
                reading.show(spoken);
            }
        });
    }

    fn end(&mut self) {
        if let Some(run) = self.reading.take() {
            self.tell(ReadingEvent::Ended(ReadingEnded {
                read_id: run.get(),
                reason: ReadingEndReason::Stopped,
            }));
        }
    }
}

fn mark(settings: &Settings) -> HighlightOptions {
    let highlight = &settings.reading.highlight;
    HighlightOptions {
        enabled: highlight.enabled,
        style: match highlight.style {
            HighlightStyle::Marker => palette::HighlightStyle::Marker,
            HighlightStyle::Underline => palette::HighlightStyle::Underline,
        },
        color: match highlight.color {
            HighlightColor::Blue => palette::HighlightColor::Blue,
            HighlightColor::Yellow => palette::HighlightColor::Yellow,
            HighlightColor::Green => palette::HighlightColor::Green,
            HighlightColor::Pink => palette::HighlightColor::Pink,
            HighlightColor::Orange => palette::HighlightColor::Orange,
            HighlightColor::Purple => palette::HighlightColor::Purple,
        },
    }
}

fn spot(place: BarPlace) -> Spot {
    let (across, down) = match place {
        BarPlace::TopLeft => (Side::Start, Side::Start),
        BarPlace::Top => (Side::Middle, Side::Start),
        BarPlace::TopRight => (Side::End, Side::Start),
        BarPlace::Left => (Side::Start, Side::Middle),
        BarPlace::Right => (Side::End, Side::Middle),
        BarPlace::BottomLeft => (Side::Start, Side::End),
        BarPlace::Bottom | BarPlace::Nowhere => (Side::Middle, Side::End),
        BarPlace::BottomRight => (Side::End, Side::End),
    };
    Spot::new(across, down)
}

fn look(settings: &Settings) -> Look {
    let HighlightOptions { style, color, .. } = mark(settings);
    Look {
        appearance: Appearance::Dark,
        spot: spot(settings.bar),
        reduced_motion: system::reduced_motion(),
        mark: (style, color),
    }
}

struct Now {
    texts: NativeText,
    /// The person wants the bar.
    is_wanted: bool,
    /// With the text being read.
    has_text: bool,
    mark: HighlightOptions,
    look: Look,
    activity: Activity,
    notice: Option<Notice>,
    reading: Option<Reading>,
    dictated: Option<UserText>,
    /// Nothing comes from the microphone. The bar says it beside the meter, and keeps its buttons.
    is_silent: bool,
    /// What the bar has.
    shown: Option<View>,
}

/// The text being read, for when the word cannot be marked where it is.
struct Reading {
    id: u64,
    text: String,
    places: Utf16Index,
    /// The word is marked over the app the text is in.
    is_marked: bool,
    passage: Option<Passage>,
}

impl Reading {
    fn new(id: u64, text: &UserText) -> Self {
        Self {
            id,
            text: text.expose().to_owned(),
            places: Utf16Index::new(text.expose()),
            is_marked: false,
            passage: None,
        }
    }

    /// The bar gets the paragraph, and rolls it as the words go by.
    fn show(&mut self, spoken: &Spoken) {
        let Some(place) = spoken.word.as_ref().or(spoken.sentence.as_ref()) else {
            return;
        };
        let at = self.places.to_byte(place.start);
        let (Some(before), Some(after)) = (self.text.get(..at), self.text.get(at..)) else {
            return;
        };
        let start = before.rfind('\n').map_or(0, |newline| newline + 1);
        // With no word to follow, all the lines of the sentence: the rows of a table.
        let seen = match (&spoken.word, &spoken.sentence) {
            (None, Some(sentence)) => {
                let until = self.places.to_byte(sentence.end);
                let lines = self.text.get(at..until).unwrap_or_default();
                lines.trim_end().len()
            }
            _ => 0,
        };
        let end = after[seen..]
            .find('\n')
            .map_or(self.text.len(), |newline| at + seen + newline);
        let text = &self.text[start..end].replace('\n', " ");
        let text = match &self.passage {
            // The same paragraph keeps its layout.
            Some(passage) if passage.text.expose() == text.as_str() => Arc::clone(&passage.text),
            _ => Arc::new(UserText::new(text.as_str())),
        };
        let word = spoken.word.as_ref().map(|word| {
            let word_end = self.places.to_byte(word.end).min(end);
            at - start..word_end - start
        });
        self.passage = Some(Passage { text, word });
    }
}

impl Now {
    fn new(settings: &Settings) -> Self {
        Self {
            texts: NativeText::new(settings.language),
            is_wanted: settings.bar != BarPlace::Nowhere,
            has_text: settings.bar_text,
            mark: mark(settings),
            look: look(settings),
            activity: Activity::Idle,
            notice: None,
            reading: None,
            dictated: None,
            is_silent: false,
            shown: None,
        }
    }

    fn apply(&mut self, settings: &Settings) {
        self.texts = NativeText::new(settings.language);
        self.is_wanted = settings.bar != BarPlace::Nowhere;
        self.has_text = settings.bar_text;
        self.mark = mark(settings);
        self.look = look(settings);
    }

    fn update(&mut self, bar: &Bar) {
        let view = self.view();
        if view == self.shown {
            return;
        }
        match &view {
            None => bar.hide(),
            Some(view) => match self.shown.as_ref().and_then(|shown| next_word(shown, view)) {
                Some(word) => bar.word(word),
                None => bar.show(view.clone()),
            },
        }
        self.shown = view;
    }

    fn notice(&self, notice: &Notice) -> audie_overlay::Notice {
        let was_typed = notice.code != "insert_failed";
        audie_overlay::Notice {
            text: self.texts.notice(notice).to_owned(),
            tone: Tone::Error,
            copy: (!was_typed && self.dictated.is_some())
                .then(|| self.texts.bar("copy").to_owned()),
        }
    }

    /// The notice, when it is one the person has not seen.
    fn follow(&mut self, status: &AppStatus) -> Option<Notice> {
        self.activity = status.activity;
        if !matches!(status.activity, Activity::Reading { .. }) {
            self.reading = None;
        }
        let is_recording = matches!(status.activity, Activity::Recording { .. });
        self.is_silent &= is_recording;
        if self.notice == status.notice {
            return None;
        }
        self.notice.clone_from(&status.notice);
        let notice = self.notice.as_ref()?;
        if notice.code == "microphone_silent" {
            self.is_silent = is_recording;
            return None;
        }
        Some(notice.clone())
    }

    /// The highlight says whether it is over the text. It may be about a reading that is gone.
    fn marked(&mut self, id: u64, is_marked: bool) {
        if let Some(reading) = self.reading.as_mut().filter(|reading| reading.id == id) {
            reading.is_marked = is_marked;
        }
    }

    fn view(&self) -> Option<View> {
        if !self.is_wanted {
            return None;
        }
        let label = |key| self.texts.bar(key).to_owned();
        Some(match self.activity {
            // The bar would be over what the person is choosing.
            Activity::Idle | Activity::Choosing => return None,
            Activity::Recording { ready: false, .. } => View::Transcribing {
                label: label("openingMicrophone"),
            },
            Activity::Recording { locked, .. } => View::Listening {
                hands_free: locked,
                hint: self.is_silent.then(|| label("noSound")),
            },
            Activity::Transcribing => View::Transcribing {
                label: label("transcribing"),
            },
            Activity::Inserting => View::Inserting {
                label: label("inserting"),
            },
            Activity::Reading {
                speaking: false, ..
            } => View::Transcribing {
                label: label("preparing"),
            },
            Activity::Reading { paused, .. } => View::Reading {
                paused,
                words: self.words(),
            },
        })
    }

    fn words(&self) -> Words {
        let reading = self.reading.as_ref().filter(|reading| !reading.is_marked);
        match reading.and_then(|reading| reading.passage.as_ref()) {
            None => Words::Elsewhere,
            Some(_) if !self.has_text => Words::Closed,
            Some(passage) => Words::Open(passage.clone()),
        }
    }
}

/// The word of `new`, when it is all that changed.
#[allow(
    clippy::option_option,
    reason = "no word is a change too, and None is that more than the word changed"
)]
fn next_word(old: &View, new: &View) -> Option<Option<Range<usize>>> {
    let (
        View::Reading {
            paused: before,
            words: Words::Open(old),
        },
        View::Reading {
            paused,
            words: Words::Open(new),
        },
    ) = (old, new)
    else {
        return None;
    };
    (before == paused && Arc::ptr_eq(&old.text, &new.text)).then(|| new.word.clone())
}

#[cfg(test)]
mod tests {
    use audie_contract::AppError;

    use super::*;

    const TEXT: &str = "Olá, você.\nAté amanhã.";

    fn with_text(bar_text: bool) -> Settings {
        Settings {
            bar_text,
            ..Settings::default()
        }
    }

    fn reading() -> Now {
        let mut now = Now::new(&with_text(true));
        now.follow(&AppStatus {
            activity: Activity::Reading {
                speaking: true,
                paused: false,
            },
            ..AppStatus::default()
        });
        now.reading = Some(Reading::new(1, &UserText::new(TEXT)));
        now
    }

    fn say(now: &mut Now, word: Option<Range<u32>>, sentence: Range<u32>) {
        now.reading.as_mut().unwrap().show(&Spoken {
            word,
            sentence: Some(sentence),
        });
    }

    fn passage(now: &Now) -> Option<(String, Option<String>)> {
        match now.view() {
            Some(View::Reading {
                words: Words::Open(passage),
                ..
            }) => {
                let text = passage.text.expose().to_owned();
                let word = passage.word.map(|word| text[word].to_owned());
                Some((text, word))
            }
            Some(View::Reading { .. }) => None,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_bar_has_the_paragraph_being_read_and_its_word() {
        let mut now = reading();
        say(&mut now, Some(5..9), 0..10);
        assert_eq!(
            passage(&now),
            Some(("Olá, você.".to_owned(), Some("você".to_owned())))
        );
        say(&mut now, None, 11..22);
        assert_eq!(passage(&now), Some(("Até amanhã.".to_owned(), None)));
    }

    #[test]
    fn a_table_with_no_word_to_mark_is_shown_to_the_end_of_what_is_read() {
        let mut now = reading();
        let table = "Azul, 12;\nVerde, 15;\nBranca, 9.\n\nE só.";
        now.reading = Some(Reading::new(1, &UserText::new(table)));
        say(&mut now, None, 0..31);
        let all = "Azul, 12; Verde, 15; Branca, 9.";
        assert_eq!(passage(&now), Some((all.to_owned(), None)));
        // A later part of it.
        say(&mut now, None, 10..31);
        assert_eq!(passage(&now), Some((all[10..].to_owned(), None)));
        say(&mut now, Some(10..15), 0..31);
        assert_eq!(
            passage(&now),
            Some(("Verde, 15;".to_owned(), Some("Verde".to_owned())))
        );
    }

    #[test]
    fn the_text_goes_away_while_the_word_is_marked_over_the_other_app() {
        let mut now = reading();
        say(&mut now, Some(5..9), 0..10);
        now.marked(1, true);
        assert_eq!(passage(&now), None);
        // The news of a reading that is gone says nothing of this one.
        now.marked(0, false);
        assert_eq!(passage(&now), None);
        now.marked(1, false);
        assert!(passage(&now).is_some());
    }

    #[test]
    fn the_text_is_closed_until_the_person_opens_it() {
        let words = |now: &Now| match now.view() {
            Some(View::Reading { words, .. }) => words,
            other => panic!("{other:?}"),
        };
        let mut now = reading();
        now.apply(&Settings::default());
        // Nothing to open yet.
        assert_eq!(words(&now), Words::Elsewhere);
        say(&mut now, Some(5..9), 0..10);
        assert_eq!(words(&now), Words::Closed);
        now.activity = Activity::Reading {
            speaking: true,
            paused: true,
        };
        assert_eq!(words(&now), Words::Closed);
        now.apply(&with_text(true));
        assert!(matches!(words(&now), Words::Open(_)));
        now.apply(&with_text(false));
        now.marked(1, true);
        assert_eq!(words(&now), Words::Elsewhere);
    }

    #[test]
    fn a_new_word_does_not_lay_the_paragraph_out_again() {
        let mut now = reading();
        say(&mut now, Some(0..3), 0..10);
        let first = now.view().unwrap();
        say(&mut now, Some(5..9), 0..10);
        let second = now.view().unwrap();
        assert_eq!(next_word(&first, &second), Some(Some(6..11)));
        say(&mut now, Some(11..14), 11..22);
        assert_eq!(next_word(&second, &now.view().unwrap()), None);
    }

    #[test]
    fn a_notice_is_news_once() {
        let mut now = reading();
        let status = AppStatus {
            notice: Some(Notice {
                code: "insert_failed".to_owned(),
                error: Some(AppError::new("protected_field")),
            }),
            ..AppStatus::default()
        };
        assert!(now.follow(&status).is_some());
        assert!(now.follow(&status).is_none());
        assert!(now.follow(&AppStatus::default()).is_none());
        assert!(now.follow(&status).is_some());
    }

    #[test]
    fn a_silent_microphone_is_a_hint_until_sound_comes() {
        let status = |code: Option<&str>, locked| AppStatus {
            activity: Activity::Recording {
                locked,
                ready: true,
            },
            notice: code.map(|code| Notice {
                code: code.to_owned(),
                error: None,
            }),
            ..AppStatus::default()
        };
        let hint = |now: &Now| match now.view() {
            Some(View::Listening { hint, .. }) => hint,
            other => panic!("{other:?}"),
        };
        let mut now = Now::new(&Settings::default());
        now.follow(&status(None, false));
        assert_eq!(hint(&now), None);
        assert!(
            now.follow(&status(Some("microphone_silent"), false))
                .is_none()
        );
        assert!(hint(&now).is_some_and(|hint| !hint.is_empty()));
        now.is_silent = false;
        now.follow(&status(Some("microphone_silent"), true));
        assert_eq!(hint(&now), None);
    }

    #[test]
    fn only_a_dictation_that_was_not_typed_can_be_copied() {
        let mut now = Now::new(&Settings::default());
        now.dictated = Some(UserText::new("bom dia"));
        let notice = |code: &str| Notice {
            code: code.to_owned(),
            error: None,
        };
        assert!(now.notice(&notice("insert_failed")).copy.is_some());
        assert!(now.notice(&notice("nothing_heard")).copy.is_none());
    }

    #[test]
    fn nothing_shows_when_the_person_does_not_want_the_bar() {
        let mut now = reading();
        now.apply(&Settings {
            bar: BarPlace::Nowhere,
            ..Settings::default()
        });
        assert!(now.view().is_none());
    }
}
