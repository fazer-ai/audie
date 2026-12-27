//! Whether a rectangle an app gave for a word can be true, and the lines a
//! sentence takes on screen.

use crate::space::{Rect, Scale, Space};

/// Taller than this many points, a rectangle is not a line of text.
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
#[derive(Debug, Clone)]
pub struct Bounds<S: Space> {
    /// The frame of the element that holds the text.
    pub element: Option<Rect<S>>,
    /// What of the element shows: its frame cut by the scroll areas and the
    /// window around it.
    pub visible: Option<Rect<S>>,
    /// The frames of the displays.
    pub screens: Vec<Rect<S>>,
    /// The scale of the display the text is on.
    pub scale: Scale,
}

/// The rectangle to draw for a word, cut to the visible area (a terminal
/// answers for lines scrolled out of view too), or why it is not drawn.
pub fn plausible<S: Space>(r: Rect<S>, bounds: &Bounds<S>) -> Result<Rect<S>, Implausible> {
    let scale = bounds.scale;
    if r.is_empty() || !r.x.is_finite() || !r.y.is_finite() {
        return Err(Implausible::Empty);
    }
    if bounds
        .screens
        .iter()
        .any(|s| (r.h - s.h).abs() < scale.of(2.0) && r.h > scale.of(100.0))
    {
        return Err(Implausible::ScreenHeight);
    }
    if r.h > scale.of(MAX_LINE_HEIGHT) {
        return Err(Implausible::TooTall);
    }
    if let Some(element) = bounds.element
        && !element.outset(scale.of(4.0), scale.of(4.0)).intersects(&r)
    {
        return Err(Implausible::OutsideElement);
    }
    if !bounds.screens.is_empty() && !bounds.screens.iter().any(|s| s.intersects(&r)) {
        return Err(Implausible::Offscreen);
    }
    match bounds.visible {
        Some(visible) => visible
            .outset(scale.of(2.0), scale.of(2.0))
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
pub fn group_lines<S: Space>(words: &[Rect<S>]) -> Vec<Rect<S>> {
    let mut lines: Vec<Rect<S>> = Vec::new();
    let mut last: Option<Rect<S>> = None;
    for word in words {
        let center = word.y + word.h / 2.0;
        match (lines.last_mut(), last) {
            (Some(line), Some(previous))
                if center > line.y && center < line.max_y() && word.x >= previous.x - 0.5 =>
            {
                *line = line.union(word);
            }
            _ => lines.push(*word),
        }
        last = Some(*word);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::{AxPoints, Physical};

    fn bounds() -> Bounds<AxPoints> {
        Bounds {
            element: Some(Rect::new(100.0, 132.0, 700.0, 2826.0)),
            visible: Some(Rect::new(100.0, 132.0, 700.0, 568.0)),
            screens: vec![
                Rect::new(0.0, 0.0, 1728.0, 1117.0),
                Rect::new(1728.0, 0.0, 2560.0, 1440.0),
            ],
            scale: Scale::ONE,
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
            scale: Scale::ONE,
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
        let words: [Rect<AxPoints>; _] = [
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
        let words: [Rect<AxPoints>; _] = [
            Rect::new(400.0, 100.0, 40.0, 14.0),
            Rect::new(100.0, 104.0, 40.0, 14.0),
        ];
        assert_eq!(group_lines(&words).len(), 2);
        assert!(group_lines::<AxPoints>(&[]).is_empty());
    }

    #[test]
    fn a_taller_word_on_the_line_joins_it() {
        // A word in a bigger font sits on the same baseline.
        let words: [Rect<AxPoints>; _] = [
            Rect::new(100.0, 100.0, 40.0, 14.0),
            Rect::new(145.0, 96.0, 60.0, 20.0),
        ];
        assert_eq!(
            group_lines(&words),
            vec![Rect::new(100.0, 96.0, 105.0, 20.0)]
        );
    }

    #[test]
    fn the_limits_in_points_grow_with_the_scale() {
        // A 450 pixel title is too tall at 100%, and 225 points at 200%.
        let title: Rect<Physical> = Rect::new(300.0, 140.0, 400.0, 450.0);
        let at = |factor| Bounds {
            element: None,
            visible: None,
            screens: vec![Rect::new(0.0, 0.0, 3840.0, 2160.0)],
            scale: Scale::new(factor),
        };
        assert_eq!(plausible(title, &at(1.0)), Err(Implausible::TooTall));
        assert_eq!(plausible(title, &at(2.0)), Ok(title));
    }
}
