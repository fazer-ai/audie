//! A Mac that is a struct: an app in front, a field in focus, a clipboard, and a clock that only
//! moves when somebody sleeps.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::time::{Duration, Instant};

use audie_user_text::UserText;

use crate::host::{
    App, Clock, Contents, Desktop, Item, KeyEvent, Keyboard, Letter, NotPosted, Pasteboard,
    Silence, Tree, Trust, Unreadable,
};

pub(super) const TEXT: &str = "public.utf8-plain-text";
const PASSING: &str = "passing";

const KEY_C: u16 = 34;
const KEY_V: u16 = 47;

type Reaction = Box<dyn FnOnce(&FakeMac)>;

/// An accessibility element, whose parent is the next one in the list.
#[derive(Clone)]
pub(super) struct Node {
    pub role: &'static str,
    pub subrole: &'static str,
    pub selected: Result<&'static str, Silence>,
    pub marked: Result<&'static str, Silence>,
    pub text: Vec<u16>,
    pub range: Result<Range<usize>, Silence>,
    pub knows_length: bool,
}

impl Default for Node {
    fn default() -> Self {
        Self {
            role: "AXTextArea",
            subrole: "",
            selected: Err(Silence::Nothing),
            marked: Err(Silence::Unknown),
            text: Vec::new(),
            range: Err(Silence::Unknown),
            knows_length: true,
        }
    }
}

pub(super) struct FakeMac {
    start: Instant,
    elapsed: Cell<Duration>,
    later: RefCell<Vec<(Duration, Reaction)>>,

    pub trusted: Cell<bool>,
    pub trusted_for_all: Cell<Option<bool>>,
    pub allowed: RefCell<Vec<&'static str>>,

    pub front: RefCell<Option<App>>,
    pub secure_input: Cell<bool>,

    pub tree: RefCell<Result<Vec<Node>, Silence>>,
    pub focus_asked: Cell<usize>,

    pub clipboard: RefCell<Contents>,
    pub count: Cell<isize>,
    pub readable: Cell<bool>,
    /// Runs once, in the middle of the next read of the clipboard.
    pub during_snapshot: RefCell<Option<Reaction>>,
    /// The same, for the next time only its text is read.
    pub during_text: RefCell<Option<Reaction>>,

    pub posted: RefCell<Vec<KeyEvent>>,
    pub modifiers_held: Cell<bool>,
    pub knows_layout: Cell<bool>,
    /// Posting this one fails, counting from zero.
    pub fails_at: Cell<Option<usize>>,
    /// What the app does with the next shortcut it gets.
    pub on_shortcut: RefCell<Option<Reaction>>,
}

impl FakeMac {
    /// TextEdit in front with nothing selected, full permission, and "antes" on the clipboard.
    pub(super) fn new() -> Self {
        Self {
            start: Instant::now(),
            elapsed: Cell::default(),
            later: RefCell::default(),
            trusted: Cell::new(true),
            trusted_for_all: Cell::new(Some(true)),
            allowed: RefCell::default(),
            front: RefCell::new(Some(app("com.apple.TextEdit", 10))),
            secure_input: Cell::new(false),
            tree: RefCell::new(Ok(vec![Node::default()])),
            focus_asked: Cell::default(),
            clipboard: RefCell::new(plain("antes")),
            count: Cell::new(100),
            readable: Cell::new(true),
            during_snapshot: RefCell::default(),
            during_text: RefCell::default(),
            posted: RefCell::default(),
            modifiers_held: Cell::new(false),
            knows_layout: Cell::new(true),
            fails_at: Cell::default(),
            on_shortcut: RefCell::default(),
        }
    }

    pub(super) fn after(&self, millis: u64, reaction: impl FnOnce(&FakeMac) + 'static) {
        let at = self.elapsed.get() + Duration::from_millis(millis);
        self.later.borrow_mut().push((at, Box::new(reaction)));
    }

    pub(super) fn on_shortcut(&self, reaction: impl FnOnce(&FakeMac) + 'static) {
        *self.on_shortcut.borrow_mut() = Some(Box::new(reaction));
    }

    /// The app answers the copy with `text` after `millis`.
    pub(super) fn copies(&self, text: &'static str, millis: u64) {
        self.on_shortcut(move |mac| mac.after(millis, move |mac| mac.app_writes(&plain(text))));
    }

    pub(super) fn app_writes(&self, contents: &Contents) {
        self.replace(contents);
    }

    pub(super) fn switch_to(&self, other: App) {
        *self.front.borrow_mut() = Some(other);
    }

    pub(super) fn focus(&self, nodes: Vec<Node>) {
        *self.tree.borrow_mut() = Ok(nodes);
    }

