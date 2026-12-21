//! The installed font a Chromium page set a word in, found from the widths
//! and line heights of the selection's words (see [`font_match`]).
//!
//! Runs on the highlight's worker: `NSFont`, font descriptors and string
//! measuring are safe off the main thread, and the font list comes from
//! Core Text.

use std::collections::HashMap;

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSFont, NSFontAttributeName, NSFontDescriptor, NSFontDescriptorSymbolicTraits,
    NSFontFamilyAttribute, NSStringDrawing as _,
};
use objc2_foundation::{NSAttributedStringKey, NSDictionary, NSString};

use super::ax::{self, CFTypeRef, Cf};
use super::panel::ns_font;
use crate::in_place::font_match::{
    allowed, chromium_height, fits, is_body, rank, Scored, Seen, Set,
};
use crate::in_place::geometry::WordFont;

/// The families tried first, in this order: the fonts Chromium on a Mac
/// falls back to (Times, Helvetica, the system font for `system-ui`, Menlo
/// for `monospace`), then the fonts pages ask for most. `.SF` stands for the
/// system font.
const PREFERRED: &[&str] = &[
    "Times",
    "Helvetica",
    ".SF",
    "Georgia",
    "Arial",
    "Times New Roman",
    "Verdana",
    "Menlo",
    "Courier New",
    "Courier",
    "Monaco",
    "SF Mono",
    "Helvetica Neue",
    "Tahoma",
    "Trebuchet MS",
    "Palatino",
    "Charter",
    "Iowan Old Style",
    "Avenir Next",
    "Avenir",
    "Optima",
    "Gill Sans",
    "Baskerville",
    "Hoefler Text",
    "Lucida Grande",
    "Arial Narrow",
];

/// A style of the page's text, as Chromium describes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Style {
    /// The size's bits, so the style can be a key.
    size: u64,
    bold: bool,
    italic: bool,
}

impl Style {
    pub fn new(size: f64, bold: bool, italic: bool) -> Self {
        Self {
            size: size.to_bits(),
            bold,
            italic,
        }
    }

    fn size(&self) -> f64 {
        f64::from_bits(self.size)
    }
}

/// A family set in a style: the font, and the line box Chromium gives it.
struct Face {
    name: String,
    family: String,
    /// Chromium's line box, and its descent: where the baseline sits.
    line: f64,
    descent: f64,
    fixed: bool,
}

struct Cluster {
    samples: Vec<(String, Seen)>,
    /// The candidates, scored over the samples, once asked for.
    ranked: Option<Vec<Scored>>,
}

/// The fonts found so far for one selection.
#[derive(Default)]
pub struct Guesser {
    clusters: HashMap<Style, Cluster>,
    faces: HashMap<(String, Style), Option<Face>>,
}

/// A word's advance in a font.
fn advance(font: &NSFont, text: &str) -> f64 {
    // SAFETY: AppKit's font attribute key, a static for the process.
    let key: &NSAttributedStringKey = unsafe { NSFontAttributeName };
    let attributes: Retained<NSDictionary<NSAttributedStringKey, AnyObject>> =
        NSDictionary::from_slices(&[key], &[font.as_ref() as &AnyObject]);
    // SAFETY: the attributes are a font under its key.
    unsafe { NSString::from_str(text).sizeWithAttributes(Some(&attributes)) }.width
}

