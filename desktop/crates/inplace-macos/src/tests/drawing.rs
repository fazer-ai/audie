//! What the marks look like, drawn into a bitmap over a line of text as an app would set it. With
//! `AUDIE_SHEET=<file.png>` the whole sheet is written there, to be looked at.

use audie_inplace::color::Rgba;
use audie_inplace::ink::{WordFont, WordText, baseline};
use audie_inplace::layout::{Highlight, Layout, layout};
use audie_inplace::palette::{Appearance, HighlightColor, HighlightStyle, colors};
use audie_inplace::space::{AxPoints, Rect, Scale};
use audie_user_text::UserText;
use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreateImage, CGColor, CGContext};
use objc2_foundation::NSDictionary;
use objc2_quartz_core::CALayer;

use crate::host::Typefaces;
use crate::marker::{Word, marks, on_whole_points};
use crate::sys::{Mac, canvas, draw_word, layers};

const SCALE: f64 = 2.0;
const ROW: f64 = 40.0;
const WIDTH: f64 = 320.0;
const SIZE: f64 = 18.0;
const FONT: &str = "Georgia";
const LINE: [&str; 3] = ["O leitor ", "destaca", ", a palavra lida."];

/// One line of an app, and what is drawn over it.
struct Row {
    dark: bool,
    style: HighlightStyle,
    color: HighlightColor,
    /// The font the app says the word is in.
    font: &'static str,
    sentence: bool,
}

const MARKER: Row = Row {
    dark: false,
    style: HighlightStyle::Marker,
    color: HighlightColor::Yellow,
    font: FONT,
    sentence: false,
};

impl Row {
    fn background(&self) -> Rgba {
        Rgba::hex(if self.dark { 0x1e1e1e } else { 0xffffff })
    }

    /// Of macOS, in each appearance.
    fn selection(&self) -> Rgba {
        Rgba::hex(if self.dark { 0x3f638b } else { 0xb3d7ff })
    }

    fn ink(&self) -> Rgba {
        Rgba::hex(if self.dark { 0xffffff } else { 0x000000 })
    }

    fn highlight(&self, word: Rect<AxPoints>) -> Layout<AxPoints> {
        let appearance = if self.dark {
            Appearance::Dark
        } else {
            Appearance::Light
        };
        let colors = colors(self.color, appearance);
        let highlight = if self.sentence {
            Highlight::Sentence {
                lines: vec![Rect::new(20.0, word.y, width(&LINE.concat()), word.h)],
                fill: colors.fill,
            }
        } else {
            Highlight::Word {
                rect: word,
                mark: colors.word(self.style),
                text: Some(WordText {
                    text: UserText::new(LINE[1]),
                    font: WordFont {
                        name: self.font.into(),
                        size: SIZE,
                        baseline: None,
                    },
                }),
            }
        };
        on_whole_points(&layout(&highlight, Scale::ONE).unwrap())
    }
}

fn width(text: &str) -> f64 {
    Mac.widths(FONT, SIZE, &[&UserText::new(text)]).unwrap()[0]
}

fn fill(context: &CGContext, color: Rgba, rect: CGRect) {
    let color = CGColor::new_srgb(color.r, color.g, color.b, color.a);
    CGContext::set_fill_color_with_color(Some(context), Some(&color));
    CGContext::fill_rect(Some(context), rect);
}

/// Where the word is in its row, from the top left. Between points, as apps place words.
fn word_rect() -> Rect<AxPoints> {
    Rect::new(20.0 + width(LINE[0]), 9.3, width(LINE[1]), 21.0)
}

struct Sheet {
    context: CFRetained<CGContext>,
    rows: usize,
}

