//! A desktop with apps, their objects and their windows, and a clock that only calls move.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::time::{Duration, Instant};

use audie_inplace::gnome::{CoordType, LayoutMode};
use audie_inplace::space::{AtSpi, Rect, Stage};

use crate::host::{Answer, AppInfo, Desktop, Node, Silence, States, Tree};
use crate::letters::EMBEDDED;
use crate::monitors::{Described, Monitors};

/// Every letter is this wide and tall.
pub(super) const LETTER: (f64, f64) = (10.0, 16.0);

pub(super) fn node(path: &str) -> Node {
    Node {
        bus: path.split('/').next().unwrap().to_owned(),
        path: path.to_owned(),
    }
}

#[derive(Clone)]
pub(super) struct Object {
    pub(super) children: Vec<Node>,
    pub(super) viewport: bool,
    pub(super) states: States,
    pub(super) extents: Rect<AtSpi>,
    pub(super) text: Option<String>,
    pub(super) selection: Option<Range<i32>>,
    /// Where the first letter of the text is.
    pub(super) letters_at: (f64, f64),
    /// The app gives no size to its letters yet.
    pub(super) unsized_letters: bool,
}

impl Default for Object {
    fn default() -> Self {
        Self {
            children: Vec::new(),
            viewport: false,
            states: States {
                showing: true,
                ..States::default()
            },
            extents: Rect::new(0.0, 0.0, 800.0, 600.0),
            text: None,
            selection: None,
            letters_at: (0.0, 0.0),
            unsized_letters: false,
        }
    }
}

impl Object {
    pub(super) fn text(text: &str) -> Self {
        Self {
            text: Some(text.into()),
            ..Self::default()
        }
    }

    pub(super) fn selected(text: &str) -> Self {
        Self {
            selection: Some(0..text.chars().count() as i32),
            ..Self::text(text)
        }
    }

    pub(super) fn focused(mut self) -> Self {
        self.states.focused = true;
        self
    }

    pub(super) fn at(mut self, x: f64, y: f64) -> Self {
        self.letters_at = (x, y);
        self
    }
}

/// An app of the desktop.
pub(super) struct App {
    pub(super) info: AppInfo,
    pub(super) process: u32,
    /// GTK 4 cannot look for the focus itself, and answers a range with its first letter.
    pub(super) gtk4: bool,
    /// A Chromium that was asked for nothing yet: only its windows are there.
    pub(super) asleep: Cell<bool>,
}

pub(super) struct Fake {
    pub(super) apps: Vec<(Node, App)>,
    pub(super) objects: RefCell<HashMap<Node, Object>>,
    /// Objects that do not answer, and how.
    pub(super) silent: RefCell<HashMap<Node, Silence>>,
    /// The calls made to apps, by name.
    pub(super) calls: RefCell<Vec<&'static str>>,
    pub(super) clock: Cell<Instant>,
    /// What each call takes.
    pub(super) call_takes: Cell<Duration>,
    pub(super) shell: u32,
    pub(super) x11: bool,
    /// The scale of the one screen.
    pub(super) scale: f64,
}

pub(super) const WINDOW: &str = "shell/window";

impl Fake {
    /// A desktop of one screen with one app, called `kind` as in `toolkit`, whose window is at
    /// (100, 50) with nothing around it.
    pub(super) fn with_app(name: &str, toolkit: &str) -> Self {
        let fake = Self {
            apps: Vec::new(),
            objects: RefCell::default(),
            silent: RefCell::default(),
            calls: RefCell::default(),
            clock: Cell::new(Instant::now()),
            call_takes: Cell::new(Duration::ZERO),
            shell: 46,
            x11: false,
            scale: 1.0,
        };
        let mut fake = fake.add_app("shell", "gnome-shell", "clutter", 1);
        fake.put("shell", &["shell/stage"], Object::default());
        fake.put("shell/stage", &["shell/ui"], Object::default());
        fake.put("shell/ui", &["shell/group", "shell/bar"], Object::default());
        fake.put(
            "shell/group",
            &["shell/wallpaper", WINDOW],
            Object::default(),
        );
        fake.put("shell/wallpaper", &[], Object::default());
        fake.move_window(WINDOW, Rect::new(100.0, 50.0, 800.0, 600.0));
        fake = fake.add_app("app", name, toolkit, 42);
        fake.put("app", &["app/frame"], Object::default());
        let mut frame = Object::default();
        frame.states.active = true;
        fake.put("app/frame", &[], frame);
        fake
    }

    pub(super) fn add_app(mut self, path: &str, name: &str, toolkit: &str, process: u32) -> Self {
        let app = App {
            info: AppInfo {
                name: name.into(),
                toolkit: toolkit.into(),
            },
            process,
            gtk4: false,
            asleep: Cell::new(false),
        };
        self.apps.push((node(path), app));
        self
    }

    pub(super) fn put(&self, path: &str, children: &[&str], object: Object) {
        let object = Object {
            children: children.iter().map(|c| node(c)).collect(),
            ..object
        };
        self.objects.borrow_mut().insert(node(path), object);
    }

    pub(super) fn change(&self, path: &str, change: impl FnOnce(&mut Object)) {
        change(self.objects.borrow_mut().get_mut(&node(path)).unwrap());
    }

