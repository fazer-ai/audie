//! Finds a picture of a part of the screen on the screen.

use std::cell::OnceCell;

use audie_platform::picture::{Picture, Word};

use crate::space::{InPanel, Rect};

/// A light this close to another is the same: the screen and the picture may go through different
/// color tables.
const SAME: u8 = 12;
/// How much of the edges of the letters may differ, at most.
const DIFFERENT: f64 = 0.05;
/// What has to be the same around a word, in heights of it, so that it is not taken for the same word
/// in another sentence.
const AROUND: f64 = 0.5;
/// And around one with the mark over it.
const AROUND_MARK: f64 = 4.0;
/// How many pixels in a row are looked for at first.
const RUN: usize = 32;
/// How many words are looked for before giving up: what is in the place of one may have changed.
const TRIES: usize = 5;

/// What is on a part of the screen: red, green, blue and alpha, a byte each. Alpha is zero where this
/// app draws over it, and what is under that is not known.
#[derive(Clone)]
pub struct Pixels {
    pub width: usize,
    pub height: usize,
    pub bytes: Vec<u8>,
}

impl Pixels {
    /// Says that this app draws over `area`, counted in pixels from the corner.
    pub fn hide(&mut self, area: &Rect<InPanel>) {
        let side = |place: f64, end: usize| (place.max(0.0) as usize).min(end);
        for y in side(area.y, self.height)..side(area.max_y().ceil(), self.height) {
            for x in side(area.x, self.width)..side(area.max_x().ceil(), self.width) {
                if let Some(alpha) = self.bytes.get_mut((y * self.width + x) * 4 + 3) {
                    *alpha = 0;
                }
            }
        }
    }
}

type Pixel = [u8; 4];

fn pixel(bytes: &[u8], width: usize, x: usize, y: usize) -> Option<Pixel> {
    let at = (y * width + x) * 4;
    bytes.get(at..at + 4)?.try_into().ok()
}

fn is_same(a: Pixel, b: Pixel) -> bool {
    a.iter().zip(b).take(3).all(|(a, b)| a.abs_diff(b) <= SAME)
}

/// Whether the light changes from one pixel to the next as it does in the picture, each pixel given as
/// it is in the picture and on the screen. The color of a mark lets through more than half of a change,
/// so what is under it is known, while over blank paper or other text the changes are others.
fn is_same_step(from: (Pixel, Pixel), to: (Pixel, Pixel)) -> bool {
    let step = |from: Pixel, to: Pixel, at: usize| i16::from(to[at]) - i16::from(from[at]);
    (0..3).all(|at| {
        let (was, is) = (step(from.0, to.0, at), step(from.1, to.1, at));
        let is = if was < 0 { -is } else { is };
        let (was, same) = (was.abs(), i16::from(SAME));
        let least = if was > same { was / 3 } else { -same };
        (least..=was + same).contains(&is)
    })
}

/// A word and the space around it, in pixels of the picture.
struct Patch {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Patch {
    fn all(picture: &Picture) -> Self {
        Self {
            left: 0,
            top: 0,
            right: picture.width,
            bottom: picture.height,
        }
    }

    /// `lines` is how much around it, in heights of the word.
    fn around(word: &Word, picture: &Picture, lines: f64) -> Self {
        let pad = word.height * lines;
        let at = |place: f64, end: usize| (place.max(0.0) as usize).min(end);
        Self {
            left: at(word.left - pad, picture.width),
            top: at(word.top - pad, picture.height),
            right: at((word.left + word.width + pad).ceil(), picture.width),
            bottom: at((word.top + word.height + pad).ceil(), picture.height),
        }
    }
}

/// Whether a word is where it was.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Found {
    Seen(bool),
    /// This app draws over a part of it, and what is around it says so.
    Hidden(bool),
}

impl Found {
    pub(super) fn is_there(self) -> bool {
        matches!(self, Self::Seen(true) | Self::Hidden(true))
    }
}

/// Tells whether a word is on `screen` as it is in `picture`, whose top left corner is at `at`.
pub(super) fn words_on<'a>(
    picture: &'a Picture,
    screen: &'a Pixels,
    at: (usize, usize),
) -> impl Fn(&Word) -> Found + 'a {
    let all = OnceCell::new();
    move |word| {
        let compare = |patch: &Patch| compare(picture, patch, screen, at);
        let near = compare(&Patch::around(word, picture, AROUND));
        if !near.is_hidden {
            return Found::Seen(near.is_same());
        }
        let around = compare(&Patch::around(word, picture, AROUND_MARK));
        // With only blank paper near the mark, the rest of the picture says whether it is the same.
        let around = if around.is_blank() {
            all.get_or_init(|| compare(&Patch::all(picture)))
        } else {
            &around
        };
        // Or there is nothing else in it: the mark of a sentence is over all that was read.
        let is_there = around.is_same()
            || around.is_blank()
                && compare(&Patch::around(word, picture, 0.0)).is_same_under_the_mark();
        Found::Hidden(is_there)
    }
}

