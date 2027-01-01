//! The icons, on a square of 16 points, in the line style of the app's own (Lucide).

use audie_inplace::color::Rgba;
use tiny_skia::{Path, PathBuilder};

use super::canvas::{Canvas, rounded};
use crate::content::Icon;
use crate::window::Area;

const LINE: f32 = 1.5;

/// Draws an icon in the middle of `area`.
pub(super) fn draw(canvas: &mut Canvas, icon: Icon, area: Area, color: Rgba) {
    let (x, y) = (
        area.x + (area.width - 16.0) / 2.0,
        area.y + (area.height - 16.0) / 2.0,
    );
    canvas.shifted(x, y, |canvas| match icon {
        Icon::Microphone => {
            canvas.stroke_all(
                [
                    rounded(square(5.75, 1.75, 4.5, 7.75), 2.25),
                    path(|path| {
                        path.move_to(3.0, 7.5);
                        path.cubic_to(3.0, 14.0, 13.0, 14.0, 13.0, 7.5);
                        path.move_to(8.0, 12.5);
                        path.line_to(8.0, 14.5);
                    }),
                ],
                color,
            );
        }
        Icon::Voice => {
            let bars = [
                (2.5, 1.5),
                (5.25, 4.0),
                (8.0, 5.75),
                (10.75, 3.0),
                (13.5, 1.5),
            ];
            canvas.stroke_all(
                bars.map(|(x, reach)| {
                    path(|path| {
                        path.move_to(x, 8.0 - reach);
                        path.line_to(x, 8.0 + reach);
                    })
                }),
                color,
            );
        }
        Icon::Check => {
            canvas.stroke_all(
                [circle(), line(&[(5.5, 8.25), (7.25, 10.0), (10.5, 6.25)])],
                color,
            );
        }
        Icon::Warning => {
            canvas.stroke_all(
                [
                    circle(),
                    line(&[(8.0, 5.0), (8.0, 8.5)]),
                    line(&[(8.0, 11.0), (8.0, 11.01)]),
                ],
                color,
            );
        }
        Icon::Cross => {
            canvas.stroke_all(
                [
                    line(&[(4.25, 4.25), (11.75, 11.75)]),
                    line(&[(11.75, 4.25), (4.25, 11.75)]),
                ],
                color,
            );
        }
        Icon::Stop => canvas.round(square(4.0, 4.0, 8.0, 8.0), 2.0, color),
        Icon::Pause => {
            canvas.round(square(4.0, 3.5, 3.0, 9.0), 1.0, color);
            canvas.round(square(9.0, 3.5, 3.0, 9.0), 1.0, color);
        }
        Icon::Text => {
            canvas.stroke_all(
                [
                    line(&[(2.75, 4.0), (13.25, 4.0)]),
                    line(&[(2.75, 8.0), (13.25, 8.0)]),
                    line(&[(2.75, 12.0), (9.25, 12.0)]),
                ],
                color,
            );
        }
        Icon::Fold => {
            canvas.stroke_all(
                [
                    line(&[(4.75, 2.75), (8.0, 6.0), (11.25, 2.75)]),
                    line(&[(4.75, 13.25), (8.0, 10.0), (11.25, 13.25)]),
                ],
                color,
            );
        }
        Icon::Play => {
            let triangle = path(|path| {
                path.move_to(5.25, 3.75);
                path.line_to(12.25, 8.0);
                path.line_to(5.25, 12.25);
                path.close();
            });
            if let Some(triangle) = triangle {
                canvas.fill(&triangle, color);
                // Rounds its corners.
                canvas.stroke(&triangle, 1.2, color);
            }
        }
    });
}

impl Canvas {
    fn stroke_all<const N: usize>(&mut self, paths: [Option<Path>; N], color: Rgba) {
        for path in paths.iter().flatten() {
            self.stroke(path, LINE, color);
        }
    }
}

fn path(build: impl FnOnce(&mut PathBuilder)) -> Option<Path> {
    let mut path = PathBuilder::new();
    build(&mut path);
    path.finish()
}

fn line(points: &[(f32, f32)]) -> Option<Path> {
    path(|path| {
        for (index, (x, y)) in points.iter().enumerate() {
            if index == 0 {
                path.move_to(*x, *y);
            } else {
                path.line_to(*x, *y);
            }
        }
    })
}

fn circle() -> Option<Path> {
    PathBuilder::from_circle(8.0, 8.0, 6.25)
}

fn square(x: f32, y: f32, width: f32, height: f32) -> Area {
    Area {
        x,
        y,
        width,
        height,
    }
}
