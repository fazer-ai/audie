//! Rectangles of the text on screen, and what the highlight panel draws
//! from them.
//!
//! The Accessibility API places a range of text in global screen
//! coordinates with the origin at the top left of the main screen and y
//! growing down. AppKit windows use the bottom left of the main screen and
//! y growing up. Everything here is in AX coordinates until
//! [`ax_to_appkit`].

/// A rectangle in global screen points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    pub fn max_x(&self) -> f64 {
        self.x + self.w
    }

    pub fn max_y(&self) -> f64 {
        self.y + self.h
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0.5 || self.h <= 0.5
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.max_x()
            && other.x < self.max_x()
            && self.y < other.max_y()
            && other.y < self.max_y()
    }

    pub fn intersection(&self, other: &Rect) -> Option<Rect> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let max_x = self.max_x().min(other.max_x());
        let max_y = self.max_y().min(other.max_y());
        (max_x > x && max_y > y).then(|| Rect::new(x, y, max_x - x, max_y - y))
    }

    pub fn union(&self, other: &Rect) -> Rect {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Rect::new(
            x,
            y,
            self.max_x().max(other.max_x()) - x,
            self.max_y().max(other.max_y()) - y,
        )
    }

    /// Grown by `dx` on the left and right and `dy` on the top and bottom.
    pub fn outset(&self, dx: f64, dy: f64) -> Rect {
        Rect::new(
            self.x - dx,
            self.y - dy,
            self.w + 2.0 * dx,
            self.h + 2.0 * dy,
        )
    }

    /// Whether two rectangles are the same within half a point (the AX
    /// values are rounded differently from one query to the next).
    pub fn same_place(&self, other: &Rect) -> bool {
        (self.x - other.x).abs() <= 0.5
            && (self.y - other.y).abs() <= 0.5
            && (self.w - other.w).abs() <= 0.5
            && (self.h - other.h).abs() <= 0.5
    }
}

/// From AX coordinates to AppKit's: `y_appkit = main_height - y_ax - height`,
/// with `main_height` the height of the main screen (the one with the menu
/// bar, AppKit's `NSScreen.screens[0]`). Holds on every display, since both
/// spaces are anchored on the main screen.
pub fn ax_to_appkit(r: Rect, main_height: f64) -> Rect {
    Rect::new(r.x, main_height - r.y - r.h, r.w, r.h)
}

/// Taller than this, a rectangle is not a line of text.
const MAX_LINE_HEIGHT: f64 = 400.0;

/// Why a rectangle the app gave for a word is not drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Implausible {
    /// No size: Chrome answers every range with a zero rectangle.
    Empty,
    /// As tall as a screen: some apps answer with the whole display.
    ScreenHeight,
    TooTall,
    /// Away from the element that holds the text.
    OutsideElement,
    /// On no screen.
    Offscreen,
    /// Scrolled out of the visible part of the text.
    OutsideVisible,
}

/// Where a word's rectangle is checked against.
#[derive(Debug, Clone, Default)]
pub struct Bounds {
    /// The frame of the element that holds the text.
    pub element: Option<Rect>,
    /// What of the element shows: its frame cut by the scroll areas and the
    /// window around it.
    pub visible: Option<Rect>,
    /// The frames of the displays.
    pub screens: Vec<Rect>,
}

/// The rectangle to draw for a word, cut to the visible area (a terminal
/// answers for lines scrolled out of view too), or why it is not drawn.
pub fn plausible(r: Rect, bounds: &Bounds) -> Result<Rect, Implausible> {
    if r.is_empty() || !r.x.is_finite() || !r.y.is_finite() {
        return Err(Implausible::Empty);
    }
    if bounds
        .screens
        .iter()
        .any(|s| (r.h - s.h).abs() < 2.0 && r.h > 100.0)
    {
        return Err(Implausible::ScreenHeight);
    }
    if r.h > MAX_LINE_HEIGHT {
        return Err(Implausible::TooTall);
    }
    if let Some(element) = bounds.element {
        if !element.outset(4.0, 4.0).intersects(&r) {
            return Err(Implausible::OutsideElement);
        }
    }
    if !bounds.screens.is_empty() && !bounds.screens.iter().any(|s| s.intersects(&r)) {
        return Err(Implausible::Offscreen);
    }
    match bounds.visible {
        Some(visible) => visible
            .outset(2.0, 2.0)
            .intersection(&r)
            .filter(|cut| !cut.is_empty())
            .ok_or(Implausible::OutsideVisible),
        None => Ok(r),
    }
}