/// A family in a style, or `None` when the family has no such face: a
/// synthetic bold or slant is not the font Chromium draws.
fn resolve(family: &str, style: Style) -> Option<Retained<NSFont>> {
    let size = style.size();
    if family == ".SF" {
        if style.italic {
            return None;
        }
        // SAFETY: AppKit's weight constants, statics for the process.
        let weight = unsafe {
            if style.bold {
                objc2_app_kit::NSFontWeightBold
            } else {
                objc2_app_kit::NSFontWeightRegular
            }
        };
        return Some(NSFont::systemFontOfSize_weight(size, weight));
    }
    // SAFETY: AppKit's family attribute key, a static for the process.
    let key = unsafe { NSFontFamilyAttribute };
    let name = NSString::from_str(family);
    let attributes = NSDictionary::from_slices(&[key], &[name.as_ref() as &AnyObject]);
    // SAFETY: a family name under the family attribute key.
    let base = unsafe { NSFontDescriptor::fontDescriptorWithFontAttributes(Some(&attributes)) };
    let mut traits = NSFontDescriptorSymbolicTraits::empty();
    if style.bold {
        traits |= NSFontDescriptorSymbolicTraits::TraitBold;
    }
    if style.italic {
        traits |= NSFontDescriptorSymbolicTraits::TraitItalic;
    }
    // Declared as never nil in objc2, but nil for a family that is not
    // installed: asked through `msg_send!` with an optional return.
    // SAFETY: `fontDescriptorWithSymbolicTraits:` takes the traits' bits
    // and returns a descriptor or nil.
    let styled: Option<Retained<NSFontDescriptor>> =
        unsafe { msg_send![&*base, fontDescriptorWithSymbolicTraits: traits.bits()] };
    let styled = styled?;
    let font = NSFont::fontWithDescriptor_size(&styled, size)?;
    let got = font.fontDescriptor().symbolicTraits();
    let same_family = font
        .familyName()
        .is_some_and(|f| f.to_string().eq_ignore_ascii_case(family));
    (same_family
        && got.contains(NSFontDescriptorSymbolicTraits::TraitBold) == style.bold
        && got.contains(NSFontDescriptorSymbolicTraits::TraitItalic) == style.italic)
        .then_some(font)
}

#[link(name = "CoreText", kind = "framework")]
extern "C" {
    fn CTFontManagerCopyAvailableFontFamilyNames() -> CFTypeRef;
}

/// Every font family installed, past the preferred ones. Private system
/// families (their names start with a dot) are left out.
fn installed() -> Vec<String> {
    let Some(names) = Cf::owned(unsafe { CTFontManagerCopyAvailableFontFamilyNames() }) else {
        return Vec::new();
    };
    ax::array(&names)
        .iter()
        .filter_map(ax::to_string)
        .filter(|f| !f.starts_with('.') && !PREFERRED.contains(&f.as_str()))
        .collect()
}

impl Guesser {
    /// Whether words of `style` were sampled.
    pub fn knows(&self, style: Style) -> bool {
        self.clusters.contains_key(&style)
    }

    /// How many words of `style` were sampled.
    pub fn samples(&self, style: Style) -> usize {
        self.clusters.get(&style).map_or(0, |c| c.samples.len())
    }

    /// A word of the selection as the page places it.
    pub fn add(&mut self, style: Style, text: String, seen: Seen) {
        let cluster = self.clusters.entry(style).or_insert(Cluster {
            samples: Vec::new(),
            ranked: None,
        });
        cluster.samples.push((text, seen));
        cluster.ranked = None;
    }

    fn face(&mut self, family: &str, style: Style) -> Option<&Face> {
        self.faces
            .entry((family.to_string(), style))
            .or_insert_with(|| {
                let font = resolve(family, style)?;
                let family = font.familyName().map(|f| f.to_string())?;
                let (ascent, descent) = (font.ascender(), -font.descender());
                Some(Face {
                    name: font.fontName().to_string(),
                    line: chromium_height(ascent, descent, &family),
                    descent: descent.round(),
                    fixed: font
                        .fontDescriptor()
                        .symbolicTraits()
                        .contains(NSFontDescriptorSymbolicTraits::TraitMonoSpace),
                    family: if family.starts_with('.') {
                        ".SF".to_string()
                    } else {
                        family
                    },
                })
            })
            .as_ref()
    }