/// Draws each row as the app does, selected, and with the highlight over it when it is `marked`.
fn sheet(rows: &[Row], marked: bool) -> Sheet {
    let height = ROW * rows.len() as f64;
    let context = canvas(CGSize::new(WIDTH, height), SCALE).unwrap();
    for (i, row) in rows.iter().enumerate() {
        let bottom = height - ROW * (i + 1) as f64;
        let word = word_rect();
        let up = |rect: Rect<AxPoints>| {
            CGRect::new(
                CGPoint::new(rect.x, bottom + ROW - rect.max_y()),
                CGSize::new(rect.w, rect.h),
            )
        };
        let line = Rect::new(20.0, word.y, width(&LINE.concat()), word.h);
        fill(
            &context,
            row.background(),
            up(Rect::new(0.0, 0.0, WIDTH, ROW)),
        );
        fill(&context, row.selection(), up(line));
        let face = Mac.face_named(FONT, SIZE).unwrap();
        let text = Word {
            text: UserText::new(LINE.concat()),
            font: FONT.into(),
            size: SIZE,
            color: row.ink(),
            baseline: 0.0,
        };
        let base = baseline(word.h, face.ascent, face.descent);
        let origin = up(line).origin;
        draw_word(&context, &text, CGPoint::new(origin.x, origin.y + base));
        if !marked {
            continue;
        }
        let layout = row.highlight(word);
        let marks = marks(&layout.shapes, Some(row.selection()), &Mac);
        let panel = up(layout.frame);
        let root = CALayer::new();
        root.setFrame(CGRect::new(CGPoint::ZERO, panel.size));
        for layer in layers(&marks, panel.size.height, SCALE) {
            root.addSublayer(&layer);
        }
        CGContext::save_g_state(Some(&context));
        CGContext::translate_ctm(Some(&context), panel.origin.x, panel.origin.y);
        root.renderInContext(&context);
        CGContext::restore_g_state(Some(&context));
    }
    Sheet {
        context,
        rows: rows.len(),
    }
}

impl Sheet {
    fn bitmap(&self) -> Retained<NSBitmapImageRep> {
        let image = CGBitmapContextCreateImage(Some(&self.context)).unwrap();
        NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &image)
    }

    /// The color at a point of the only row, from its top left.
    fn at(&self, x: f64, y: f64) -> Rgba {
        assert_eq!(self.rows, 1);
        let color = self
            .bitmap()
            .colorAtX_y((x * SCALE) as isize, (y * SCALE) as isize)
            .unwrap();
        Rgba {
            r: color.redComponent(),
            g: color.greenComponent(),
            b: color.blueComponent(),
            a: color.alphaComponent(),
        }
    }

    /// How dark each column of pixels of the word is, and each line, which says where its letters
    /// are.
    fn ink(&self) -> [Vec<f64>; 2] {
        let word = word_rect();
        let bitmap = self.bitmap();
        let pixel = |at: f64| (at * SCALE) as isize;
        let columns = pixel(word.x)..pixel(word.max_x());
        // The corners of the mark are round.
        let lines = pixel(word.y) + 4..pixel(word.max_y()) - 4;
        let dark = |x, y| 1.0 - bitmap.colorAtX_y(x, y).unwrap().redComponent();
        let column = |x| lines.clone().map(|y| dark(x, y)).sum();
        let line = |y| columns.clone().map(|x| dark(x, y)).sum();
        [
            columns.clone().map(column).collect(),
            lines.clone().map(line).collect(),
        ]
    }
}

fn near(a: Rgba, b: Rgba) -> bool {
    let close = |a: f64, b: f64| (a - b).abs() < 0.03;
    close(a.r, b.r) && close(a.g, b.g) && close(a.b, b.b)
}

#[test]
fn the_strong_marker_covers_the_word_and_nothing_else() {
    let sheet = sheet(&[MARKER], true);
    let word = word_rect();
    let yellow = Rgba::hex(0xffd60a);
    let above_letters = word.y + 1.5;
    let middle = word.x + word.w / 2.0;
    assert!(near(sheet.at(middle, above_letters), yellow));
    // The letter before and the comma after are as the app drew them.
    let selection = MARKER.selection();
    assert!(near(sheet.at(word.x - 1.5, above_letters), selection));
    assert!(near(sheet.at(word.max_x() + 1.5, above_letters), selection));
    assert!(near(sheet.at(middle, word.y - 1.0), MARKER.background()));
    assert!(near(
        sheet.at(middle, word.max_y() + 1.0),
        MARKER.background()
    ));
}