/// One rectangle per line from the rectangles of consecutive words, in
/// reading order. A range that crosses a line break comes back from the
/// app as one tall rectangle over both lines, so a sentence is asked word
/// by word and joined here: a word starts a new line when it is not
/// vertically inside the current one, or when it goes back to the left.
pub fn group_lines(words: &[Rect]) -> Vec<Rect> {
    let mut lines: Vec<Rect> = Vec::new();
    let mut last: Option<Rect> = None;
    for w in words {
        let center = w.y + w.h / 2.0;
        let same_line = match (lines.last(), last) {
            (Some(line), Some(prev)) => {
                center > line.y && center < line.max_y() && w.x >= prev.x - 0.5
            }
            _ => false,
        };
        if same_line {
            let line = lines.last_mut().expect("a line");
            *line = line.union(w);
        } else {
            lines.push(*w);
        }
        last = Some(*w);
    }
    lines
}

/// A color with alpha, channels from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

/// One shape of the highlight, in the panel's own coordinates (AppKit:
/// origin at its bottom left).
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub frame: Rect,
    pub color: Rgba,
    pub radius: f64,
    /// Drawn around the shape when its color is close in hue to the
    /// system selection color, which the panel reads at draw time.
    pub outline: Option<Outline>,
    /// The strong marker: the word drawn again on an opaque fill. The
    /// panel draws it only when the word, set in its font, lands on the
    /// app's rectangle ([`font_fit`]), and keeps the translucent `color`
    /// otherwise.
    pub text: Option<ShapeText>,
}

/// The font the app sets a word in, as Accessibility describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct WordFont {
    /// PostScript name (`AXFontName`).
    pub name: String,
    /// Points (`AXFontSize`).
    pub size: f64,
    /// Where the app sets the baseline, in points above the bottom of the
    /// word's rectangle, when it is known: Chromium's line box is the
    /// font's rounded ascent over its rounded descent. `None` centers the
    /// text in the rectangle ([`baseline`]).
    pub baseline: Option<f64>,
}

/// The word under the highlight, as the app has it, and its font.
#[derive(Debug, Clone, PartialEq)]
pub struct WordText {
    pub text: String,
    pub font: WordFont,
}

/// The word to draw on the opaque marker.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeText {
    pub text: String,
    pub font: WordFont,
    /// The word's own rectangle (no padding), in the panel's coordinates.
    pub word: Rect,
    /// The marker's fill under the text, opaque.
    pub solid: Rgba,
    pub ink: Rgba,
}

/// How far the word set in the app's font may differ in width from the
/// app's rectangle, in points and as a share of the width, and still be
/// drawn over it. Past this the font is not the one on screen (a zoom, a
/// web font the system lacks, letter spacing) or the rectangle holds more
/// than the word, and the redrawn word would sit beside the original.
const FIT_POINTS: f64 = 1.0;
const FIT_SHARE: f64 = 0.04;
/// How much wider than the word the app's rectangle may be. WebKit grows
/// every character's box by a point or two on each side (a 52.4 point
/// word comes back 56 wide in Safari), and the word is centered in it.
/// A rectangle that also holds a space is wider still.
const FIT_SLACK_POINTS: f64 = 4.0;
/// Taller than this many lines of the font, the rectangle holds a word
/// wrapped over two lines.
const ONE_LINE: f64 = 1.75;

/// Whether the word, set in the app's font (`natural` points wide, its
/// line `line_height` tall), lands on the app's `target` rectangle: no
/// wider than it by more than a point (the panel's margin), no narrower
/// than WebKit's padding allows, and one line high. It is then drawn at the font's own size,
/// never scaled, and centered in the rectangle ([`ink_x`]).
pub fn font_fit(natural: f64, line_height: f64, target: Rect) -> bool {
    let finite = [natural, line_height, target.w, target.h];
    if finite.iter().any(|v| !v.is_finite() || *v <= 0.0) {
        return false;
    }
    let share = target.w * FIT_SHARE;
    let wider = natural - target.w <= FIT_POINTS;
    let narrower = target.w - natural <= FIT_SLACK_POINTS.max(share);
    wider && narrower && target.h <= line_height * ONE_LINE
}

/// Where the word starts in its rectangle: centered, since WebKit pads
/// both sides of the glyphs alike (and a text view not at all).
pub fn ink_x(natural: f64, target_width: f64) -> f64 {
    (target_width - natural) / 2.0
}

