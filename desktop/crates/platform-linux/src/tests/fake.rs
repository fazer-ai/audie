//! An Ubuntu that is a struct: apps with a field in focus, two selections, and a clock that only
//! moves when somebody sleeps or an app takes its time.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::time::{Duration, Instant};

use audie_platform::PlatformError;
use audie_user_text::UserText;

use crate::host::{
    Answer, Board, Chord, Clock, Contents, Item, Keyboard, Role, Silence, States, Tree, Which,
};

const TEXT: u32 = 1;
const PASSING: u32 = 2;
pub(super) const IMAGE: u32 = 3;

type Reaction = Box<dyn FnOnce(&FakeUbuntu)>;

/// An object, by its place in the list.
#[derive(Clone)]
pub(super) struct Object {
    pub states: Answer<States>,
    pub children: Vec<usize>,
    pub role: Role,
    pub toolkit: &'static str,
    pub text: Option<&'static str>,
    pub selected: Option<Range<i32>>,
    pub caret: i32,
}

impl Default for Object {
    fn default() -> Self {
        Self {
            states: Ok(States {
                showing: true,
                ..States::default()
            }),
            children: Vec::new(),
            role: Role::Other,
            toolkit: "GTK",
            text: None,
            selected: None,
            caret: 0,
        }
    }
}

impl Object {
    pub(super) fn holding(children: &[usize]) -> Self {
        Self {
            children: children.to_vec(),
            ..Self::default()
        }
    }

    pub(super) fn window(children: &[usize]) -> Self {
        Self {
            states: Ok(States {
                active: true,
                showing: true,
                focused: false,
            }),
            ..Self::holding(children)
        }
    }

    pub(super) fn field(text: &'static str) -> Self {
        Self {
            states: Ok(States {
                active: false,
                showing: true,
                focused: true,
            }),
            text: Some(text),
            ..Self::default()
        }
    }

    pub(super) fn selecting(mut self, range: Range<i32>) -> Self {
        self.selected = Some(range);
        self
    }
}

pub(super) struct FakeUbuntu {
    start: Instant,
    elapsed: Cell<Duration>,
    later: RefCell<Vec<(Duration, Reaction)>>,

    /// The first is the registry, whose children are the apps.
    pub objects: RefCell<Vec<Object>>,
    /// What an app that looks for the focus itself answers.
    pub finds: Cell<Answer<Option<usize>>>,
    /// How long each question takes.
    pub slow: Cell<Duration>,

    selections: RefCell<[Contents; 2]>,
    ours: Cell<[bool; 2]>,
    pub readable: Cell<Answer<()>>,

    pub allowed: Cell<bool>,
    pub open: Cell<bool>,
    pub keys_work: Cell<bool>,
    pub pressed: RefCell<Vec<Chord>>,
    pub modifiers_held: Cell<bool>,
}

fn at(which: Which) -> usize {
    match which {
        Which::Primary => 0,
        Which::Clipboard => 1,
    }
}

pub(super) fn item(target: u32, data: &[u8]) -> Item {
    Item {
        target,
        kind: target,
        format: 8,
        data: data.to_vec(),
    }
}

pub(super) fn plain(text: &str) -> Contents {
    Contents(vec![item(TEXT, text.as_bytes())])
}

impl FakeUbuntu {
    /// One window, with `field` in focus in it. "antes" is on the clipboard, and "velho" is what
    /// was last selected.
    pub(super) fn with(field: Object) -> Self {
        let objects = vec![
            Object::holding(&[1]),
            Object::holding(&[2]),
            Object::window(&[3]),
            field,
        ];
        Self {
            start: Instant::now(),
            elapsed: Cell::default(),
            later: RefCell::default(),
            objects: RefCell::new(objects),
            finds: Cell::new(Err(Silence::Refused)),
            slow: Cell::default(),
            selections: RefCell::new([plain("velho"), plain("antes")]),
            ours: Cell::default(),
            readable: Cell::new(Ok(())),
            allowed: Cell::new(true),
            open: Cell::default(),
            keys_work: Cell::new(true),
            pressed: RefCell::default(),
            modifiers_held: Cell::default(),
        }
    }

    pub(super) fn after(&self, millis: u64, reaction: impl FnOnce(&Self) + 'static) {
        let due = self.elapsed.get() + Duration::from_millis(millis);
        self.later.borrow_mut().push((due, Box::new(reaction)));
    }

    /// Another app copies or selects.
    pub(super) fn app_writes(&self, which: Which, contents: Contents) {
        self.put(which, contents, false);
    }

    fn put(&self, which: Which, contents: Contents, ours: bool) {
        self.selections.borrow_mut()[at(which)] = contents;
        let mut owners = self.ours.get();
        owners[at(which)] = ours;
        self.ours.set(owners);
    }

    pub(super) fn on(&self, which: Which) -> Contents {
        self.selections.borrow()[at(which)].clone()
    }

