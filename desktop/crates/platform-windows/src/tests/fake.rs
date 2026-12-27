//! A Windows that is a struct: a window in front, a field in focus, a clipboard, and a clock that
//! only moves when somebody sleeps.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::{Duration, Instant};

use audie_platform::Surroundings;
use audie_user_text::UserText;

use crate::focus::{self, Selected};
use crate::formats::{self, UNICODE_TEXT};
use crate::host::{
    Board, BoardError, Clock, Contents, Desktop, Focus, Integrity, Keyboard, NotPosted, Seen,
    Silence, State, Stroke, Tree, Window,
};
use crate::keys::{C, INSERT, V};

pub(super) const MEDIUM: u32 = 0x2000;
pub(super) const HIGH: u32 = 0x3000;

type Reaction = Box<dyn FnOnce(&FakeWindows)>;

/// An element, whose parent is the next one in the list.
#[derive(Clone)]
pub(super) struct Node {
    pub framework: &'static str,
    pub password: Result<bool, Silence>,
    pub selected: Result<&'static str, Silence>,
    pub around: Result<(&'static str, &'static str), Silence>,
}

impl Default for Node {
    fn default() -> Self {
        Self {
            framework: "Win32",
            password: Ok(false),
            selected: Ok(""),
            around: Err(Silence::Unknown),
        }
    }
}

pub(super) struct FakeWindows {
    start: Instant,
    elapsed: Cell<Duration>,
    later: RefCell<Vec<(Duration, Reaction)>>,

    pub front: RefCell<Option<Window>>,
    /// Of the processes that are not an ordinary one.
    pub integrity: RefCell<HashMap<u32, Integrity>>,
    pub own_integrity: Cell<Option<u32>>,
    pub program: Cell<Option<&'static str>>,

    pub tree: RefCell<Result<Vec<Node>, Silence>>,
    pub asked: Cell<usize>,

    pub clipboard: RefCell<Contents>,
    pub sequence: Cell<u32>,
    /// The mark of the last write, when it is of this app.
    ours: Cell<Option<u32>>,
    /// Another app has the clipboard open until then.
    pub busy_until: Cell<Duration>,
    pub savable: Cell<bool>,
    /// The next write empties the clipboard and fails.
    pub fails_to_write: Cell<bool>,
    /// Runs once, right after the next time the whole clipboard is read.
    pub after_saving: RefCell<Option<Reaction>>,

    /// Runs once, right before the next time the text is read.
    pub before_reading: RefCell<Option<Reaction>>,

    pub posted: RefCell<Vec<Stroke>>,
    pub held: RefCell<Vec<u16>>,
    pub takes_keys: Cell<bool>,
    /// What the app does with the next shortcut it gets.
    on_shortcut: RefCell<Option<Reaction>>,
}

impl FakeWindows {
    /// Notepad in front with nothing selected, and "antes" on the clipboard.
    pub(super) fn new() -> Self {
        Self {
            start: Instant::now(),
            elapsed: Cell::default(),
            later: RefCell::default(),
            front: RefCell::new(Some(window("Notepad", 10))),
            integrity: RefCell::default(),
            own_integrity: Cell::new(Some(MEDIUM)),
            program: Cell::new(Some("notepad.exe")),
            tree: RefCell::new(Ok(vec![Node::default()])),
            asked: Cell::default(),
            clipboard: RefCell::new(plain("antes")),
            sequence: Cell::new(100),
            ours: Cell::default(),
            busy_until: Cell::default(),
            savable: Cell::new(true),
            fails_to_write: Cell::new(false),
            after_saving: RefCell::default(),
            before_reading: RefCell::default(),
            posted: RefCell::default(),
            held: RefCell::default(),
            takes_keys: Cell::new(true),
            on_shortcut: RefCell::default(),
        }
    }

    pub(super) fn after(&self, millis: u64, reaction: impl FnOnce(&FakeWindows) + 'static) {
        let at = self.elapsed.get() + Duration::from_millis(millis);
        self.later.borrow_mut().push((at, Box::new(reaction)));
    }

    pub(super) fn on_shortcut(&self, reaction: impl FnOnce(&FakeWindows) + 'static) {
        *self.on_shortcut.borrow_mut() = Some(Box::new(reaction));
    }

    /// The app answers the copy with `text` after `millis`.
    pub(super) fn copies(&self, text: &'static str, millis: u64) {
        self.on_shortcut(move |windows| {
            windows.after(millis, move |windows| windows.app_writes(&plain(text)));
        });
    }

    pub(super) fn app_writes(&self, contents: &Contents) {
        self.clipboard.replace(contents.clone());
        // Windows counts the emptying and each format.
        self.sequence.set(self.sequence.get() + 3);
        self.ours.set(None);
    }

    pub(super) fn switch_to(&self, other: Window) {
        *self.front.borrow_mut() = Some(other);
    }

    pub(super) fn focus(&self, nodes: Vec<Node>) {
        *self.tree.borrow_mut() = Ok(nodes);
    }

    pub(super) fn is_silent(&self, silence: Silence) {
        *self.tree.borrow_mut() = Err(silence);
    }

    pub(super) fn has(&self, contents: &Contents) -> bool {
        *self.clipboard.borrow() == *contents
    }

    pub(super) fn untouched(&self) -> bool {
        self.sequence.get() == 100 && self.posted.borrow().is_empty()
    }

    pub(super) fn elapsed(&self) -> Duration {
        self.elapsed.get()
    }

    fn run(&self, reaction: &RefCell<Option<Reaction>>) {
        let reaction = reaction.borrow_mut().take();
        if let Some(reaction) = reaction {
            reaction(self);
        }
    }