/// What the opaque marker covers: the word's own text, centered in the
/// app's rectangle, never WebKit's padding around it, which would hide
/// the punctuation next to the word.
pub fn ink_box(word: Rect, natural: f64) -> Rect {
    if natural >= word.w {
        return word;
    }
    Rect::new(word.x + ink_x(natural, word.w), word.y, natural, word.h)
}

/// The weight of the system font a private name stands for (`.SFNS-Bold`,
/// `.AppleSystemUIFont`), as `NSFontWeight`. `None` for any other name,
/// and for a style that is not a plain weight (an italic): AppKit's
/// `fontWithName` gives Times New Roman for these names, never the font
/// on screen, so they are rebuilt from the system font or not drawn.
pub fn system_weight(name: &str) -> Option<f64> {
    let rest = name
        .strip_prefix(".SFNS")
        .or_else(|| name.strip_prefix(".AppleSystemUIFont"))?;
    let style = rest.strip_prefix('-').unwrap_or(rest);
    Some(match style {
        "" | "Regular" => 0.0,
        "Ultralight" | "UltraLight" => -0.8,
        "Thin" => -0.6,
        "Light" => -0.4,
        "Medium" => 0.23,
        "Semibold" | "SemiBold" => 0.3,
        "Bold" => 0.4,
        "Heavy" => 0.56,
        "Black" => 0.62,
        _ => return None,
    })
}

/// The baseline of a font in a word's rectangle, from the rectangle's
/// bottom, y up: the text's box (`ascender` over the baseline, `descender`
/// under it, both positive) centered in the rectangle, which is how the
/// line box of a page and of a text view split their spacing.
pub fn baseline(rect_height: f64, ascender: f64, descender: f64) -> f64 {
    (rect_height - (ascender + descender)) / 2.0 + descender
}

/// A two tone outline: `inner` on the shape's edge, `outer` around it,
/// each `width` wide. One of the two stands out of whatever is under it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outline {
    pub inner: Rgba,
    pub outer: Rgba,
    pub width: f64,
}

impl Rgba {
    /// Hue in degrees and saturation (HSV), from the sRGB channels.
    fn hue_saturation(&self) -> (f64, f64) {
        let max = self.r.max(self.g).max(self.b);
        let min = self.r.min(self.g).min(self.b);
        let delta = max - min;
        if delta <= f64::EPSILON || max <= f64::EPSILON {
            return (0.0, 0.0);
        }
        let hue = if max == self.r {
            60.0 * ((self.g - self.b) / delta).rem_euclid(6.0)
        } else if max == self.g {
            60.0 * ((self.b - self.r) / delta + 2.0)
        } else {
            60.0 * ((self.r - self.g) / delta + 4.0)
        };
        (hue, delta / max)
    }
}

/// Hue difference, in degrees, under which a fill is taken for the
/// selection color.
const NEAR_HUE: f64 = 40.0;
/// Under this saturation a color has no hue to speak of (a graphite
/// selection), so it never matches a palette color.
const MIN_SATURATION: f64 = 0.15;

/// Whether a fill of `fill` would vanish into a selection of `selection`:
/// both have a hue, and the hues are close.
fn near_in_hue(fill: Rgba, selection: Rgba) -> bool {
    let (a, sa) = fill.hue_saturation();
    let (b, sb) = selection.hue_saturation();
    if sa < MIN_SATURATION || sb < MIN_SATURATION {
        return false;
    }
    let diff = (a - b).abs();
    diff.min(360.0 - diff) < NEAR_HUE
}

impl Rgba {
    /// WCAG 2 relative luminance (alpha ignored).
    fn luminance(&self) -> f64 {
        let lin = |c: f64| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }

    /// `self` at its alpha laid over the opaque `under`.
    fn over(&self, under: Rgba) -> Rgba {
        let blend = |f: f64, b: f64| f * self.a + b * (1.0 - self.a);
        Rgba {
            r: blend(self.r, under.r),
            g: blend(self.g, under.g),
            b: blend(self.b, under.b),
            a: 1.0,
        }
    }

