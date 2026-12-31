//! An app that is a struct. Its text is one line, ten points a character, and every question to it
//! may take time on a clock that only the test moves.

use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use audie_inplace::chromium::{Family, ModeSwitch};
use audie_inplace::space::{AxPoints, Rect};
use audie_inplace::{PICTURE, SurfaceError, WindowState};
use audie_user_text::UserText;

use crate::host::{
    Apps, Face, Host, Patience, RunFont, Step, Stretch, Style, Tree, Typefaces, WindowNumber,
    Windows,
};

pub(super) const APP: i32 = 42;
pub(super) const WINDOW: WindowNumber = WindowNumber(7);
pub(super) const CHAR: f64 = 10.0;

/// An element. The number is its place in [`World::nodes`].
pub(super) struct Node {
    pub role: &'static str,
    pub process: i32,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub frame: Rect<AxPoints>,
    pub text: String,
    /// In characters, which here are all one UTF-16 unit.
    pub selected: Option<Range<u32>>,
    /// Whether it says where its selection is by index. A page only does it with markers.
    pub counts: bool,
    /// Where its text starts in the text of the page.
    pub at: u32,
    pub patience: Option<Patience>,
}

impl Default for Node {
    fn default() -> Self {
        Self {
            role: "AXGroup",
            process: APP,
            parent: None,
            children: Vec::new(),
            frame: Rect::new(0.0, 0.0, 5000.0, 20.0),
            text: String::new(),
            selected: None,
            counts: false,
            at: 0,
            patience: None,
        }
    }
}

pub(super) struct World {
    pub nodes: Vec<Node>,
    pub focused: Option<usize>,
    pub focused_in: Vec<(i32, usize)>,
    pub front: Option<i32>,
    pub now: Instant,
    /// How long every question takes.
    pub answer_takes: Duration,
    pub questions: usize,
    pub family: Option<Family>,
    /// The complete mode, and whether the app does what it is told about it.
    pub mode: Option<bool>,
    pub obeys: bool,
    pub told: Vec<bool>,
    /// The page has no rectangles, or refuses every question about its text.
    pub no_rectangles: bool,
    pub refuses: bool,
    /// The page's own word walk does not move, as in an editable container.
    pub stuck: bool,
    pub font: RunFont,
    /// Where the text is in italic.
    pub italic: Range<u32>,
    pub installed: Vec<Face>,
    pub listed_families: usize,
}

#[derive(Clone)]
pub(super) struct Fake(Arc<Mutex<World>>);

impl Fake {
    pub(super) fn new(nodes: Vec<Node>) -> Self {
        let mut nodes = nodes;
        for child in 0..nodes.len() {
            if let Some(parent) = nodes[child].parent {
                nodes[parent].children.push(child);
            }
        }
        Self(Arc::new(Mutex::new(World {
            focused: Some(nodes.len() - 1),
            nodes,
            focused_in: Vec::new(),
            front: None,
            now: Instant::now(),
            answer_takes: Duration::ZERO,
            questions: 0,
            family: None,
            mode: Some(false),
            obeys: true,
            told: Vec::new(),
            no_rectangles: false,
            refuses: false,
            stuck: false,
            font: RunFont {
                name: None,
                size: 16.0,
                bold: false,
                italic: false,
            },
            italic: 0..0,
            installed: Vec::new(),
            listed_families: 0,
        })))
    }

    /// A window with a text view, which has the focus and `selected` of its text.
    pub(super) fn editor(text: &str, selected: Range<u32>) -> Self {
        Self::new(vec![
            Node {
                role: "AXWindow",
                ..Node::default()
            },
            Node {
                role: "AXTextArea",
                parent: Some(0),
                text: text.to_owned(),
                selected: Some(selected),
                counts: true,
                ..Node::default()
            },
        ])
    }

    /// A page of a Chromium browser, which has the focus.
    pub(super) fn page(text: &str, selected: Range<u32>) -> Self {
        let fake = Self::new(vec![
            Node {
                role: "AXWindow",
                ..Node::default()
            },
            Node {
                role: "AXWebArea",
                parent: Some(0),
                text: text.to_owned(),
                selected: Some(selected),
                ..Node::default()
            },
        ]);
        fake.world().family = Some(Family::Browser);
        fake
    }

    pub(super) fn world(&self) -> MutexGuard<'_, World> {
        self.0.lock().unwrap()
    }

    pub(super) fn pass(&self, time: Duration) {
        self.world().now += time;
    }

    /// One question, which takes its time.
    fn ask(&self) -> MutexGuard<'_, World> {
        let mut world = self.world();
        world.questions += 1;
        let takes = world.answer_takes;
        world.now += takes;
        world
    }
}

