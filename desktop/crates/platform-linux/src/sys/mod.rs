//! The calls to Ubuntu, one kind per file. Nothing here decides anything.

pub(crate) mod bar;
mod chooser;
pub(crate) mod gsettings;
mod hands;
mod monitors;
mod offers;
mod portal;
mod requests;
pub(crate) mod screen;
mod screenshot;
mod selections;
pub(crate) mod shell;
pub(crate) mod shortcuts;
mod tree;
mod xserver;

use std::ops::Range;
use std::thread;
use std::time::{Duration, Instant};

use audie_platform::PlatformError;
use audie_user_text::UserText;

pub(crate) use hands::Hands;
pub(crate) use portal::Portal;
use selections::Selections;
use tree::Bus;
pub(crate) use tree::Node;

use crate::host::{Answer, Board, Chord, Clock, Contents, Keyboard, Role, States, Tree, Which};

/// This desktop.
pub(crate) struct Ubuntu {
    bus: Bus,
    selections: Selections,
    hands: Hands,
}

impl Ubuntu {
    pub(crate) fn new(hands: Hands) -> Self {
        Self {
            bus: Bus::default(),
            selections: Selections::default(),
            hands,
        }
    }
}

impl Tree for Ubuntu {
    type Node = Node;

    fn apps(&self) -> Answer<Vec<Node>> {
        self.bus.apps()
    }

    fn children(&self, node: &Node) -> Answer<Vec<Node>> {
        self.bus.children(node)
    }

    fn states(&self, node: &Node) -> Answer<States> {
        self.bus.states(node)
    }

    fn role(&self, node: &Node) -> Answer<Role> {
        self.bus.role(node)
    }

    fn toolkit(&self, node: &Node) -> Answer<String> {
        self.bus.toolkit(node)
    }

    fn process(&self, node: &Node) -> Answer<u32> {
        self.bus.process(node)
    }

    fn find_focused(&self, window: &Node) -> Answer<Option<Node>> {
        self.bus.find_focused(window)
    }

    fn selected(&self, node: &Node) -> Answer<Option<Range<i32>>> {
        self.bus.selected(node)
    }

    fn caret(&self, node: &Node) -> Answer<i32> {
        self.bus.text_property(node, "CaretOffset")
    }

    fn length(&self, node: &Node) -> Answer<i32> {
        self.bus.text_property(node, "CharacterCount")
    }

    fn text(&self, node: &Node, range: Range<i32>) -> Answer<UserText> {
        self.bus.text(node, range)
    }
}

impl Board for Ubuntu {
    fn text_of(&self, which: Which) -> Answer<Option<UserText>> {
        self.selections.with(|board| board.text(which))
    }

    fn contents(&self, which: Which) -> Answer<Contents> {
        self.selections.with(|board| board.contents(which))
    }

    fn replace(&self, which: Which, contents: &Contents) -> Answer<()> {
        self.selections.with(|board| board.replace(which, contents))
    }

    fn write_passing(&self, which: Which, text: &UserText) -> Answer<()> {
        self.selections
            .with(|board| board.write_passing(which, text))
    }

    fn is_ours(&self, which: Which) -> bool {
        self.selections
            .with(|board| board.is_ours(which))
            .unwrap_or(false)
    }
}

impl Keyboard for Ubuntu {
    fn open(&self) -> Result<(), PlatformError> {
        self.hands.open()
    }

    fn press(&self, chord: Chord) -> Result<(), PlatformError> {
        self.hands.press(chord)
    }

    fn close(&self) {
        self.hands.close();
    }

    fn modifiers_held(&self) -> bool {
        self.hands.modifiers_held()
    }
}

impl Clock for Ubuntu {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, time: Duration) {
        thread::sleep(time);
    }
}