    pub(super) fn read_text(&self, which: Which) -> String {
        self.text_of(which)
            .unwrap()
            .map(UserText::into_exposed)
            .unwrap_or_default()
    }

    pub(super) fn elapsed(&self) -> Duration {
        self.elapsed.get()
    }

    fn pass(&self, time: Duration) {
        let end = self.elapsed.get() + time;
        loop {
            let next = {
                let mut later = self.later.borrow_mut();
                let first = (0..later.len()).min_by_key(|at| later[*at].0);
                first
                    .filter(|at| later[*at].0 <= end)
                    .map(|at| later.remove(at))
            };
            let Some((due, reaction)) = next else { break };
            self.elapsed.set(due.max(self.elapsed.get()));
            reaction(self);
        }
        self.elapsed.set(end);
    }

    fn ask<T>(&self, node: usize, read: impl FnOnce(&Object) -> Answer<T>) -> Answer<T> {
        self.pass(self.slow.get());
        let objects = self.objects.borrow();
        read(objects.get(node).ok_or(Silence::Refused)?)
    }
}

impl Tree for FakeUbuntu {
    type Node = usize;

    fn apps(&self) -> Answer<Vec<usize>> {
        self.children(&0)
    }

    fn children(&self, node: &usize) -> Answer<Vec<usize>> {
        self.ask(*node, |object| Ok(object.children.clone()))
    }

    fn states(&self, node: &usize) -> Answer<States> {
        self.ask(*node, |object| object.states)
    }

    fn role(&self, node: &usize) -> Answer<Role> {
        self.ask(*node, |object| Ok(object.role))
    }

    fn toolkit(&self, node: &usize) -> Answer<String> {
        self.ask(*node, |object| Ok(object.toolkit.to_owned()))
    }

    fn process(&self, _node: &usize) -> Answer<u32> {
        Ok(77)
    }

    fn find_focused(&self, _window: &usize) -> Answer<Option<usize>> {
        self.finds.get()
    }

    fn selected(&self, node: &usize) -> Answer<Option<Range<i32>>> {
        self.ask(*node, |object| {
            object.text.ok_or(Silence::Refused)?;
            Ok(object.selected.clone())
        })
    }

    fn caret(&self, node: &usize) -> Answer<i32> {
        self.ask(*node, |object| {
            object.text.map(|_| object.caret).ok_or(Silence::Refused)
        })
    }

    fn length(&self, node: &usize) -> Answer<i32> {
        self.ask(*node, |object| {
            let text = object.text.ok_or(Silence::Refused)?;
            Ok(text.chars().count().try_into().unwrap())
        })
    }

    fn text(&self, node: &usize, range: Range<i32>) -> Answer<UserText> {
        self.ask(*node, |object| {
            let letters = object.text.ok_or(Silence::Refused)?.chars();
            let start = usize::try_from(range.start).unwrap();
            let end = usize::try_from(range.end).unwrap();
            let part: String = letters.skip(start).take(end - start).collect();
            Ok(UserText::new(part))
        })
    }
}

impl Board for FakeUbuntu {
    fn text_of(&self, which: Which) -> Answer<Option<UserText>> {
        self.readable.get()?;
        let contents = self.on(which);
        let text = contents.0.iter().find(|item| item.target == TEXT);
        Ok(text.map(|item| UserText::new(String::from_utf8_lossy(&item.data))))
    }

    fn contents(&self, which: Which) -> Answer<Contents> {
        self.readable.get()?;
        Ok(self.on(which))
    }

    fn replace(&self, which: Which, contents: &Contents) -> Answer<()> {
        self.put(which, contents.clone(), true);
        Ok(())
    }

    fn write_passing(&self, which: Which, text: &UserText) -> Answer<()> {
        let mut contents = plain(text.expose());
        contents.0.push(item(PASSING, b""));
        self.put(which, contents, true);
        Ok(())
    }

    fn is_ours(&self, which: Which) -> bool {
        self.ours.get()[at(which)]
    }
}

impl Keyboard for FakeUbuntu {
    fn open(&self) -> Result<(), PlatformError> {
        if !self.allowed.get() {
            return Err(PlatformError::NotAllowed);
        }
        self.open.set(true);
        Ok(())
    }

    fn press(&self, chord: Chord) -> Result<(), PlatformError> {
        assert!(self.open.get(), "keys with no permission open");
        if !self.keys_work.get() {
            return Err(PlatformError::Failed {
                detail: String::new(),
            });
        }
        self.pressed.borrow_mut().push(chord);
        Ok(())
    }

    fn close(&self) {
        self.open.set(false);
    }

    fn modifiers_held(&self) -> bool {
        self.modifiers_held.get()
    }
}

impl Clock for FakeUbuntu {
    fn now(&self) -> Instant {
        self.start + self.elapsed.get()
    }

    fn sleep(&self, time: Duration) {
        self.pass(time);
    }
}
