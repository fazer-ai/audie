use std::sync::Arc;

use audie_inplace::palette::{Appearance, HighlightColor, HighlightStyle};
use audie_user_text::UserText;

use super::*;
use crate::stage::{METER_BARS, Subject};
use crate::view::{Action, Notice, Passage, Tone, View, Words};
use crate::window::Spot;

const TEXT: &str = "O texto selecionado é lido em voz alta, e a palavra falada fica marcada. Quando \
não dá para marcar por cima do aplicativo, ele aparece aqui, com três linhas por vez, e segue a \
palavra até o fim. Também lê 日本語, हिन्दी, مرحبا e 👍🏽 sem perder o lugar de cada letra.";

fn passage(text: &str, word: &str, paused: bool) -> View {
    let start = text.find(word).unwrap();
    View::Reading {
        paused,
        words: Words::Open(Passage {
            text: Arc::new(UserText::new(text)),
            word: Some(start..start + word.len()),
        }),
    }
}

fn notice(text: &str, tone: Tone, copy: Option<&str>) -> Subject {
    Subject::Notice(Notice {
        text: text.into(),
        tone,
        copy: copy.map(Into::into),
    })
}

fn every_subject() -> Vec<(&'static str, Subject)> {
    let listening = |hands_free, hint: Option<&str>| View::Listening {
        hands_free,
        hint: hint.map(Into::into),
    };
    let label = |text: &str| String::from(text);
    vec![
        ("listening", Subject::View(listening(false, None))),
        ("hands-free", Subject::View(listening(true, None))),
        (
            "hint",
            Subject::View(listening(true, Some("Pode soltar a tecla"))),
        ),
        (
            "transcribing",
            Subject::View(View::Transcribing {
                label: label("Transcrevendo"),
            }),
        ),
        (
            "inserting",
            Subject::View(View::Inserting {
                label: label("Inserindo o texto"),
            }),
        ),
        (
            "reading",
            Subject::View(View::Reading {
                paused: false,
                words: Words::Elsewhere,
            }),
        ),
        (
            "paused",
            Subject::View(View::Reading {
                paused: true,
                words: Words::Elsewhere,
            }),
        ),
        (
            "closed",
            Subject::View(View::Reading {
                paused: false,
                words: Words::Closed,
            }),
        ),
        (
            "closed-paused",
            Subject::View(View::Reading {
                paused: true,
                words: Words::Closed,
            }),
        ),
        (
            "passage-start",
            Subject::View(passage(TEXT, "texto", false)),
        ),
        (
            "passage-middle",
            Subject::View(passage(TEXT, "aparece", false)),
        ),
        ("passage-end", Subject::View(passage(TEXT, "مرحبا", true))),
        (
            "passage-short",
            Subject::View(passage("Só uma linha.", "uma", false)),
        ),
        ("copied", notice("Copiado", Tone::Done, None)),
        (
            "error",
            notice("Sem acesso ao microfone", Tone::Error, None),
        ),
        (
            "error-copy",
            notice(
                "Não foi possível inserir o texto neste aplicativo. Ele está guardado no histórico.",
                Tone::Error,
                Some("Copiar"),
            ),
        ),
    ]
}

/// The frame of a view that has been up for a while.
fn at_rest(subject: &Subject, content: &Content) -> Frame {
    let scroll = content
        .passage()
        .zip(subject.word())
        .and_then(|(passage, word)| passage.first_line(word));
    Frame {
        presence: 1.0,
        fade: 1.0,
        width: content.width,
        height: content.height,
        room: (content.width, content.height),
        meter: std::array::from_fn(|bar| 1.0 - bar.abs_diff(METER_BARS / 2) as f32 / 8.0),
        dots: [1.0, 0.7, 0.4],
        scroll: scroll.unwrap_or_default() as f32,
        word: subject.word().cloned(),
        hover: None,
        pressed: None,
    }
}

fn paint(subject: &Subject, look: &Look, scale: f32, change: impl FnOnce(&mut Frame)) -> Drawn {
    let mut fonts = Fonts::load();
    let content = Content::new(subject, &mut fonts, scale, None);
    let mut frame = at_rest(subject, &content);
    change(&mut frame);
    draw(&content, &frame, look, scale, &mut fonts).unwrap()
}

fn pixel(picture: &Picture, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * picture.width + x) * 4) as usize;
    picture.pixels[at..at + 4].try_into().unwrap()
}