    /// Puts a window of the Shell there, showing.
    pub(super) fn move_window(&self, path: &str, to: Rect<Stage>) {
        let window = Object {
            extents: Rect::new(to.x, to.y, to.w, to.h),
            ..Object::default()
        };
        self.put(path, &[], window);
    }

    pub(super) fn app(&self, path: &str) -> &App {
        let bus = node(path).bus;
        &self.apps.iter().find(|(n, _)| n.bus == bus).unwrap().1
    }

    pub(super) fn wait(&self, time: Duration) {
        self.clock.set(self.clock.get() + time);
    }

    fn ask(&self, node: &Node, name: &'static str) -> Answer<Object> {
        self.wait(self.call_takes.get());
        self.calls.borrow_mut().push(name);
        if let Some(silence) = self.silent.borrow().get(node) {
            return Err(*silence);
        }
        let mut object = self
            .objects
            .borrow()
            .get(node)
            .cloned()
            .ok_or(Silence::Gone)?;
        if self.app(&node.bus).asleep.get() && node.path.ends_with("/frame") {
            object.children.clear();
            object.states.active = false;
        }
        Ok(object)
    }

    fn text_of(&self, node: &Node, name: &'static str) -> Answer<(Vec<char>, Object)> {
        let object = self.ask(node, name)?;
        let text = object.text.clone().ok_or(Silence::Refused)?;
        Ok((text.chars().collect(), object))
    }
}

impl Tree for Fake {
    fn apps(&self) -> Answer<Vec<Node>> {
        Ok(self.apps.iter().map(|(n, _)| n.clone()).collect())
    }

    fn app_info(&self, app: &Node) -> Answer<AppInfo> {
        self.ask(app, "app_info")?;
        Ok(self.app(&app.bus).info.clone())
    }

    fn process(&self, app: &Node) -> Answer<u32> {
        Ok(self.app(&app.bus).process)
    }

    fn children(&self, node: &Node) -> Answer<Vec<Node>> {
        Ok(self.ask(node, "children")?.children)
    }

    fn parent(&self, node: &Node) -> Answer<Option<Node>> {
        self.ask(node, "parent")?;
        let objects = self.objects.borrow();
        let parent = objects.iter().find(|(_, o)| o.children.contains(node));
        Ok(parent.map(|(n, _)| n.clone()))
    }

    fn is_viewport(&self, node: &Node) -> Answer<bool> {
        Ok(self.ask(node, "is_viewport")?.viewport)
    }

    fn states(&self, node: &Node) -> Answer<States> {
        Ok(self.ask(node, "states")?.states)
    }

    fn poke(&self, node: &Node) -> Answer<()> {
        self.ask(node, "poke")?;
        self.app(&node.bus).asleep.set(false);
        Ok(())
    }

    fn find_focused(&self, root: &Node) -> Answer<Option<Node>> {
        let object = self.ask(root, "find_focused")?;
        if self.app(&root.bus).gtk4 {
            return Err(Silence::Refused);
        }
        for child in &object.children {
            if self.states(child)?.focused {
                return Ok(Some(child.clone()));
            }
            if let Some(found) = self.find_focused(child)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    fn extents(&self, node: &Node, _from: CoordType) -> Answer<Rect<AtSpi>> {
        Ok(self.ask(node, "extents")?.extents)
    }

    fn selection(&self, node: &Node) -> Answer<Option<Range<i32>>> {
        Ok(self.text_of(node, "selection")?.1.selection)
    }

    fn length(&self, node: &Node) -> Answer<i32> {
        Ok(self.text_of(node, "length")?.0.len() as i32)
    }

    fn text(&self, node: &Node, range: Range<i32>) -> Answer<String> {
        let (text, _) = self.text_of(node, "text")?;
        let end = text.len().min(range.end as usize);
        Ok(text[range.start as usize..end].iter().collect())
    }

    fn embedded(&self, node: &Node, offset: i32) -> Answer<Node> {
        let (text, object) = self.text_of(node, "embedded")?;
        let before = &text[..offset as usize];
        let index = before.iter().filter(|c| **c == EMBEDDED).count();
        Ok(object.children[index].clone())
    }

    fn range_extents(
        &self,
        node: &Node,
        range: Range<i32>,
        _from: CoordType,
    ) -> Answer<Rect<AtSpi>> {
        let (_, object) = self.text_of(node, "range_extents")?;
        let letters = match self.app(&node.bus).gtk4 {
            true => 1,
            false => range.end - range.start,
        };
        let (x, y) = object.letters_at;
        if object.unsized_letters {
            return Ok(Rect::new(x, y, 0.0, 0.0));
        }
        Ok(Rect::new(
            x + f64::from(range.start) * LETTER.0,
            y,
            f64::from(letters) * LETTER.0,
            LETTER.1,
        ))
    }
}

impl Desktop for Fake {
    fn shell_version(&self) -> Option<u32> {
        Some(self.shell)
    }

    fn monitors(&self) -> Option<Monitors> {
        let screen = Described {
            at: (0, 0),
            pixels: (1600, 1000),
            scale: self.scale,
            transform: 0,
        };
        Monitors::new(LayoutMode::Logical, &[screen])
    }

    fn x11_width(&self) -> f64 {
        1600.0
    }

    fn x11_focused(&self) -> Option<bool> {
        Some(self.x11)
    }

    fn now(&self) -> Instant {
        self.clock.get()
    }
}