/// The part of a patch that can be seen, in the picture and on the screen.
#[derive(Default)]
struct Compared {
    /// In the picture, from one pixel to the next.
    edges: usize,
    different: usize,
    /// This app draws over a part of it.
    is_hidden: bool,
    /// It is not all on the screen.
    is_cut: bool,
    /// The edges, and what differs in them, where this app draws.
    edges_under: usize,
    different_under: usize,
}

impl Compared {
    fn is_blank(&self) -> bool {
        !self.is_cut && self.edges == 0 && self.different == 0
    }

    fn is_same(&self) -> bool {
        let may_differ = self.edges as f64 * DIFFERENT;
        !self.is_cut && self.edges > 0 && self.different as f64 <= may_differ
    }

    fn is_same_under_the_mark(&self) -> bool {
        let may_differ = self.edges_under as f64 * DIFFERENT;
        self.edges_under > 0 && self.different_under as f64 <= may_differ
    }
}

fn compare(picture: &Picture, patch: &Patch, screen: &Pixels, at: (usize, usize)) -> Compared {
    let cut = Compared {
        is_cut: true,
        ..Compared::default()
    };
    if at.0 + patch.right > screen.width || at.1 + patch.bottom > screen.height {
        return cut;
    }
    let mut compared = Compared::default();
    for y in patch.top..patch.bottom {
        let mut before = None;
        let mut before_under: Option<(Pixel, Pixel)> = None;
        for x in patch.left..patch.right {
            let seen = pixel(&picture.pixels, picture.width, x, y);
            let now = pixel(&screen.bytes, screen.width, at.0 + x, at.1 + y);
            let (Some(seen), Some(now)) = (seen, now) else {
                return cut;
            };
            let is_covered = now[3] == 0;
            compared.is_hidden |= is_covered;
            let under = (is_covered && seen[3] == u8::MAX).then_some((seen, now));
            if let (Some(before), Some(under)) = (before_under, under) {
                let is_edge = !is_same(before.0, under.0);
                compared.edges_under += usize::from(is_edge);
                compared.different_under += usize::from(!is_same_step(before, under));
            }
            before_under = under;
            // The other is outside the round corner of a window.
            if is_covered || seen[3] < u8::MAX {
                before = None;
                continue;
            }
            compared.edges += usize::from(before.is_some_and(|before| !is_same(before, seen)));
            before = Some(seen);
            compared.different += usize::from(!is_same(seen, now));
        }
    }
    compared
}

/// Where the top left corner of `picture` is on `screen`, for each place where at least half of its
/// words are as they were.
pub(super) fn places(picture: &Picture, screen: &Pixels) -> Vec<(usize, usize)> {
    let step = picture.words.len().div_ceil(TRIES).max(1);
    for word in picture.words.iter().step_by(step) {
        let Some(run) = Run::of(word, picture) else {
            continue;
        };
        let found: Vec<_> = run
            .places(screen)
            .filter(|&at| has_half(picture, screen, at))
            .collect();
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

fn has_half(picture: &Picture, screen: &Pixels, at: (usize, usize)) -> bool {
    let find = words_on(picture, screen, at);
    let may_miss = picture.words.len() / 2;
    let missing = picture.words.iter().filter(|word| !find(word).is_there());
    missing.take(may_miss + 1).count() <= may_miss
}

/// Some pixels side by side, that start where a letter does.
struct Run {
    left: usize,
    top: usize,
    pixels: Vec<Pixel>,
}

impl Run {
    /// The one across `word` with the most edges.
    fn of(word: &Word, picture: &Picture) -> Option<Self> {
        let patch = Patch::around(word, picture, AROUND);
        let row = |y: usize| {
            let row = (patch.left..patch.right).map(move |x| (x, y));
            let row = row.map_while(|(x, y)| pixel(&picture.pixels, picture.width, x, y));
            row.collect::<Vec<_>>()
        };
        let edges = |row: &[Pixel]| {
            row.windows(2)
                .filter(|two| !is_same(two[0], two[1]))
                .count()
        };
        let top = (patch.top..patch.bottom).max_by_key(|&y| edges(&row(y)))?;
        let pixels = row(top);
        let start = pixels.windows(2).position(|two| !is_same(two[0], two[1]))?;
        let pixels: Vec<_> = pixels.into_iter().skip(start).take(RUN).collect();
        let is_solid = pixels.iter().all(|pixel| pixel[3] == u8::MAX);
        is_solid.then_some(Self {
            left: patch.left + start,
            top,
            pixels,
        })
    }

    /// Each place of the picture where these pixels are on the screen.
    fn places<'a>(&'a self, screen: &'a Pixels) -> impl Iterator<Item = (usize, usize)> + 'a {
        let rows = self.top..screen.height;
        rows.flat_map(move |y| {
            let row = screen
                .bytes
                .get(y * screen.width * 4..(y + 1) * screen.width * 4)
                .unwrap_or_default();
            let (row, _) = row.as_chunks::<4>();
            row.windows(self.pixels.len())
                .enumerate()
                .skip(self.left)
                .filter(|(_, seen)| seen.iter().zip(&self.pixels).all(|(a, b)| is_same(*a, *b)))
                .map(move |(x, _)| (x - self.left, y - self.top))
        })
    }
}
