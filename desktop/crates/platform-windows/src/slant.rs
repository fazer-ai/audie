//! Where the words are in a picture that Windows takes as slanted.
//!
//! It puts such a picture straight before it reads, and says where the words are in that one. Few
//! words are enough for it to be wrong: what makes the first column line up with the next row of the
//! second looks as good as what makes it line up with its own. Where the letters are says which it is,
//! because the letters of one word are always in one line.

use audie_platform::picture::{self, Line};
use audie_user_text::UserText;

use crate::missed::Word;
use crate::picture::Picture;

/// The middles of two words of a row are closer than this, in heights of the lower one.
const SAME_ROW: f64 = 0.5;
/// How much the rows count beside the letters, which say little when the slant is of a degree or two.
const ROWS: f64 = 0.05;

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
        let rows = (side_by_side(&turned), side_by_side(straight.words()));
        let rows = (rows.0 - rows.1) / (rows.0 + rows.1).max(f64::EPSILON);
        // Nearly all that is read is straight, so it is when nothing says otherwise.
        let is_slanted = slant_of_letters(picture, straight.words(), angle) + rows * ROWS > 0.0;
        let mut turned = turned.into_iter();
        let lines = straight.lines.into_iter().map(|(text, words)| {
            let seen: Vec<Word> = turned.by_ref().take(words.len()).collect();
            let words = if is_slanted { &seen } else { &words };
            with_places(line(text, words), words)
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

/// More than zero when the letters of `words`, which are where they are in `picture`, are in lines
/// that are turned by `angle`, and less when they are in straight ones.
fn slant_of_letters<'a>(
    picture: &Picture,
    words: impl Iterator<Item = &'a Word>,
    angle: f64,
) -> f64 {
    let (mut sum, mut weights) = (0.0, 0.0);
    for word in words {
        if let Some(slant) = slant_of_word(picture, word, angle) {
            // A digit alone has no line.
            let weight = word.width / word.height;
            sum += slant * weight;
            weights += weight;
        }
    }
    sum / f64::max(weights, 1.0)
}

/// A line of letters is full of ink, and has little of it just above and below. Across the line the
/// ink is spread over more of the height. `None` when nothing is drawn there.
fn slant_of_word(picture: &Picture, word: &Word, angle: f64) -> Option<f64> {
    let middle = (word.left + word.width / 2.0, word.top + word.height / 2.0);
    // What is looked at leans to neither side.
    let (half_sin, half_cos) = (angle / 2.0).to_radians().sin_cos();
    let (sin, cos) = angle.to_radians().sin_cos();
    let high = word.height / 2.0 + half_sin.abs() * word.width / 2.0;
    let reach = word.width / 2.0 + high;
    let side = |middle: f64, end: usize| {
        (middle - reach).max(0.0) as usize..((middle + reach).max(0.0) as usize).min(end)
    };
    let mut points = Vec::new();
    for y in side(middle.1, picture.height) {
        for x in side(middle.0, picture.width) {
            let (across, down) = (x as f64 - middle.0, y as f64 - middle.1);
            if (across * half_cos + down * half_sin).abs() < word.width / 2.0
                && (down * half_cos - across * half_sin).abs() < high
            {
                let [blue, green, red, _] = picture.pixels[y * picture.width + x].to_le_bytes();
                let light = i32::from(blue) + i32::from(green) + i32::from(red);
                points.push((down, down * cos - across * sin, light));
            }
        }
    }
    let mut lights: Vec<i32> = points.iter().map(|point| point.2).collect();
    lights.sort_unstable();
    let paper = *lights.get(lights.len() / 2)?;
    let mut rows = [0, 1].map(|_| vec![0.0_f64; 2 * reach as usize + 3]);
    for (straight, turned, light) in points {
        let ink = f64::from((light - paper).abs());
        for (rows, down) in rows.iter_mut().zip([straight, turned]) {
            if let Some(row) = rows.get_mut((down + reach + 1.0).round() as usize) {
                *row += ink;
            }
        }
    }
    let [straight, turned] = rows.map(|rows| rows.iter().map(|ink| ink * ink).sum::<f64>());
    (straight > 0.0 && turned > 0.0).then(|| (turned / straight).ln())
}

/// How many pairs of words are at the same height. The closer they are to it the more a pair counts,
/// up to one.
fn side_by_side<'a>(words: impl IntoIterator<Item = &'a Word>) -> f64 {
    let words = words.into_iter();
    let mut heights: Vec<(f64, f64)> = words
        .map(|word| (word.top + word.height / 2.0, word.height))
        .collect();
    heights.sort_by(|a, b| a.0.total_cmp(&b.0));
    let beside = |(index, (middle, height)): (usize, &(f64, f64))| {
        let below = heights.iter().skip(index + 1);
        below
            .map(|other| 1.0 - (other.0 - middle) / (height.min(other.1) * SAME_ROW))
            .filter(|closeness| *closeness > 0.0)
            .sum::<f64>()
    };
    heights.iter().enumerate().map(beside).sum()
}

/// Each of `words`, which are in the order of the text, as tall as the line: the place Windows gives
/// is as tall as the letters in it.
pub(crate) fn with_places(mut line: Line, words: &[Word]) -> Line {
    let text = line.text.expose();
    let mut at = 0;
    let places = words.iter().filter_map(|word| {
        let start = at + text.get(at..)?.find(word.text.as_str())?;
        at = start + word.text.len();
        Some(picture::Word {
            range: start..at,
            left: word.left,
            top: line.top,
            width: word.width,
            height: line.height,
        })
    });
    line.words = places.collect();
    line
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
        words: Vec::new(),
    }
}
