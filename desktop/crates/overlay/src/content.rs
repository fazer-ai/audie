//! Where each thing of a view goes, in points from the top left corner of the bar.

use std::ops::Range;
use std::sync::Arc;

use crate::stage::{METER_BARS, Subject};
use crate::text::{Block, Fonts, Limit, TextStyle};
use crate::view::{Action, Names, Notice, Passage, Tone, View, Words};
use crate::window::{Area, Control};

pub(crate) const BAR_HEIGHT: f32 = 36.0;
pub(crate) const RADIUS: f32 = 18.0;
/// The lines of a passage seen at once.
pub(crate) const PASSAGE_LINES: usize = 3;
pub(crate) const METER_BAR: f32 = 3.0;

const LABEL: TextStyle = TextStyle {
    size: 13.0,
    line_height: 18.0,
    weight: 500,
};
const PASSAGE: TextStyle = TextStyle {
    size: 14.0,
    line_height: 21.0,
    weight: 400,
};
const LABEL_WIDTH: f32 = 320.0;
const PASSAGE_WIDTH: f32 = 380.0;
const SHORT_PASSAGE_WIDTH: f32 = 160.0;
const ICON: f32 = 16.0;
const BUTTON: f32 = 24.0;
/// From the round end of the bar to a button, which is round too, and to anything else.
const END_BUTTON: f32 = 6.0;
const END: f32 = 14.0;
const GAP: f32 = 9.0;
const TIGHT: f32 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Icon {
    Microphone,
    Voice,
    Check,
    Warning,
    Cross,
    Stop,
    Pause,
    Play,
    Text,
    Fold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tint {
    Muted,
    Accent,
    Success,
    Error,
}

pub(crate) enum Item {
    Icon(Icon, Tint, Area),
    Label(Block, Area),
    Meter(Area),
    /// Three dots that say the work goes on.
    Dots(Area),
    Button(Button),
    /// A hairline between the text and the buttons.
    Rule(Area),
    Passage(PassageArea),
}

pub(crate) struct Button {
    pub action: Action,
    pub face: Face,
    pub area: Area,
}

pub(crate) enum Face {
    Quiet(Icon),
    /// The one the person is most likely after.
    Strong(Icon),
    Label(Block),
}

pub(crate) struct PassageArea {
    pub block: Arc<Block>,
    pub area: Area,
}

impl PassageArea {
    /// The first line to show for a word to be on the second one, or `None` for a word that is not in
    /// the text.
    pub(crate) fn first_line(&self, word: &Range<usize>) -> Option<usize> {
        let line = self.block.marks(word).first()?.line;
        let last = self.block.lines.saturating_sub(PASSAGE_LINES);
        Some(line.saturating_sub(1).min(last))
    }
}

/// A view laid out for one scale. It holds until the view or the scale changes.
pub(crate) struct Content {
    pub width: f32,
    pub height: f32,
    pub items: Vec<Item>,
}

impl Content {
    /// `before` is what was laid out for the same scale: a passage that did not change is not set
    /// again.
    pub(crate) fn new(
        subject: &Subject,
        fonts: &mut Fonts,
        scale: f32,
        before: Option<(&Subject, &Self)>,
    ) -> Self {
        let mut row = Row::new();
        match subject {
            Subject::Notice(notice) => row.notice(notice, fonts, scale),
            Subject::View(View::Listening { hands_free, hint }) => {
                row.listening(*hands_free, hint.as_deref(), fonts, scale);
            }
            Subject::View(View::Transcribing { label }) => {
                row.working(label, fonts, scale);
                row.gap(GAP);
                row.icon_button(Action::Cancel, Face::Quiet(Icon::Cross));
                row.gap(END_BUTTON);
            }
            Subject::View(View::Inserting { label }) => {
                row.working(label, fonts, scale);
                row.gap(END);
            }
            Subject::View(View::Reading { paused, words }) => {
                let (block, fold) = match words {
                    Words::Elsewhere => (None, None),
                    Words::Closed => (None, Some((Action::OpenText, Icon::Text))),
                    Words::Open(passage) => {
                        let block = before
                            .and_then(|(subject, content)| content.passage_of(subject, passage))
                            .unwrap_or_else(|| set(passage, fonts, scale));
                        (Some(block), Some((Action::CloseText, Icon::Fold)))
                    }
                };
                row.reading(*paused, block, fold, scale);
            }
        }
        row.end()
    }

    pub(crate) fn passage(&self) -> Option<&PassageArea> {
        self.items.iter().find_map(|item| match item {
            Item::Passage(passage) => Some(passage),
            _ => None,
        })
    }

    pub(crate) fn button_at(&self, x: f32, y: f32) -> Option<Action> {
        self.items.iter().find_map(|item| match item {
            Item::Button(button) if button.area.contains(x, y) => Some(button.action),
            _ => None,
        })
    }

    /// The buttons in a picture that has the content at `origin`.
    pub(crate) fn controls(
        &self,
        subject: &Subject,
        names: &Names,
        origin: (f32, f32),
        scale: f32,
    ) -> Vec<Control> {
        let buttons = self.items.iter().filter_map(|item| match item {
            Item::Button(button) => Some(button),
            _ => None,
        });
        buttons
            .map(|Button { action, area, .. }| Control {
                action: *action,
                name: name(*action, subject, names).to_owned(),
                area: Area {
                    x: origin.0 + area.x * scale,
                    y: origin.1 + area.y * scale,
                    width: area.width * scale,
                    height: area.height * scale,
                },
            })
            .collect()
    }

    fn passage_of(&self, subject: &Subject, wanted: &Passage) -> Option<Arc<Block>> {
        let Subject::View(View::Reading {
            words: Words::Open(passage),
            ..
        }) = subject
        else {
            return None;
        };
        (passage.text == wanted.text)
            .then(|| self.passage().map(|passage| Arc::clone(&passage.block)))
            .flatten()
    }
}

fn name<'a>(action: Action, subject: &'a Subject, names: &'a Names) -> &'a str {
    match action {
        Action::Stop if matches!(subject, Subject::View(View::Listening { .. })) => &names.finish,
        Action::Stop => &names.stop,
        Action::Pause => &names.pause,
        Action::Resume => &names.resume,
        Action::OpenText => &names.open_text,
        Action::CloseText => &names.close_text,
        Action::Cancel => &names.cancel,
        Action::Copy => match subject {
            Subject::Notice(notice) => notice.copy.as_deref().unwrap_or_default(),
            Subject::View(_) => "",
        },
    }
}

fn set(passage: &Passage, fonts: &mut Fonts, scale: f32) -> Arc<Block> {
    let limit = Limit {
        width: PASSAGE_WIDTH,
        lines: None,
    };
    Arc::new(Block::new(
        fonts,
        passage.text.expose(),
        PASSAGE,
        limit,
        scale,
    ))
}

fn label(text: &str, lines: usize, fonts: &mut Fonts, scale: f32) -> Block {
    let limit = Limit {
        width: LABEL_WIDTH,
        lines: Some(lines),
    };
    Block::new(fonts, text, LABEL, limit, scale)
}

/// Things side by side, each in the middle of the height.
struct Row {
    x: f32,
    height: f32,
    items: Vec<Item>,
}

impl Row {
    fn new() -> Self {
        Self {
            x: 0.0,
            height: BAR_HEIGHT,
            items: Vec::new(),
        }
    }

    fn end(self) -> Content {
        Content {
            // Even, so the middle of the bar is between two points and nothing in it is blurred.
            width: (self.x / 2.0).ceil() * 2.0,
            height: self.height,
            items: self.items,
        }
    }

    fn gap(&mut self, width: f32) {
        self.x += width;
    }

    fn area(&mut self, width: f32, height: f32) -> Area {
        let area = Area {
            x: self.x,
            y: (self.height - height) / 2.0,
            width,
            height,
        };
        self.x += width;
        area
    }

    fn icon(&mut self, icon: Icon, tint: Tint) {
        let area = self.area(ICON, ICON);
        self.items.push(Item::Icon(icon, tint, area));
    }

    fn icon_button(&mut self, action: Action, face: Face) {
        let area = self.area(BUTTON, BUTTON);
        self.items.push(Item::Button(Button { action, face, area }));
    }

    fn label(&mut self, block: Block, scale: f32) {
        let area = self.area(
            (block.width / scale).ceil(),
            block.lines as f32 * block.line_height / scale,
        );
        self.items.push(Item::Label(block, area));
    }

    fn listening(&mut self, hands_free: bool, hint: Option<&str>, fonts: &mut Fonts, scale: f32) {
        if hands_free {
            self.gap(END_BUTTON);
            self.icon_button(Action::Cancel, Face::Quiet(Icon::Cross));
        } else {
            self.gap(END);
            self.icon(Icon::Microphone, Tint::Accent);
        }
        self.gap(GAP);
        let meter = self.area(METER_BARS as f32 * METER_BAR * 2.0 - METER_BAR, 20.0);
        self.items.push(Item::Meter(meter));
        if let Some(hint) = hint {
            self.gap(GAP);
            self.label(label(hint, 1, fonts, scale), scale);
        }
        if hands_free {
            self.gap(GAP);
            self.icon_button(Action::Stop, Face::Strong(Icon::Stop));
            self.gap(END_BUTTON);
        } else {
            self.gap(END);
        }
    }

    fn working(&mut self, text: &str, fonts: &mut Fonts, scale: f32) {
        self.gap(END);
        let dots = self.area(19.0, 5.0);
        self.items.push(Item::Dots(dots));
        self.gap(GAP);
        self.label(label(text, 1, fonts, scale), scale);
    }

    fn reading(
        &mut self,
        paused: bool,
        passage: Option<Arc<Block>>,
        fold: Option<(Action, Icon)>,
        scale: f32,
    ) {
        self.gap(END);
        if let Some(block) = passage {
            let line_height = block.line_height / scale;
            let height = block.lines.clamp(1, PASSAGE_LINES) as f32 * line_height;
            self.height = BAR_HEIGHT.max(height + 2.0 * 11.0);
            // Only a text of one line is narrower, so the bar does not change its size at each segment.
            let width = if block.lines > 1 {
                PASSAGE_WIDTH
            } else {
                (block.width / scale).ceil().max(SHORT_PASSAGE_WIDTH)
            };
            let area = self.area(width, height);
            self.items.push(Item::Passage(PassageArea { block, area }));
            self.gap(GAP);
            let rule = self.area(1.0, self.height - 2.0 * 11.0);
            self.items.push(Item::Rule(rule));
            self.gap(TIGHT);
        } else {
            self.icon(Icon::Voice, if paused { Tint::Muted } else { Tint::Accent });
        }
        self.gap(TIGHT * 2.0);
        // First, so the other two stay where they are at the end of the bar.
        if let Some((action, icon)) = fold {
            self.icon_button(action, Face::Quiet(icon));
            self.gap(TIGHT);
        }
        if paused {
            self.icon_button(Action::Resume, Face::Quiet(Icon::Play));
        } else {
            self.icon_button(Action::Pause, Face::Quiet(Icon::Pause));
        }
        self.gap(TIGHT);
        self.icon_button(Action::Stop, Face::Quiet(Icon::Stop));
        self.gap(END_BUTTON);
    }

    fn notice(&mut self, notice: &Notice, fonts: &mut Fonts, scale: f32) {
        let text = label(&notice.text, 2, fonts, scale);
        if text.lines > 1 {
            self.height = text.lines as f32 * text.line_height / scale + 2.0 * 10.0;
        }
        self.gap(END - 1.0);
        match notice.tone {
            Tone::Done => self.icon(Icon::Check, Tint::Success),
            Tone::Error => self.icon(Icon::Warning, Tint::Error),
        }
        self.gap(GAP - 1.0);
        self.label(text, scale);
        if let Some(copy) = &notice.copy {
            let text = label(copy, 1, fonts, scale);
            self.gap(GAP + TIGHT);
            let area = self.area((text.width / scale).ceil() + 20.0, BUTTON);
            self.items.push(Item::Button(Button {
                action: Action::Copy,
                face: Face::Label(text),
                area,
            }));
            self.gap(END_BUTTON);
        } else {
            self.gap(END);
        }
    }
}

#[cfg(test)]
mod tests {
    use audie_user_text::UserText;

    use super::*;

    fn lay_out(view: View) -> Content {
        Content::new(&Subject::View(view), &mut Fonts::load(), 2.0, None)
    }

    fn actions(content: &Content) -> Vec<Action> {
        content
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Button(button) => Some(button.action),
                _ => None,
            })
            .collect()
    }

    fn reading(text: &str) -> View {
        View::Reading {
            paused: false,
            words: Words::Open(Passage {
                text: Arc::new(UserText::new(text)),
                word: None,
            }),
        }
    }

    #[test]
    fn buttons_show_only_where_they_mean_something() {
        let held = View::Listening {
            hands_free: false,
            hint: None,
        };
        let free = View::Listening {
            hands_free: true,
            hint: None,
        };
        let label = String::from("Transcrevendo");
        let reading = |paused| View::Reading {
            paused,
            words: Words::Elsewhere,
        };
        let closed = View::Reading {
            paused: true,
            words: Words::Closed,
        };
        for (view, expected) in [
            (held, vec![]),
            (free, vec![Action::Cancel, Action::Stop]),
            (
                View::Transcribing {
                    label: label.clone(),
                },
                vec![Action::Cancel],
            ),
            (View::Inserting { label }, vec![]),
            (reading(false), vec![Action::Pause, Action::Stop]),
            (reading(true), vec![Action::Resume, Action::Stop]),
            (closed, vec![Action::OpenText, Action::Resume, Action::Stop]),
            (
                self::reading("o texto"),
                vec![Action::CloseText, Action::Pause, Action::Stop],
            ),
        ] {
            assert_eq!(actions(&lay_out(view)), expected);
        }
    }

    #[test]
    fn a_button_answers_inside_its_area_only() {
        let content = lay_out(View::Reading {
            paused: false,
            words: Words::Elsewhere,
        });
        let middle = BAR_HEIGHT / 2.0;
        assert_eq!(content.button_at(4.0, middle), None);
        assert_eq!(
            content.button_at(content.width - END_BUTTON - 3.0, middle),
            Some(Action::Stop)
        );
        assert_eq!(content.button_at(content.width - 1.0, middle), None);
        assert_eq!(
            content.button_at(content.width - END_BUTTON - 3.0, 1.0),
            None
        );
    }

    #[test]
    fn the_window_of_a_passage_keeps_the_word_on_the_second_line() {
        let text = (0..60).map(|n| format!("palavra{n} ")).collect::<String>();
        let content = lay_out(reading(&text));
        let passage = content.passage().unwrap();
        let lines = passage.block.lines;
        assert!(lines > 6);
        assert_eq!(passage.area.height, 3.0 * PASSAGE.line_height);

        let word = |word: &str| {
            let start = text.find(word).unwrap();
            start..start + word.len()
        };
        assert_eq!(passage.first_line(&word("palavra0")), Some(0));
        let middle = word("palavra30");
        let line = passage.block.marks(&middle)[0].line;
        assert_eq!(passage.first_line(&middle), Some(line - 1));
        assert_eq!(passage.first_line(&word("palavra59")), Some(lines - 3));
        assert_eq!(passage.first_line(&(9_000..9_001)), None);
    }

    #[test]
    fn a_closed_text_takes_the_room_of_a_button_and_no_more() {
        let bar = |words| {
            lay_out(View::Reading {
                paused: false,
                words,
            })
        };
        let (plain, closed) = (bar(Words::Elsewhere), bar(Words::Closed));
        assert!(closed.passage().is_none());
        assert_eq!(closed.height, BAR_HEIGHT);
        assert!(closed.width <= plain.width + BUTTON + TIGHT + 1.0);
    }

    #[test]
    fn a_passage_that_did_not_change_is_not_set_again() {
        let mut fonts = Fonts::load();
        let first = Subject::View(reading("o texto"));
        let content = Content::new(&first, &mut fonts, 1.0, None);
        let again = Content::new(&first, &mut fonts, 1.0, Some((&first, &content)));
        let other = Subject::View(reading("outro texto"));
        let other = Content::new(&other, &mut fonts, 1.0, Some((&first, &content)));
        let block = |content: &Content| Arc::clone(&content.passage().unwrap().block);
        assert!(Arc::ptr_eq(&block(&content), &block(&again)));
        assert!(!Arc::ptr_eq(&block(&content), &block(&other)));
    }

    #[test]
    fn a_long_notice_takes_two_lines_and_no_more() {
        let notice = |text: String| {
            Subject::Notice(Notice {
                text,
                tone: Tone::Error,
                copy: Some("Copiar".into()),
            })
        };
        let mut fonts = Fonts::load();
        let short = Content::new(&notice("Erro".into()), &mut fonts, 1.0, None);
        assert_eq!(short.height, BAR_HEIGHT);
        let long = notice("uma explicação ".repeat(40));
        let long = Content::new(&long, &mut fonts, 1.0, None);
        assert_eq!(long.height, 2.0 * LABEL.line_height + 20.0);
        assert!(long.width < LABEL_WIDTH + 140.0);
    }
}
