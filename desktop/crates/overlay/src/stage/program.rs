use std::ops::Range;
use std::time::Instant;

use crate::view::{Notice, View, Words};

/// What is on the bar at a moment.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Subject {
    View(View),
    Notice(Notice),
}

impl Subject {
    pub(crate) fn same_kind(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::View(a), Self::View(b)) => same_activity(a, b),
            (Self::Notice(_), Self::Notice(_)) => true,
            _ => false,
        }
    }

    pub(crate) fn word(&self) -> Option<&Range<usize>> {
        match self {
            Self::View(View::Reading {
                words: Words::Open(passage),
                ..
            }) => passage.word.as_ref(),
            _ => None,
        }
    }
}

fn same_activity(a: &View, b: &View) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// The view the caller set, and the notice over it.
#[derive(Debug, Default)]
pub(crate) struct Program {
    view: Option<View>,
    notice: Option<(Notice, Instant)>,
}

impl Program {
    /// A view of another kind is news, and ends the notice. The same kind is the same activity going
    /// on under it.
    pub(crate) fn show(&mut self, view: View) {
        let news = !self
            .view
            .as_ref()
            .is_some_and(|before| same_activity(before, &view));
        if news {
            self.notice = None;
        }
        self.view = Some(view);
    }

    /// A notice stays its time: it usually comes with the end of what it is about.
    pub(crate) fn hide(&mut self) {
        self.view = None;
    }

    pub(crate) fn notice(&mut self, notice: Notice, until: Instant) {
        self.notice = Some((notice, until));
    }

    pub(crate) fn word(&mut self, word: Option<Range<usize>>) {
        if let Some(View::Reading {
            words: Words::Open(passage),
            ..
        }) = &mut self.view
        {
            passage.word = word;
        }
    }

    /// What is on, once the notice whose time has come is gone.
    pub(crate) fn on(&mut self, now: Instant) -> Option<Subject> {
        self.notice.take_if(|(_, until)| *until <= now);
        match (&self.notice, &self.view) {
            (Some((notice, _)), _) => Some(Subject::Notice(notice.clone())),
            (None, Some(view)) => Some(Subject::View(view.clone())),
            (None, None) => None,
        }
    }

    pub(crate) fn listening(&self) -> bool {
        matches!(self.view, Some(View::Listening { .. }))
    }

    /// When what is on changes by itself.
    pub(crate) fn next_change(&self) -> Option<Instant> {
        self.notice.as_ref().map(|(_, until)| *until)
    }
}
