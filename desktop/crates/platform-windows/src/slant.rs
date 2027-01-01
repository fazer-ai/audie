//! Where the words are in a picture that Windows takes as slanted.
//!
//! It puts such a picture straight before it reads, and says where the words are in that one. Few
//! words are enough for it to be wrong, and when the picture was straight the words of a row are then
//! no longer side by side.

use audie_platform::picture::Line;
use audie_user_text::UserText;

use crate::missed::Word;
use crate::picture::Picture;

/// The middles of two words of a row are closer than this, in heights of the lower one.
const SAME_ROW: f64 = 0.4;

/// What Windows read in a picture.
pub(crate) struct Reading {
    /// The text of each line, and its words.
    pub lines: Vec<(String, Vec<Word>)>,
    /// How much the text is turned, in degrees to the right.
    pub angle: f64,
}

impl Reading {
    /// The lines, and how much `picture` has to be turned for them to be where they are.
    pub(crate) fn placed(self, picture: &Picture) -> (Vec<Line>, f64) {
        let angle = self.angle;
        let turned: Vec<Word> = self.words().cloned().collect();
        let straight = self.put_back(picture);
        // Where the words of a row are side by side is how the picture is.
        let is_slanted = side_by_side(&turned) > side_by_side(straight.words());
        let mut turned = turned.into_iter();
        let lines = straight.lines.into_iter().map(|(text, words)| {
            let seen: Vec<Word> = turned.by_ref().take(words.len()).collect();
            line(text, if is_slanted { &seen } else { &words })
        });
        (lines.collect(), if is_slanted { angle } else { 0.0 })
    }

    /// The words of a `picture` that is known to be straight.
    pub(crate) fn straight(self, picture: &Picture) -> Vec<Word> {
        let lines = self.put_back(picture).lines;
        lines.into_iter().flat_map(|(_, words)| words).collect()
    }

    fn words(&self) -> impl Iterator<Item = &Word> {
        self.lines.iter().flat_map(|(_, words)| words)
    }

    /// With the words where they are in `picture`.
    fn put_back(mut self, picture: &Picture) -> Self {
        let turn = Turn::new(self.angle, picture);
        for word in self.lines.iter_mut().flat_map(|(_, words)| words) {
            let (x, y) = (word.width / 2.0, word.height / 2.0);
            let middle = turn.of(word.left + x, word.top + y);
            (word.left, word.top) = (middle.0 - x, middle.1 - y);
        }
        self
    }
}

impl Picture {
    /// Put straight, as Windows does it to text that is turned by `angle`.
    pub(crate) fn put_straight(self, angle: f64) -> Self {
        if angle == 0.0 {
            return self;
        }
        let turn = Turn::new(angle, &self);
        let paper = self.pixels.first().copied().unwrap_or_default();
        let point = |x: f64, y: f64| {
            let is_in =
                (0.0..self.width as f64).contains(&x) && (0.0..self.height as f64).contains(&y);
            let at = || self.pixels.get(y as usize * self.width + x as usize);
            at().filter(|_| is_in).copied().unwrap_or(paper)
        };
        let places = (0..self.height).flat_map(|y| (0..self.width).map(move |x| (x, y)));
        let pixels = places.map(|(x, y)| {
            let (x, y) = turn.of(x as f64 + 0.5, y as f64 + 0.5);
            // Between the four points around it, or the letters have teeth.
            let (x, y) = (x - 0.5, y - 0.5);
            let (left, top) = (x.floor(), y.floor());
            let (x, y) = (x - left, y - top);
            let row = |top: f64| blend(point(left, top), point(left + 1.0, top), x);
            blend(row(top), row(top + 1.0), y)
        });
        Self {
            pixels: pixels.collect(),
            ..self
        }
    }
}

/// Around the middle of a picture.
struct Turn {
    sin: f64,
    cos: f64,
    middle: (f64, f64),
}

impl Turn {
    fn new(angle: f64, picture: &Picture) -> Self {
        let (sin, cos) = angle.to_radians().sin_cos();
        let middle = (picture.width as f64 / 2.0, picture.height as f64 / 2.0);
        Self { sin, cos, middle }
    }

    fn of(&self, x: f64, y: f64) -> (f64, f64) {
        let (x, y) = (x - self.middle.0, y - self.middle.1);
        (
            x * self.cos - y * self.sin + self.middle.0,
            x * self.sin + y * self.cos + self.middle.1,
        )
    }
}

/// The color that is `part` of the way from `a` to `b`.
fn blend(a: u32, b: u32, part: f64) -> u32 {
    let lights = a.to_le_bytes().into_iter().zip(b.to_le_bytes());
    let mut mixed = lights.map(|(a, b)| {
        f64::from(a)
            .mul_add(1.0 - part, f64::from(b) * part)
            .round() as u8
    });
    u32::from_le_bytes(std::array::from_fn(|_| mixed.next().unwrap_or_default()))
}

/// How many pairs of words are at the same height.
fn side_by_side<'a>(words: impl IntoIterator<Item = &'a Word>) -> usize {
    let words = words.into_iter();
    let mut heights: Vec<(f64, f64)> = words
        .map(|word| (word.top + word.height / 2.0, word.height))
        .collect();
    heights.sort_by(|a, b| a.0.total_cmp(&b.0));
    let beside = |(index, (middle, height)): (usize, &(f64, f64))| {
        let below = heights.iter().skip(index + 1);
        below
            .take_while(|other| other.0 - middle < height.min(other.1) * SAME_ROW)
            .count()
    };
    heights.iter().enumerate().map(beside).sum()
}

/// Windows says where each word is, and not the line.
fn line(text: String, words: &[Word]) -> Line {
    let least = |side: fn(&Word) -> f64| words.iter().map(side).fold(f64::MAX, f64::min);
    let most = |side: fn(&Word) -> f64| words.iter().map(side).fold(0.0, f64::max);
    let (left, top) = (least(|word| word.left), least(|word| word.top));
    Line {
        text: UserText::new(text),
        left,
        top,
        width: most(|word| word.left + word.width) - left,
        height: most(|word| word.top + word.height) - top,
    }
}