#[test]
fn the_word_is_drawn_where_the_app_has_it() {
    let app = sheet(&[MARKER], false).ink();
    let ours = sheet(&[MARKER], true).ink();
    // The columns and the lines with most ink are the same ones.
    let most = |ink: &[f64]| {
        let most = ink.iter().copied().fold(0.0, f64::max);
        let least = ink.iter().copied().fold(f64::MAX, f64::min);
        let enough = least + (most - least) * 0.6;
        ink.iter().map(|ink| *ink > enough).collect::<Vec<_>>()
    };
    for (app, ours) in app.iter().zip(&ours) {
        let (app, ours) = (most(app), most(ours));
        assert!(app.iter().filter(|dark| **dark).count() > 3);
        let apart = app.iter().zip(&ours).filter(|(a, b)| a != b).count();
        assert!(apart <= 2, "{apart} of {} differ", app.len());
    }
}

#[test]
fn the_ring_goes_around_the_mark() {
    // Blue over the blue selection, on black, where the outer ring is seen.
    let row = Row {
        dark: true,
        color: HighlightColor::Blue,
        ..MARKER
    };
    let sheet = sheet(&[row], true);
    let word = word_rect();
    let middle = word.x + word.w / 2.0;
    assert!(near(
        sheet.at(middle, word.max_y() + 0.5),
        Rgba::hex(0xffffff)
    ));
    assert!(near(
        sheet.at(middle, word.max_y() - 0.5),
        Rgba::hex(0x1d1d1f)
    ));
    assert!(near(sheet.at(middle, word.y + 2.0), Rgba::hex(0x5aa9ff)));
}

#[test]
fn a_word_in_an_unknown_font_shows_through_the_fill() {
    let row = Row {
        font: "No-Such-Font",
        ..MARKER
    };
    let marked = sheet(&[row], true);
    let word = word_rect();
    let under = MARKER.selection();
    let mixed = |over: f64, under: f64| over * 0.4 + under * 0.6;
    let yellow = Rgba::hex(0xffd60a);
    let expected = Rgba {
        r: mixed(yellow.r, under.r),
        g: mixed(yellow.g, under.g),
        b: mixed(yellow.b, under.b),
        a: 1.0,
    };
    assert!(near(
        marked.at(word.x + word.w / 2.0, word.y + 2.0),
        expected
    ));
    let ink = |sheet: &Sheet| sheet.ink()[0].iter().sum::<f64>();
    let app = ink(&sheet(&[MARKER], false));
    assert!(ink(&marked) > app * 0.5, "the app's letters show");
}

#[test]
fn the_whole_sheet() {
    let mut rows = Vec::new();
    for dark in [false, true] {
        let colors = [
            HighlightColor::Yellow,
            HighlightColor::Blue,
            HighlightColor::Green,
            HighlightColor::Pink,
            HighlightColor::Orange,
            HighlightColor::Purple,
        ];
        rows.extend(colors.map(|color| Row {
            dark,
            color,
            ..MARKER
        }));
        rows.push(Row {
            dark,
            font: "No-Such-Font",
            ..MARKER
        });
        rows.push(Row {
            dark,
            style: HighlightStyle::Underline,
            ..MARKER
        });
        rows.push(Row {
            dark,
            sentence: true,
            ..MARKER
        });
    }
    let bitmap = sheet(&rows, true).bitmap();
    assert_eq!(
        bitmap.pixelsHigh(),
        (rows.len() as f64 * ROW * SCALE) as isize
    );
    if let Some(path) = std::env::var_os("AUDIE_SHEET") {
        let none = NSDictionary::new();
        // SAFETY: no property is given, so none is of the wrong type.
        #[allow(unsafe_code, reason = "the properties of an image file are untyped")]
        let png =
            unsafe { bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &none) };
        std::fs::write(path, png.unwrap().to_vec()).unwrap();
    }
}