    /// The families in `list` that land on some of the style's words,
    /// scored.
    fn score(&mut self, style: Style, list: &[String], offset: usize) -> Vec<Scored> {
        let samples = self.clusters[&style].samples.clone();
        let mut scored = Vec::new();
        for (i, family) in list.iter().enumerate() {
            let Some(face) = self.face(family, style) else {
                continue;
            };
            let (name, family, line, fixed) = (
                face.name.clone(),
                face.family.clone(),
                face.line,
                face.fixed,
            );
            let Some(font) = ns_font(&name, style.size()) else {
                continue;
            };
            let score = samples
                .iter()
                .filter(|(text, seen)| {
                    fits(
                        Set {
                            w: advance(&font, text),
                            h: line,
                        },
                        *seen,
                    )
                })
                .count();
            if score == 0 {
                continue;
            }
            let height_error = samples
                .iter()
                .map(|(_, seen)| (seen.h - line).abs())
                .sum::<f64>()
                / samples.len() as f64;
            scored.push(Scored {
                name,
                family,
                score,
                height_error,
                order: offset + i,
                fixed,
            });
        }
        scored
    }

    /// The style's candidates, scored once: the preferred families, and
    /// every installed one when none of those lands on most of its words.
    fn ranked(&mut self, style: Style) -> Vec<Scored> {
        if let Some(ranked) = &self.clusters[&style].ranked {
            return ranked.clone();
        }
        let n = self.clusters[&style].samples.len();
        let preferred: Vec<String> = PREFERRED.iter().map(|f| f.to_string()).collect();
        let mut scored = self.score(style, &preferred, 0);
        if scored.iter().map(|s| s.score).max().unwrap_or(0) * 2 < n {
            let all = installed();
            scored.extend(self.score(style, &all, PREFERRED.len()));
        }
        rank(&mut scored, None);
        self.clusters.get_mut(&style).unwrap().ranked = Some(scored.clone());
        scored
    }

    /// The family most of the selection is in: the best font of the style
    /// with the most words, when it has enough of them.
    fn body(&mut self) -> Option<String> {
        let (style, n) = self
            .clusters
            .iter()
            .map(|(s, c)| (*s, c.samples.len()))
            .max_by_key(|(_, n)| *n)?;
        let best = self.ranked(style).into_iter().next()?;
        is_body(&best, n).then_some(best.family)
    }