    fn contrast(&self, other: Rgba) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

/// Under this contrast with the selection around it, a fill laid over the
/// selection reads as a smudge of it.
const MIN_FILL_CONTRAST: f64 = 1.5;

/// Whether an opaque marker needs the outline: only over a selection of a
/// close hue (a blue marker on the blue selection). Any other color of the
/// palette, opaque, is plainly not the selection, even where its
/// brightness is close (the vivid yellow next to the light blue).
pub fn solid_needs_outline(solid: Rgba, selection: Rgba) -> bool {
    near_in_hue(solid, selection)
}

/// Whether a translucent `fill` over a selected text of `selection` needs
/// an outline to read: its hue is close to the selection's, or, laid over
/// the selection, it barely changes its brightness. The system color is
/// that of the system appearance, but a web page stays light in a dark
/// system, so a dark selection color is also checked in its light form.
/// Every palette fill falls under 1.5:1 over a light selection, so in
/// practice the marker is outlined over any light selection.
pub fn needs_outline(fill: Rgba, selection: Rgba) -> bool {
    if near_in_hue(fill, selection) {
        return true;
    }
    let white = Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    let opaque = Rgba {
        a: 1.0,
        ..selection
    };
    let mut unders = vec![opaque];
    if opaque.luminance() < 0.4 {
        unders.push(Rgba { a: 0.4, ..opaque }.over(white));
    }
    unders
        .into_iter()
        .any(|under| fill.over(under).contrast(under) < MIN_FILL_CONTRAST)
}

/// The panel's frame in AppKit coordinates and the shapes inside it.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub frame: Rect,
    pub shapes: Vec<Shape>,
}

/// How the word is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WordMark {
    /// A rounded fill over the word, with the outline it takes over a
    /// selection of a close hue. `solid` and `ink` are the strong marker,
    /// drawn when the word's font is known; `color` is the translucent
    /// fill otherwise.
    Fill {
        color: Rgba,
        outline: Outline,
        solid: Rgba,
        ink: Rgba,
    },
    /// A bar under the word.
    Bar { color: Rgba, thickness: f64 },
}

/// Padding of a line or a word fill past its text.
const LINE_PAD: (f64, f64) = (2.0, 1.0);
const RADIUS: f64 = 3.0;

/// The panel and its shapes, all in AX coordinates: the word's mark
/// alone when there is a word, since one strong highlight reads clearer
/// than a word over a shaded sentence. With no word (word highlight off,
/// or a chunk rewritten by the LLM), each line of the sentence takes
/// `sentence_fill` instead, as the one highlight. `None` when there is
/// nothing to draw.
pub fn layout(
    sentence: &[Rect],
    sentence_fill: Option<Rgba>,
    word: Option<(Rect, WordMark)>,
    text: Option<WordText>,
    main_height: f64,
) -> Option<Layout> {
    // Each shape with, for the strong marker, the word's own rectangle.
    type Ax = (Rect, Rgba, f64, Option<Outline>, Option<(Rect, ShapeText)>);
    let mut shapes_ax: Vec<Ax> = Vec::new();
    match word {
        Some((
            w,
            WordMark::Fill {
                color,
                outline,
                solid,
                ink,
            },
        )) => shapes_ax.push((
            w.outset(LINE_PAD.0, LINE_PAD.1),
            color,
            RADIUS,
            Some(outline),
            text.map(|t| {
                (
                    w,
                    ShapeText {
                        text: t.text,
                        font: t.font,
                        word: w,
                        solid,
                        ink,
                    },
                )
            }),
        )),
        Some((w, WordMark::Bar { color, thickness })) => shapes_ax.push((
            Rect::new(w.x, w.max_y() - 1.0, w.w, thickness),
            color,
            thickness / 2.0,
            None,
            None,
        )),
        None => {
            if let Some(fill) = sentence_fill {
                for line in sentence {
                    shapes_ax.push((
                        line.outset(LINE_PAD.0, LINE_PAD.1),
                        fill,
                        RADIUS,
                        None,
                        None,
                    ));
                }
            }
        }
    }
    let first = shapes_ax.first()?.0;
    let bounds = shapes_ax
        .iter()
        .fold(first, |acc, s| acc.union(&s.0))
        .outset(1.0, 1.0);
    let local = |r: Rect| Rect::new(r.x - bounds.x, bounds.max_y() - r.max_y(), r.w, r.h);
    let shapes = shapes_ax
        .into_iter()
        .map(|(r, color, radius, outline, text)| Shape {
            frame: local(r),
            color,
            radius,
            outline,
            text: text.map(|(w, t)| ShapeText {
                word: local(w),
                ..t
            }),
        })
        .collect();
    Some(Layout {
        frame: ax_to_appkit(bounds, main_height),
        shapes,
    })
}