    pub(super) fn has(&self, contents: &Contents) -> bool {
        *self.clipboard.borrow() == *contents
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

    fn answer(
        &self,
        index: usize,
        read: impl FnOnce(&Node) -> Result<&'static str, Silence>,
    ) -> Result<UserText, Silence> {
        self.node(index, read)
            .unwrap_or(Err(Silence::Unknown))
            .map(UserText::new)
    }
}

pub(super) fn app(bundle: &str, process: u32) -> App {
    App {
        process,
        bundle: Some(bundle.to_owned()),
    }
}

pub(super) fn plain(text: &str) -> Contents {
    Contents(vec![Item(vec![(TEXT.to_owned(), text.into())])])
}

impl Trust for FakeMac {
    fn trusted(&self) -> bool {
        self.trusted.get()
    }

    fn trusted_for_all(&self) -> Option<bool> {
        self.trusted_for_all.get()
    }

    fn trusted_for(&self, bundle: &str) -> bool {
        self.allowed.borrow().contains(&bundle)
    }
}

impl Desktop for FakeMac {
    fn front_app(&self) -> Option<App> {
        self.front.borrow().clone()
    }

    fn secure_input(&self) -> bool {
        self.secure_input.get()
    }
}

impl Tree for FakeMac {
    type Element = usize;

    fn focused(&self) -> Result<usize, Silence> {
        self.focus_asked.set(self.focus_asked.get() + 1);
        self.tree.borrow().as_ref().map(|_| 0).map_err(|s| *s)
    }

    fn parent(&self, element: &usize) -> Option<usize> {
        self.node(element + 1, |_| element + 1)
    }

    fn process(&self, element: &usize) -> Option<u32> {
        u32::try_from(*element).ok().map(|index| 1000 + index)
    }

    fn role(&self, element: &usize) -> Option<String> {
        self.node(*element, |node| node.role.to_owned())
    }

    fn subrole(&self, element: &usize) -> Option<String> {
        self.node(*element, |node| node.subrole.to_owned())
    }

    fn selected_text(&self, element: &usize) -> Result<UserText, Silence> {
        self.answer(*element, |node| node.selected)
    }

    fn marked_text(&self, element: &usize) -> Result<UserText, Silence> {
        self.answer(*element, |node| node.marked)
    }

    fn selected_range(&self, element: &usize) -> Result<Range<usize>, Silence> {
        self.node(*element, |node| node.range.clone())
            .unwrap_or(Err(Silence::Unknown))
    }

    fn length(&self, element: &usize) -> Result<usize, Silence> {
        self.node(*element, |node| {
            node.knows_length.then_some(node.text.len())
        })
        .flatten()
        .ok_or(Silence::Unknown)
    }

    fn text_in(&self, element: &usize, range: Range<usize>) -> Result<UserText, Silence> {
        self.node(*element, |node| {
            node.text.get(range).map(String::from_utf16_lossy)
        })
        .flatten()
        .map(UserText::new)
        .ok_or(Silence::Unknown)
    }
}

impl Keyboard for FakeMac {
    fn key_for(&self, letter: Letter) -> Option<u16> {
        self.knows_layout.get().then_some(match letter {
            Letter::C => KEY_C,
            Letter::V => KEY_V,
        })
    }

    fn modifiers_held(&self) -> bool {
        self.modifiers_held.get()
    }

    fn post(&self, event: KeyEvent) -> Result<(), NotPosted> {
        if self.fails_at.get() == Some(self.posted.borrow().len()) {
            self.fails_at.set(None);
            return Err(NotPosted);
        }
        self.posted.borrow_mut().push(event);
        if event.down && event.command && [KEY_C, KEY_V].contains(&event.code) {
            self.run(&self.on_shortcut);
        }
        Ok(())
    }
}

impl Pasteboard for FakeMac {
    fn change_count(&self) -> isize {
        self.count.get()
    }

    fn contents(&self) -> Result<Contents, Unreadable> {
        self.run(&self.during_snapshot);
        if self.readable.get() {
            Ok(self.clipboard.borrow().clone())
        } else {
            Err(Unreadable)
        }
    }

    fn text(&self) -> Option<UserText> {
        self.run(&self.during_text);
        let clipboard = self.clipboard.borrow();
        let (_, data) = clipboard
            .0
            .first()?
            .0
            .iter()
            .find(|(kind, _)| kind == TEXT)?;
        Some(UserText::new(String::from_utf8_lossy(data)))
    }

    fn replace(&self, contents: &Contents) {
        self.clipboard.replace(contents.clone());
        self.count.set(self.count.get() + 1);
    }

    fn write_passing(&self, text: &UserText) {
        let mut contents = plain(text.expose());
        contents.0[0].0.push((PASSING.to_owned(), Vec::new()));
        self.replace(&contents);
    }
}

impl Clock for FakeMac {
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