fn letters(text: &str) -> Vec<char> {
    text.chars().collect()
}

impl World {
    fn text_of(
        &self,
        element: usize,
        stretch: &Stretch<(u32, u32)>,
    ) -> Result<(u32, String), SurfaceError> {
        let node = &self.nodes[element];
        let (start, end) = match stretch {
            Stretch::Index(range) if node.counts => (range.start, range.end),
            Stretch::Marked((start, end)) if !node.counts => (*start, *end),
            _ => return Err(SurfaceError::Failed),
        };
        if self.refuses {
            return Err(SurfaceError::Failed);
        }
        let text = letters(&node.text);
        let part = text
            .get(start as usize..end as usize)
            .ok_or(SurfaceError::Failed)?;
        Ok((start, part.iter().collect()))
    }
}

impl Tree for Fake {
    type Element = usize;
    type Marker = u32;
    type Marked = (u32, u32);

    fn focused(&self) -> Option<usize> {
        self.ask().focused
    }

    fn focused_in(&self, process: i32) -> Option<usize> {
        let world = self.ask();
        world
            .focused_in
            .iter()
            .find(|(of, _)| *of == process)
            .map(|(_, element)| *element)
    }

    fn set_patience(&self, element: &usize, patience: Patience) {
        self.world().nodes[*element].patience = Some(patience);
    }

    fn process(&self, element: &usize) -> Option<i32> {
        Some(self.world().nodes[*element].process)
    }

    fn parent(&self, element: &usize) -> Option<usize> {
        self.ask().nodes[*element].parent
    }

    fn children(&self, element: &usize) -> Vec<usize> {
        self.ask().nodes[*element].children.clone()
    }

    fn role(&self, element: &usize) -> Option<String> {
        Some(self.ask().nodes[*element].role.to_owned())
    }

    fn frame(&self, element: &usize) -> Option<Rect<AxPoints>> {
        Some(self.ask().nodes[*element].frame)
    }

    fn window(&self, _element: &usize) -> Option<WindowNumber> {
        drop(self.ask());
        Some(WINDOW)
    }

    fn selection_start(&self, element: &usize) -> Result<u32, SurfaceError> {
        let world = self.ask();
        let node = &world.nodes[*element];
        node.selected
            .as_ref()
            .filter(|_| node.counts)
            .map(|range| range.start)
            .ok_or(SurfaceError::Failed)
    }

    fn selected(&self, element: &usize) -> Result<(u32, u32), SurfaceError> {
        let world = self.ask();
        let node = &world.nodes[*element];
        node.selected
            .as_ref()
            .filter(|_| !node.counts)
            .map(|range| (range.start, range.end))
            .ok_or(SurfaceError::Failed)
    }

    /// As WebKit counts: a picture is in the text and not in the index.
    fn index_of(&self, element: &usize, at: &u32) -> Result<u32, SurfaceError> {
        let text = letters(&self.ask().nodes[*element].text);
        let before = text.iter().take(*at as usize);
        let pictures = before.filter(|letter| **letter == PICTURE).count();
        Ok(at - u32::try_from(pictures).unwrap())
    }

    fn marked_at(&self, element: &usize, range: Range<u32>) -> Result<(u32, u32), SurfaceError> {
        let text = letters(&self.ask().nodes[*element].text);
        let place = |index: u32| {
            let mut counted = (0..text.len()).filter(|i| text[*i] != PICTURE);
            let place = counted.nth(index as usize).unwrap_or(text.len());
            u32::try_from(place).unwrap()
        };
        Ok((place(range.start), place(range.end)))
    }

    fn ends(&self, marked: &(u32, u32)) -> (u32, u32) {
        *marked
    }

    fn between(&self, from: &u32, to: &u32) -> (u32, u32) {
        (*from, *to)
    }

    fn same_place(&self, a: &u32, b: &u32) -> bool {
        a == b
    }

    fn step(&self, page: &usize, step: Step, from: &u32) -> Result<Option<u32>, SurfaceError> {
        let world = self.ask();
        if world.refuses {
            return Err(SurfaceError::Failed);
        }
        let text = letters(&world.nodes[*page].text);
        let at = *from as usize;
        let to = match step {
            // The start of the container is a place of its own, before every leaf.
            Step::WordEnd if world.stuck && at == 0 => Some(0),
            Step::WordEnd => {
                let word = (at..text.len()).find(|i| text[*i].is_alphanumeric());
                word.map(|word| {
                    (word..text.len())
                        .find(|i| !text[*i].is_alphanumeric())
                        .unwrap_or(text.len())
                })
            }
            Step::WordStart => Some(
                (0..at)
                    .rev()
                    .take_while(|i| text[*i].is_alphanumeric())
                    .last()
                    .unwrap_or(at),
            ),
            Step::Character if world.stuck && at == 0 => Some(0),
            Step::Character => (at < text.len()).then_some(at + 1),
        };
        Ok(to.map(|to| u32::try_from(to).unwrap()))
    }