/// The panel's own frame, in AppKit coordinates, for a layout at `frame`:
/// the panel it already has when the layout fits in it, else the screen
/// the layout lies on most, grown to take the layout whole. The panel
/// keeps its frame from one word to the next, and only the boxes inside
/// it move. Moving the window at every word let the window server show,
/// for a frame, the new word's boxes in the old word's window, clipped to
/// it: the next word cut short where the last one was.
pub fn panel_host(frame: Rect, current: Option<Rect>, screens: &[Rect]) -> Rect {
    if let Some(current) = current {
        if current.union(&frame) == current {
            return current;
        }
    }
    let overlap = |s: &Rect| s.intersection(&frame).map_or(0.0, |i| i.w * i.h);
    screens
        .iter()
        .filter(|s| overlap(s) > 0.0)
        .max_by(|a, b| overlap(a).total_cmp(&overlap(b)))
        .map_or(frame, |s| s.union(&frame))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_panel_stays_put_while_the_word_fits_in_it() {
        let screen = Rect::new(0.0, 0.0, 1440.0, 900.0);
        let word = Rect::new(300.0, 400.0, 40.0, 18.0);
        let host = panel_host(word, None, &[screen]);
        assert_eq!(host, screen);
        let next = Rect::new(900.0, 380.0, 60.0, 18.0);
        assert_eq!(panel_host(next, Some(host), &[screen]), screen);
    }

    #[test]
    fn the_panel_moves_to_the_screen_the_word_lies_on_most() {
        let left = Rect::new(0.0, 0.0, 1440.0, 900.0);
        let right = Rect::new(1440.0, 0.0, 1920.0, 1080.0);
        let word = Rect::new(1500.0, 500.0, 50.0, 18.0);
        assert_eq!(panel_host(word, Some(left), &[left, right]), right);
        // Across the edge, mostly on the left: the left screen, grown to
        // take the word whole so no box is cut.
        let across = Rect::new(1420.0, 500.0, 30.0, 18.0);
        assert_eq!(
            panel_host(across, None, &[left, right]),
            Rect::new(0.0, 0.0, 1450.0, 900.0)
        );
    }

    #[test]
    fn a_word_off_every_screen_gets_a_panel_of_its_own() {
        let screen = Rect::new(0.0, 0.0, 1440.0, 900.0);
        let word = Rect::new(-500.0, 100.0, 40.0, 18.0);
        assert_eq!(panel_host(word, None, &[screen]), word);
        assert_eq!(panel_host(word, None, &[]), word);
    }

    use super::*;

    #[test]
    fn the_flip_puts_y_from_the_bottom_of_the_main_screen() {
        // Main screen 1117 tall: a word 13 tall at y 132 (from the top)
        // sits 972 from the bottom.
        let r = ax_to_appkit(Rect::new(249.0, 132.0, 46.0, 13.0), 1117.0);
        assert_eq!(r, Rect::new(249.0, 972.0, 46.0, 13.0));
    }

    #[test]
    fn the_flip_holds_on_a_display_above_and_one_to_the_side() {
        // A display above the main one has negative AX y: it ends up above
        // the main screen's top in AppKit.
        let above = ax_to_appkit(Rect::new(100.0, -500.0, 40.0, 20.0), 1000.0);
        assert_eq!(above, Rect::new(100.0, 1480.0, 40.0, 20.0));
        // To the right, x is untouched.
        let side = ax_to_appkit(Rect::new(4285.0, 366.0, 59.0, 15.0), 1117.0);
        assert_eq!(side, Rect::new(4285.0, 736.0, 59.0, 15.0));
        // Flipping twice gives the rectangle back.
        let r = Rect::new(10.0, 20.0, 30.0, 40.0);
        assert_eq!(ax_to_appkit(ax_to_appkit(r, 900.0), 900.0), r);
    }

    fn bounds() -> Bounds {
        Bounds {
            element: Some(Rect::new(100.0, 132.0, 700.0, 2826.0)),
            visible: Some(Rect::new(100.0, 132.0, 700.0, 568.0)),
            screens: vec![
                Rect::new(0.0, 0.0, 1728.0, 1117.0),
                Rect::new(1728.0, 0.0, 2560.0, 1440.0),
            ],
        }
    }

    #[test]
    fn a_word_in_view_is_plausible() {
        let r = Rect::new(249.0, 132.0, 46.0, 13.0);
        assert_eq!(plausible(r, &bounds()), Ok(r));
    }

    #[test]
    fn implausible_rectangles_are_named() {
        let b = bounds();
        let cases = [
            (Rect::new(0.0, 2234.0, 0.0, 0.0), Implausible::Empty),
            (
                Rect::new(300.0, 0.0, 40.0, 1117.0),
                Implausible::ScreenHeight,
            ),
            (Rect::new(300.0, 140.0, 40.0, 450.0), Implausible::TooTall),
            (
                Rect::new(1200.0, 140.0, 40.0, 13.0),
                Implausible::OutsideElement,
            ),
            (
                Rect::new(300.0, 709.0, 40.0, 13.0),
                Implausible::OutsideVisible,
            ),
        ];
        for (r, why) in cases {
            assert_eq!(plausible(r, &b), Err(why), "{r:?}");
        }
        let lost = Bounds {
            element: None,
            visible: None,
            screens: b.screens.clone(),
        };
        assert_eq!(
            plausible(Rect::new(-5000.0, 10.0, 30.0, 12.0), &lost),
            Err(Implausible::Offscreen)
        );
    }

    #[test]
    fn a_word_half_scrolled_out_is_cut_to_the_visible_area() {
        let r = Rect::new(300.0, 692.0, 40.0, 16.0);
        let cut = plausible(r, &bounds()).unwrap();
        assert_eq!(cut.y, 692.0);
        assert_eq!(cut.max_y(), 702.0);
    }

    #[test]
    fn a_sentence_splits_into_one_rectangle_per_line() {
        // "destaca a palavra | lida pelo app" wrapped after "palavra",
        // then a third line.
        let words = [
            Rect::new(249.0, 132.0, 46.0, 13.0),
            Rect::new(302.0, 132.0, 7.0, 13.0),
            Rect::new(315.0, 132.0, 46.0, 13.0),
            Rect::new(110.0, 145.0, 30.0, 13.0),
            Rect::new(146.0, 145.0, 28.0, 13.0),
            Rect::new(180.0, 145.0, 22.0, 13.0),
            Rect::new(110.0, 158.0, 50.0, 13.0),
        ];
        assert_eq!(
            group_lines(&words),
            vec![
                Rect::new(249.0, 132.0, 112.0, 13.0),
                Rect::new(110.0, 145.0, 92.0, 13.0),
                Rect::new(110.0, 158.0, 50.0, 13.0),
            ]
        );
    }

    #[test]
    fn a_wrap_that_stays_at_the_same_height_still_breaks() {
        // Two columns side by side: the second line starts left of the
        // last word even if the heights overlap.
        let words = [
            Rect::new(400.0, 100.0, 40.0, 14.0),
            Rect::new(100.0, 104.0, 40.0, 14.0),
        ];
        assert_eq!(group_lines(&words).len(), 2);
        assert!(group_lines(&[]).is_empty());
    }

    #[test]
    fn a_taller_word_on_the_line_joins_it() {
        // A word in a bigger font sits on the same baseline.
        let words = [
            Rect::new(100.0, 100.0, 40.0, 14.0),
            Rect::new(145.0, 96.0, 60.0, 20.0),
        ];
        assert_eq!(
            group_lines(&words),
            vec![Rect::new(100.0, 96.0, 105.0, 20.0)]
        );
    }

    const TINT: Rgba = Rgba {
        r: 0.25,
        g: 0.6,
        b: 1.0,
        a: 0.12,
    };

    const OUTLINE: Outline = Outline {
        inner: Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        },
        outer: Rgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        },
        width: 1.0,
    };

    #[test]
    fn the_layout_places_the_word_inside_the_panel_in_appkit_coordinates() {
        let lines = [Rect::new(100.0, 100.0, 200.0, 14.0)];
        let fill = Rgba { a: 0.4, ..TINT };
        let mark = WordMark::Fill {
            color: fill,
            outline: OUTLINE,
            solid: SOLID,
            ink: INK,
        };
        let layout = layout(
            &lines,
            Some(TINT),
            Some((Rect::new(150.0, 100.0, 40.0, 14.0), mark)),
            None,
            1000.0,
        )
        .unwrap();
        // The word padded by 2 and 1, the panel by one more point (room
        // for the outer ring of the outline), and no sentence shading
        // around it.
        assert_eq!(layout.frame, Rect::new(147.0, 884.0, 46.0, 18.0));
        assert_eq!(layout.shapes.len(), 1);
        assert_eq!(layout.shapes[0].frame, Rect::new(1.0, 1.0, 44.0, 16.0));
        assert_eq!(layout.shapes[0].color, fill);
        assert_eq!(layout.shapes[0].outline, Some(OUTLINE));
        // No font from the app: nothing to redraw, the translucent fill.
        assert_eq!(layout.shapes[0].text, None);
    }

    const SOLID: Rgba = Rgba {
        r: 1.0,
        g: 0.84,
        b: 0.04,
        a: 1.0,
    };

    const INK: Rgba = Rgba {
        r: 0.07,
        g: 0.07,
        b: 0.08,
        a: 1.0,
    };

    #[test]
    fn the_strong_marker_carries_the_word_at_its_own_place_in_the_panel() {
        let mark = WordMark::Fill {
            color: Rgba { a: 0.4, ..SOLID },
            outline: OUTLINE,
            solid: SOLID,
            ink: INK,
        };
        let font = WordFont {
            name: "Helvetica".into(),
            size: 12.0,
            baseline: None,
        };
        let layout = layout(
            &[],
            None,
            Some((Rect::new(150.0, 100.0, 40.0, 14.0), mark)),
            Some(WordText {
                text: "lugar".into(),
                font: font.clone(),
            }),
            1000.0,
        )
        .unwrap();
        let text = layout.shapes[0].text.clone().unwrap();
        assert_eq!(text.text, "lugar");
        assert_eq!(text.font, font);
        assert_eq!((text.solid, text.ink), (SOLID, INK));
        // The fill is padded by 2 and 1, the word inside it is not: 3
        // points in from the panel's left, 2 up from its bottom.
        assert_eq!(layout.shapes[0].frame, Rect::new(1.0, 1.0, 44.0, 16.0));
        assert_eq!(text.word, Rect::new(3.0, 2.0, 40.0, 14.0));
    }

    #[test]
    fn the_word_is_redrawn_only_when_its_font_lands_on_the_rectangle() {
        let word = |w: f64, h: f64| Rect::new(0.0, 0.0, w, h);
        // Same width, or off by rounding: drawn.
        assert!(font_fit(40.0, 15.0, word(40.0, 15.0)));
        assert!(font_fit(39.2, 15.0, word(40.0, 15.0)));
        // A long word gets 4%.
        assert!(font_fit(193.0, 15.0, word(200.0, 15.0)));
        // Safari pads each side by a point or two (measured: 52.4 in 56,
        // 26.9 in 30, 27.1 in 29).
        assert!(font_fit(52.4, 15.9, word(56.0, 16.0)));
        assert!(font_fit(26.9, 15.9, word(30.0, 16.0)));
        // The padding and a space too, a zoomed view, a missing web font:
        // not drawn.
        assert!(!font_fit(26.9, 15.9, word(34.0, 16.0)));
        assert!(!font_fit(40.0, 15.0, word(60.0, 15.0)));
        // Never wider than the rectangle by more than a point, long word
        // or not: the panel has a point of margin.
        assert!(!font_fit(31.5, 15.0, word(30.0, 15.0)));
        assert!(!font_fit(312.0, 15.0, word(300.0, 15.0)));
        // A word wrapped over two lines.
        assert!(!font_fit(40.0, 15.0, word(40.0, 30.0)));
        assert!(!font_fit(0.0, 15.0, word(40.0, 15.0)));
        assert!(!font_fit(f64::NAN, 15.0, word(40.0, 15.0)));
    }

    #[test]
    fn the_word_is_centered_in_the_padded_rectangle() {
        assert!((ink_x(52.4, 56.0) - 1.8).abs() < 1e-9);
        assert_eq!(ink_x(40.0, 40.0), 0.0);
        // The fill covers the text, not the padding.
        let b = ink_box(Rect::new(100.0, 10.0, 56.0, 16.0), 52.4);
        assert!((b.x - 101.8).abs() < 1e-9 && (b.w - 52.4).abs() < 1e-9);
        assert_eq!(b.h, 16.0);
        let tight = Rect::new(100.0, 10.0, 40.0, 16.0);
        assert_eq!(ink_box(tight, 40.5), tight);
    }

    #[test]
    fn the_system_font_names_map_to_their_weight() {
        assert_eq!(system_weight(".SFNS-Regular"), Some(0.0));
        assert_eq!(system_weight(".AppleSystemUIFont"), Some(0.0));
        assert_eq!(system_weight(".SFNS-Bold"), Some(0.4));
        assert_eq!(system_weight(".SFNS-Semibold"), Some(0.3));
        // An italic is not a weight: not drawn.
        assert_eq!(system_weight(".SFNS-RegularItalic"), None);
        assert_eq!(system_weight("Helvetica"), None);
    }

    #[test]
    fn the_baseline_centers_the_text_box_in_the_rectangle() {
        // Helvetica 12: ascender 9.2, descender 2.8, in a 15 point line.
        let b = baseline(15.0, 9.2, 2.8);
        assert!((b - 4.3).abs() < 1e-9);
        // A rectangle exactly the text box: the baseline is the descender.
        assert!((baseline(12.0, 9.2, 2.8) - 2.8).abs() < 1e-9);
    }

    #[test]
    fn the_solid_marker_is_outlined_only_over_a_selection_of_its_hue() {
        let rgb = |r: f64, g: f64, b: f64| Rgba { r, g, b, a: 1.0 };
        let light_selection = rgb(0.70, 0.84, 1.0);
        let dark_selection = rgb(0.25, 0.39, 0.55);
        // Opaque yellow plainly is not the selection, light or dark.
        assert!(!solid_needs_outline(SOLID, light_selection));
        assert!(!solid_needs_outline(SOLID, dark_selection));
        // A blue marker on the blue selection still gets the ring.
        assert!(solid_needs_outline(rgb(0.35, 0.66, 1.0), light_selection));
    }

    #[test]
    fn with_no_word_each_line_of_the_sentence_takes_the_fill() {
        let lines = [
            Rect::new(100.0, 100.0, 200.0, 14.0),
            Rect::new(100.0, 114.0, 120.0, 14.0),
        ];
        let only_lines = layout(&lines, Some(TINT), None, None, 1000.0).unwrap();
        assert_eq!(only_lines.shapes.len(), 2);
        assert!(only_lines
            .shapes
            .iter()
            .all(|s| s.color == TINT && s.outline.is_none()));
        assert!(layout(&lines, None, None, None, 1000.0).is_none());
    }

    #[test]
    fn a_fill_over_a_light_selection_is_outlined_whatever_its_hue() {
        let rgb = |r: f64, g: f64, b: f64| Rgba { r, g, b, a: 1.0 };
        let yellow = Rgba {
            a: 0.4,
            ..rgb(1.0, 0.84, 0.04)
        };
        // Yellow over the light blue selection turns to a gray smudge.
        assert!(needs_outline(yellow, rgb(0.70, 0.84, 1.0)));
        // A dark system selection: a light page under it still is light.
        assert!(needs_outline(yellow, rgb(0.25, 0.39, 0.55)));
        // A vivid fill over a black selection stands out on its own.
        let opaque_yellow = Rgba { a: 1.0, ..yellow };
        assert!(!needs_outline(opaque_yellow, rgb(0.05, 0.05, 0.3)));
    }

    #[test]
    fn a_fill_matches_a_selection_of_a_close_hue_only() {
        let rgb = |r: f64, g: f64, b: f64| Rgba { r, g, b, a: 1.0 };
        // The default macOS selection, light and dark.
        let light_selection = rgb(0.70, 0.84, 1.0);
        let dark_selection = rgb(0.25, 0.39, 0.55);
        let blue = rgb(0.25, 0.61, 1.0);
        let yellow = rgb(1.0, 0.84, 0.04);
        let purple = rgb(0.75, 0.35, 0.95);
        assert!(near_in_hue(blue, light_selection));
        assert!(near_in_hue(blue, dark_selection));
        assert!(!near_in_hue(yellow, light_selection));
        assert!(!near_in_hue(purple, light_selection));
        // A yellow selection takes the yellow marker for its own.
        assert!(near_in_hue(yellow, rgb(1.0, 0.93, 0.55)));
        // Hue wraps around: red at 355 and at 5 degrees are close.
        assert!(near_in_hue(rgb(1.0, 0.0, 0.09), rgb(1.0, 0.09, 0.0)));
        // A graphite selection has no hue.
        assert!(!near_in_hue(blue, rgb(0.8, 0.8, 0.82)));
    }

    #[test]
    fn the_underline_is_a_bar_under_the_word() {
        let layout = layout(
            &[],
            None,
            Some((
                Rect::new(150.0, 100.0, 40.0, 14.0),
                WordMark::Bar {
                    color: TINT,
                    thickness: 3.0,
                },
            )),
            None,
            1000.0,
        )
        .unwrap();
        // The bar from y 113 to 116 (AX), the panel one point around it.
        assert_eq!(layout.frame, Rect::new(149.0, 883.0, 42.0, 5.0));
        assert_eq!(layout.shapes[0].frame, Rect::new(1.0, 1.0, 40.0, 3.0));
    }

    #[test]
    fn nothing_to_draw_is_no_layout() {
        assert_eq!(
            layout(&[Rect::new(0.0, 0.0, 9.0, 9.0)], None, None, None, 900.0),
            None
        );
    }
}