    fn node<T>(&self, index: usize, read: impl FnOnce(&Node) -> T) -> Option<T> {
        self.tree.borrow().as_ref().ok()?.get(index).map(read)
    }

    fn free(&self) -> Result<(), BoardError> {
        if self.elapsed.get() < self.busy_until.get() {
            return Err(BoardError::Busy);
        }
        Ok(())
    }

    fn seen<T>(&self, value: T) -> Seen<T> {
        Seen {
            value,
            sequence: self.sequence.get(),
        }
    }
}

pub(super) fn window(class: &str, process: u32) -> Window {
    Window {
        handle: 7,
        process,
        class: class.to_owned(),
    }
}

pub(super) fn plain(text: &str) -> Contents {
    formats::from_text(&UserText::new(text))
}

impl Desktop for FakeWindows {
    fn front_window(&self) -> Option<Window> {
        self.front.borrow().clone()
    }

    fn integrity(&self, process: u32) -> Integrity {
        let special = self.integrity.borrow().get(&process).copied();
        special.unwrap_or(Integrity::Level(MEDIUM))
    }

    fn own_integrity(&self) -> Option<u32> {
        self.own_integrity.get()
    }

    fn program(&self, _process: u32) -> Option<String> {
        self.program.get().map(str::to_owned)
    }
}

impl Focus for FakeWindows {
    fn selection(&self) -> Selected {
        focus::selection(self)
    }

    fn is_protected(&self) -> bool {
        focus::is_protected(self)
    }

    fn surroundings(&self) -> Option<Surroundings> {
        focus::surroundings(self)
    }
}

impl Tree for FakeWindows {
    type Element = usize;

    fn focused(&self) -> Result<usize, Silence> {
        self.tree.borrow().as_ref().map(|_| 0).map_err(|s| *s)
    }

    fn parent(&self, element: &usize) -> Option<usize> {
        self.node(element + 1, |_| element + 1)
    }

    fn process(&self, element: &usize) -> Option<u32> {
        u32::try_from(*element).ok().map(|index| 1000 + index)
    }

    fn is_password(&self, element: &usize) -> Result<bool, Silence> {
        self.node(*element, |node| node.password)
            .unwrap_or(Err(Silence::Unknown))
    }

    fn framework(&self, element: &usize) -> Option<String> {
        self.node(*element, |node| node.framework.to_owned())
    }

    fn selected_text(&self, element: &usize) -> Result<String, Silence> {
        self.asked.set(self.asked.get() + 1);
        self.node(*element, |node| node.selected.map(str::to_owned))
            .unwrap_or(Err(Silence::Unknown))
    }

    fn around(&self, element: &usize, _reach: i32) -> Result<(String, String), Silence> {
        self.node(*element, |node| node.around)
            .unwrap_or(Err(Silence::Unknown))
            .map(|(before, after)| (before.to_owned(), after.to_owned()))
    }
}

impl Keyboard for FakeWindows {
    fn modifiers_held(&self) -> Vec<u16> {
        self.held.borrow().clone()
    }

    fn post(&self, strokes: &[Stroke]) -> Result<(), NotPosted> {
        self.posted.borrow_mut().extend(strokes);
        if !self.takes_keys.get() {
            return Err(NotPosted);
        }
        if strokes
            .iter()
            .any(|s| s.down && [C, V, INSERT].contains(&s.key))
        {
            self.run(&self.on_shortcut);
        }
        Ok(())
    }
}

impl Board for FakeWindows {
    fn sequence(&self) -> u32 {
        self.sequence.get()
    }

    fn contents(&self) -> Result<Seen<Contents>, BoardError> {
        self.free()?;
        if !self.savable.get() {
            return Err(BoardError::Failed);
        }
        let seen = self.seen(self.clipboard.borrow().clone());
        self.run(&self.after_saving);
        Ok(seen)
    }

    fn text(&self) -> Result<Seen<Option<UserText>>, BoardError> {
        self.free()?;
        self.run(&self.before_reading);
        let clipboard = self.clipboard.borrow();
        let text = clipboard
            .0
            .iter()
            .find(|(format, _)| *format == UNICODE_TEXT);
        Ok(self.seen(text.map(|(_, bytes)| formats::to_text(bytes))))
    }

    fn replace(&self, contents: &Contents, state: State) -> Result<Option<State>, BoardError> {
        self.free()?;
        let same = match state {
            State::Numbered(number) => self.sequence.get() == number,
            State::Ours(mark) => self.ours.get() == Some(mark),
        };
        if !same {
            return Ok(None);
        }
        if self.fails_to_write.take() {
            self.app_writes(&Contents::default());
            return Err(BoardError::Failed);
        }
        let mark = self.sequence.get();
        self.app_writes(contents);
        self.ours.set(Some(mark));
        Ok(Some(State::Ours(mark)))
    }
}

impl Clock for FakeWindows {
    fn now(&self) -> Instant {
        self.start + self.elapsed.get()
    }

    fn sleep(&self, time: Duration) {
        let end = self.elapsed.get() + time;
        loop {
            let due = {
                let mut later = self.later.borrow_mut();
                let next = (0..later.len())
                    .filter(|&i| later[i].0 <= end)
                    .min_by_key(|&i| later[i].0);
                next.map(|i| later.remove(i))
            };
            let Some((at, reaction)) = due else { break };
            self.elapsed.set(at.max(self.elapsed.get()));
            reaction(self);
        }
        self.elapsed.set(end);
    }
}
