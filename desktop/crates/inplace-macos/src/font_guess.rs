//! The installed font a Chromium page set its words in, found by setting them in each and comparing
//! widths and line heights ([`font_match`](audie_inplace::font_match)).

use audie_inplace::font_match::{Scored, Seen, Set, allowed, chromium_height, fits, is_body, rank};
use audie_inplace::ink::WordFont;
use audie_user_text::UserText;

use crate::host::{Face, Style, Typefaces};

/// Stands for the system font, whose real family name is private.
pub(crate) const SYSTEM_FAMILY: &str = ".SF";

/// The families tried first, in this order: the ones Chromium falls back to on a Mac (Times,
/// Helvetica, the system font, Menlo), then the ones pages ask for most.
const PREFERRED: &[&str] = &[
    "Times",
    "Helvetica",
    SYSTEM_FAMILY,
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

/// The words of one style, and the fonts they may be in.
struct Cluster {
    style: Style,
    words: Vec<(UserText, Seen)>,
    /// Best first. Worked out when a font is asked for, and again after another word.
    ranked: Option<Vec<Scored>>,
}

/// What is known about the fonts of one selection.
#[derive(Default)]
pub(crate) struct Guesser {
    /// A page has a few styles, so a list does.
    clusters: Vec<Cluster>,
}

impl Guesser {
    /// How many words of `style` were added.
    pub(crate) fn samples(&self, style: Style) -> usize {
        self.clusters
            .iter()
            .find(|c| c.style == style)
            .map_or(0, |c| c.words.len())
    }

    /// Adds a word as the page places it.
    pub(crate) fn add(&mut self, style: Style, text: UserText, seen: Seen) {
        match self.clusters.iter_mut().find(|c| c.style == style) {
            Some(cluster) => {
                cluster.words.push((text, seen));
                cluster.ranked = None;
            }
            None => self.clusters.push(Cluster {
                style,
                words: vec![(text, seen)],
                ranked: None,
            }),
        }
    }

    /// The font to draw `text` in, a word of `style` placed as `seen`: the best candidate of its
    /// style that lands on it.
    pub(crate) fn font(
        &mut self,
        fonts: &impl Typefaces,
        style: Style,
        text: &UserText,
        seen: Seen,
    ) -> Option<WordFont> {
        let body = self.body(fonts);
        let cluster = self.clusters.iter_mut().find(|c| c.style == style)?;
        let mut ranked = cluster.ranked(fonts).to_vec();
        // The family of the rest of the selection is tried for a style with few words too, even
        // when none of them landed on it.
        if let Some(family) = &body
            && !ranked.iter().any(|c| &c.family == family)
        {
            ranked.extend(cluster.score(fonts, family, ranked.len()));
        }
        rank(&mut ranked, body.as_deref());
        allowed(&ranked, cluster.words.len(), body.as_deref()).find_map(|candidate| {
            let face = fonts.face(&candidate.family, style)?;
            let width = *fonts.widths(&face.name, style.size, &[text])?.first()?;
            fits(set(&face, width), seen).then(|| WordFont {
                name: face.name.clone(),
                size: style.size,
                baseline: Some(face.descent.round()),
            })
        })
    }

    /// The family most of the selection is in: the best font of the style with the most words, when
    /// it has enough of them.
    fn body(&mut self, fonts: &impl Typefaces) -> Option<String> {
        let largest = self.clusters.iter_mut().max_by_key(|c| c.words.len())?;
        let samples = largest.words.len();
        let best = largest.ranked(fonts).first()?;
        is_body(best, samples).then(|| best.family.clone())
    }
}

impl Cluster {
    /// The preferred families, and every installed one when none of those lands on most words.
    fn ranked(&mut self, fonts: &impl Typefaces) -> &[Scored] {
        if self.ranked.is_none() {
            let mut scored: Vec<Scored> = PREFERRED
                .iter()
                .enumerate()
                .filter_map(|(order, family)| self.score(fonts, family, order))
                .collect();
            let best = scored.iter().map(|s| s.score).max().unwrap_or(0);
            if best * 2 < self.words.len() {
                let rest = fonts
                    .families()
                    .into_iter()
                    .filter(|family| !PREFERRED.contains(&family.as_str()))
                    .enumerate();
                scored.extend(rest.filter_map(|(order, family)| {
                    self.score(fonts, &family, PREFERRED.len() + order)
                }));
            }
            rank(&mut scored, None);
            self.ranked = Some(scored);
        }
        self.ranked.as_deref().unwrap_or_default()
    }

    /// How a family does over the words, `None` when it lands on none of them.
    fn score(&self, fonts: &impl Typefaces, family: &str, order: usize) -> Option<Scored> {
        let face = fonts.face(family, self.style)?;
        let texts: Vec<&UserText> = self.words.iter().map(|(text, _)| text).collect();
        let widths = fonts.widths(&face.name, self.style.size, &texts)?;
        let mut score = 0;
        let mut error = 0.0;
        for ((_, seen), width) in self.words.iter().zip(widths) {
            let set = set(&face, width);
            score += usize::from(fits(set, *seen));
            error += (seen.h - set.h).abs();
        }
        (score > 0).then(|| Scored {
            name: face.name,
            family: family.to_owned(),
            score,
            height_error: error / self.words.len() as f64,
            order,
            fixed: face.fixed,
        })
    }
}

/// A word `width` wide in a font, on the line Chromium gives that font.
fn set(face: &Face, width: f64) -> Set {
    Set {
        w: width,
        h: chromium_height(face.ascent, face.descent, &face.family),
    }
}