    /// The font to draw `text` in, a word of `style` the page placed
    /// `seen`: the best candidate of its style that lands on it.
    pub fn font(&mut self, style: Style, text: &str, seen: Seen) -> Option<WordFont> {
        if !self.knows(style) {
            return None;
        }
        let n = self.clusters[&style].samples.len();
        let body = self.body();
        let mut ranked = self.ranked(style);
        // The selection's family is always tried for a style with few
        // words, even when it was not among the fonts this style scored.
        if let Some(family) = &body {
            if !ranked.iter().any(|c| &c.family == family) {
                let order = ranked.len();
                ranked.extend(self.score(style, std::slice::from_ref(family), order));
            }
        }
        rank(&mut ranked, body.as_deref());
        for candidate in allowed(&ranked, n, body.as_deref()) {
            let Some(font) = ns_font(&candidate.name, style.size()) else {
                continue;
            };
            let Some(face) = self.face(&candidate.family, style) else {
                continue;
            };
            let set = Set {
                w: advance(&font, text),
                h: face.line,
            };
            if fits(set, seen) {
                return Some(WordFont {
                    name: candidate.name.clone(),
                    size: style.size(),
                    baseline: Some(face.descent),
                });
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(g: &mut Guesser, style: Style, font: &str, words: &[&str], height: f64) {
        let f = ns_font(font, style.size()).unwrap();
        for w in words {
            // Chromium rounds the rectangle out to whole points.
            let seen = Seen {
                w: advance(&f, w).ceil() + 1.0,
                h: height,
            };
            g.add(style, w.to_string(), seen);
        }
    }

    const WORDS: &[&str] = &[
        "leitor",
        "destaca",
        "palavra",
        "que",
        "está",
        "sendo",
        "lida",
        "diretamente",
        "sobre",
        "texto",
        "original",
        "abrir",
        "outra",
        "janela",
        "parágrafo",
        "fronteiras",
    ];

    #[test]
    fn a_georgia_page_is_found_to_be_in_georgia() {
        let mut g = Guesser::default();
        let style = Style::new(20.0, false, false);
        // Georgia 20 is 23 high in Chrome.
        sample(&mut g, style, "Georgia", WORDS, 23.0);
        let f = ns_font("Georgia", 20.0).unwrap();
        let seen = Seen {
            w: advance(&f, "coração").ceil(),
            h: 23.0,
        };
        let font = g.font(style, "coração", seen).unwrap();
        assert_eq!(font.name, "Georgia");
        assert_eq!(font.size, 20.0);
        // Georgia 20 has a 4.38 point descent: rounded, 4.
        assert_eq!(font.baseline, Some(4.0));
    }

    #[test]
    fn arial_and_helvetica_are_told_apart_by_line_height() {
        let style = Style::new(16.0, false, false);
        let mut g = Guesser::default();
        // Arial 16 is 17 high in Chrome, Helvetica 16 is 18.
        sample(&mut g, style, "ArialMT", WORDS, 17.0);
        let f = ns_font("ArialMT", 16.0).unwrap();
        let seen = Seen {
            w: advance(&f, "meio").ceil(),
            h: 17.0,
        };
        assert_eq!(g.font(style, "meio", seen).unwrap().name, "ArialMT");
        let mut g = Guesser::default();
        sample(&mut g, style, "Helvetica", WORDS, 18.0);
        let seen = Seen { h: 18.0, ..seen };
        assert_eq!(g.font(style, "meio", seen).unwrap().name, "Helvetica");
    }

    #[test]
    fn a_lone_italic_word_takes_the_family_of_the_rest() {
        let mut g = Guesser::default();
        let body = Style::new(20.0, false, false);
        let italic = Style::new(20.0, false, true);
        sample(&mut g, body, "Georgia", WORDS, 23.0);
        sample(&mut g, italic, "Georgia-Italic", &["itálico"], 23.0);
        let f = ns_font("Georgia-Italic", 20.0).unwrap();
        let seen = Seen {
            w: advance(&f, "itálico").ceil(),
            h: 23.0,
        };
        assert_eq!(
            g.font(italic, "itálico", seen).unwrap().name,
            "Georgia-Italic"
        );
    }

    #[test]
    fn a_word_in_another_font_than_its_style_is_not_drawn_in_it() {
        let mut g = Guesser::default();
        let style = Style::new(20.0, false, false);
        sample(&mut g, style, "Georgia", WORDS, 23.0);
        // A word far wider than Georgia sets it (a web font): no font.
        let seen = Seen { w: 300.0, h: 23.0 };
        assert_eq!(g.font(style, "palavra", seen), None);
        // An unknown style: no font.
        let bold = Style::new(20.0, true, false);
        assert_eq!(g.font(bold, "palavra", seen), None);
    }

    #[test]
    fn a_page_in_a_missing_web_font_is_not_redrawn_on_a_chance_match() {
        let mut g = Guesser::default();
        let style = Style::new(20.0, false, false);
        // Words far wider than any installed font sets them, and one short
        // word that Georgia happens to land on.
        for w in WORDS {
            g.add(style, w.to_string(), Seen { w: 400.0, h: 23.0 });
        }
        let f = ns_font("Georgia", 20.0).unwrap();
        let seen = Seen {
            w: advance(&f, "de").ceil(),
            h: 23.0,
        };
        g.add(style, "de".to_string(), seen);
        assert_eq!(g.font(style, "de", seen), None);
    }
}
