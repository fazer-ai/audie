//! The font of a word, and the sizes it may really have.

use audie_inplace::space::Scale;

/// The weight of regular text.
const REGULAR: i32 = 400;
/// Between the parts of a [`Face::name`]. No family has it in its name.
const PART: char = '\u{1f}';
/// Pixels at 100% in a point.
const PIXELS_PER_POINT: f64 = 96.0 / 72.0;
/// UI Automation rounds a size to whole points: the real one is this far from it at most.
const ROUNDING: f64 = 0.5;

/// A family and a style, which is how Windows finds a font.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Face {
    pub family: String,
    /// From 1 to 999.
    pub weight: i32,
    pub italic: bool,
}

impl Face {
    /// A weight of zero, which Notepad gives, is one the app does not know.
    pub(crate) fn new(family: String, weight: Option<i32>, italic: bool) -> Self {
        Self {
            family,
            weight: weight.filter(|w| (1..=999).contains(w)).unwrap_or(REGULAR),
            italic,
        }
    }

    /// The whole face in one string: the highlight carries a font as a name and a size.
    pub(crate) fn name(&self) -> String {
        let style = if self.italic { "italic" } else { "" };
        format!("{}{PART}{}{PART}{style}", self.family, self.weight)
    }

    pub(crate) fn from_name(name: &str) -> Option<Self> {
        let mut parts = name.split(PART);
        Some(Self {
            family: parts.next()?.to_owned(),
            weight: parts.next()?.parse().ok()?,
            italic: !parts.next()?.is_empty(),
        })
    }
}

/// A size in points of 72 to the inch, in the points of the highlight, which are 96.
pub(crate) fn highlight_points(points: f64) -> f64 {
    points * PIXELS_PER_POINT
}

/// The sizes, in pixels, that text said to be `points` (of 96 to the inch) may be set in. The size
/// comes rounded, and text of 17 pixels says 13 points, which is 17.33. So the whole sizes nearby
/// are candidates too, and the width of the word tells which one it is.
pub(crate) fn sizes(points: f64, scale: Scale, gdi_text: bool) -> Vec<f64> {
    let slack = ROUNDING * PIXELS_PER_POINT;
    let whole = |around: f64, slack: f64| {
        let last = (around + slack).floor();
        std::iter::successors(Some((around - slack).ceil().max(1.0)), |n| Some(n + 1.0))
            .take_while(move |n| *n <= last)
    };
    if gdi_text {
        // Always a whole number of pixels of the screen.
        return whole(scale.of(points), scale.of(slack)).collect();
    }
    std::iter::once(points)
        .chain(whole(points, slack).filter(|n| (n - points).abs() > f64::EPSILON))
        .map(|size| scale.of(size))
        .collect()
}