#[test]
fn every_view_is_drawn_whole_at_any_scale() {
    for appearance in [Appearance::Dark, Appearance::Light] {
        let look = Look {
            appearance,
            ..Look::default()
        };
        for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
            for (name, subject) in every_subject() {
                let Picture {
                    width,
                    height,
                    pixels,
                } = paint(&subject, &look, scale, |_| {}).picture;
                assert_eq!(pixels.len(), (width * height * 4) as usize);
                assert!(
                    pixels
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|p| p[..3].iter().all(|c| *c <= p[3])),
                    "{name} at {scale} is not premultiplied"
                );
                let row = width as usize * 4;
                let edge = pixels
                    .chunks_exact(row)
                    .flat_map(|row| [row[3], row[row.len() - 1]])
                    .chain(pixels[..row].iter().copied())
                    .chain(pixels[pixels.len() - row..].iter().copied());
                assert!(edge.max() <= Some(1), "{name} at {scale} is cut");
            }
        }
    }
}

#[test]
fn the_bar_keeps_to_its_edge_while_it_grows() {
    let subject = Subject::View(View::Reading {
        paused: false,
        words: Words::Elsewhere,
    });
    let origin = |spot, extra: f32| {
        let look = Look {
            spot,
            ..Look::default()
        };
        let drawn = paint(&subject, &look, 1.0, |frame| frame.room.1 += extra);
        (drawn.origin.1, drawn.picture.height as f32)
    };
    let (top, _) = origin(Spot::TOP, 0.0);
    assert_eq!(origin(Spot::TOP, 40.0).0, top);
    let (bottom, height) = origin(Spot::BOTTOM, 0.0);
    let (grown, grown_height) = origin(Spot::BOTTOM, 40.0);
    assert_eq!(grown_height - grown, height - bottom);
}

#[test]
fn a_bar_on_its_way_in_is_lighter() {
    let (_, subject) = every_subject().swap_remove(0);
    let look = Look::default();
    let middle = |drawn: &Picture| pixel(drawn, drawn.width / 2, drawn.height / 2)[3];
    let there = paint(&subject, &look, 1.0, |_| {}).picture;
    let coming = paint(&subject, &look, 1.0, |frame| frame.presence = 0.5).picture;
    assert_eq!(middle(&there), 255);
    assert!((120..=135).contains(&middle(&coming)));
}

#[test]
fn only_the_word_takes_the_color_of_the_mark() {
    let yellow = |picture: &Picture| {
        picture
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| **p == [0xff, 0xd6, 0x0a, 0xff])
            .count()
    };
    let subject = Subject::View(passage(TEXT, "selecionado", false));
    let look = Look::default();
    let marked = yellow(&paint(&subject, &look, 1.0, |_| {}).picture);
    let between = yellow(&paint(&subject, &look, 1.0, |frame| frame.word = None).picture);
    assert!((600..2_000).contains(&marked), "{marked}");
    assert_eq!(between, 0);
}

#[test]
#[ignore = "writes pictures to look at: AUDIE_PICTURES=<folder> cargo test -p audie-overlay -- --ignored pictures"]
fn pictures() {
    let folder = std::path::PathBuf::from(std::env::var_os("AUDIE_PICTURES").unwrap());
    let save = |name: String, picture: Picture| {
        let size = tiny_skia::IntSize::from_wh(picture.width, picture.height).unwrap();
        tiny_skia::Pixmap::from_vec(picture.pixels, size)
            .unwrap()
            .save_png(folder.join(name))
            .unwrap();
    };
    for (theme, appearance) in [("dark", Appearance::Dark), ("light", Appearance::Light)] {
        let look = Look {
            appearance,
            ..Look::default()
        };
        for scale in [1.0_f32, 2.0] {
            for (name, subject) in every_subject() {
                let picture = paint(&subject, &look, scale, |_| {}).picture;
                save(format!("{theme}-{scale}x-{name}.png"), picture);
            }
        }
        let reading = Subject::View(View::Reading {
            paused: false,
            words: Words::Elsewhere,
        });
        let hover = paint(&reading, &look, 2.0, |frame| {
            frame.hover = Some(Action::Pause)
        });
        save(format!("{theme}-2x-hover.png"), hover.picture);
        let press = paint(&reading, &look, 2.0, |frame| {
            frame.hover = Some(Action::Stop);
            frame.pressed = Some(Action::Stop);
        });
        save(format!("{theme}-2x-pressed.png"), press.picture);
        let underline = Look {
            mark: (HighlightStyle::Underline, HighlightColor::Blue),
            ..look
        };
        let subject = Subject::View(passage(TEXT, "marcada", false));
        save(
            format!("{theme}-2x-underline.png"),
            paint(&subject, &underline, 2.0, |frame| frame.scroll = 0.4).picture,
        );
    }
}