    fn element_at(&self, page: &usize, _at: &u32) -> Result<Option<usize>, SurfaceError> {
        drop(self.ask());
        Ok(Some(*page))
    }

    fn marked_in(&self, _: &usize, element: &usize) -> Result<Option<(u32, u32)>, SurfaceError> {
        let world = self.ask();
        let node = &world.nodes[*element];
        let length = u32::try_from(node.text.chars().count()).unwrap();
        Ok(Some((node.at, node.at + length)))
    }

    fn bounds(
        &self,
        element: &usize,
        stretch: &Stretch<(u32, u32)>,
    ) -> Result<Rect<AxPoints>, SurfaceError> {
        let world = self.ask();
        let (start, text) = world.text_of(*element, stretch)?;
        if world.no_rectangles {
            return Ok(Rect::new(0.0, 0.0, 0.0, 0.0));
        }
        let width = text.chars().count() as f64 * CHAR;
        Ok(Rect::new(f64::from(start) * CHAR, 0.0, width, 18.0))
    }

    fn string(
        &self,
        element: &usize,
        stretch: &Stretch<(u32, u32)>,
    ) -> Result<String, SurfaceError> {
        Ok(self.ask().text_of(*element, stretch)?.1)
    }

    fn font(&self, _element: &usize, stretch: &Stretch<(u32, u32)>) -> Option<RunFont> {
        let world = self.ask();
        let (Stretch::Index(Range { start, .. }) | Stretch::Marked((start, _))) = stretch;
        Some(RunFont {
            italic: world.italic.contains(start),
            ..world.font.clone()
        })
    }
}

impl Windows for Fake {
    fn window_state(&self, window: WindowNumber) -> WindowState<AxPoints> {
        assert_eq!(window, WINDOW);
        WindowState {
            frame: Some(Rect::new(0.0, 0.0, 800.0, 600.0)),
            onscreen: true,
            occluders: Vec::new(),
        }
    }

    fn screens(&self) -> Vec<Rect<AxPoints>> {
        vec![Rect::new(0.0, 0.0, 1728.0, 1117.0)]
    }
}

impl ModeSwitch for Fake {
    fn is_on(&self, process: i32, _family: Family) -> Option<bool> {
        assert_eq!(process, APP);
        self.world().mode
    }

    fn turn_on(&self, _process: i32, _family: Family) -> bool {
        self.set_mode(true)
    }
}

impl Fake {
    fn set_mode(&self, on: bool) -> bool {
        let mut world = self.world();
        world.told.push(on);
        if world.obeys {
            world.mode = Some(on);
        }
        world.obeys
    }
}

impl Apps for Fake {
    fn front(&self) -> Option<i32> {
        self.world().front
    }

    fn family(&self, _process: i32) -> Option<Family> {
        self.world().family
    }

    fn turn_off(&self, _process: i32, _family: Family) -> bool {
        self.set_mode(false)
    }
}

/// A font whose characters are all `width` wide at 16 points, named after its family.
pub(super) fn face(family: &str, leading: f64) -> Face {
    Face {
        name: family.to_owned(),
        family: family.to_owned(),
        ascent: 14.0,
        descent: 4.0,
        leading,
        fixed: false,
    }
}

/// The width of a character in a font: the page's, or another.
pub(super) fn char_width(name: &str) -> f64 {
    if name.starts_with("Wide") { 14.0 } else { CHAR }
}

impl Typefaces for Fake {
    fn face(&self, family: &str, _style: Style) -> Option<Face> {
        self.face_named(family, 0.0)
    }

    fn face_named(&self, name: &str, _size: f64) -> Option<Face> {
        let world = self.world();
        world.installed.iter().find(|f| f.name == name).cloned()
    }

    fn widths(&self, name: &str, size: f64, texts: &[&UserText]) -> Option<Vec<f64>> {
        self.face_named(name, size)?;
        let width = |text: &&UserText| text.expose().chars().count() as f64 * char_width(name);
        Some(texts.iter().map(width).collect())
    }

    fn families(&self) -> Vec<String> {
        let mut world = self.world();
        world.listed_families += 1;
        world.installed.iter().map(|f| f.family.clone()).collect()
    }
}

impl Host for Fake {
    fn now(&self) -> Instant {
        self.world().now
    }
}
