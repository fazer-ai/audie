//! The buttons of the bar as the tree a screen reader walks.
//!
//! The bar is one picture, so the system sees no button in it. Each window of the bar gives
//! [`Buttons`] to the adapter AccessKit has for its system, which speaks NSAccessibility, UI
//! Automation or AT-SPI.
//!
//! Nothing here is ever in focus nor says that it can be, because the bar takes no focus, and
//! nothing is a live region, because a screen reader would talk over the voice of a reading.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use accesskit::{
    Action as Asked, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node,
    NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate,
};
use audie_overlay::{Action, Area, Control, PointerEvent};

/// What a screen reader calls the bar itself.
pub const BAR: &str = "fazer.ai audie";

const ROOT: NodeId = NodeId(0);

/// Where the picture is in the window, and how many of the pixels AccessKit counts in are in one of
/// the picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub scale: f64,
}

impl Place {
    /// A window that is the picture and nothing else.
    pub const WHOLE: Self = Self {
        x: 0.0,
        y: 0.0,
        scale: 1.0,
    };
}

/// The buttons that are up. The clones are of the same ones: the window changes them, and the system
/// asks for them, from any thread.
#[derive(Debug, Clone, Default)]
pub struct Buttons(Arc<Mutex<Vec<(Control, Rect)>>>);

impl Buttons {
    /// Whether anything changed, so that the system has to be told.
    #[must_use]
    pub fn set(&self, controls: Vec<Control>, place: Place) -> bool {
        let new: Vec<_> = controls
            .into_iter()
            .map(|control| {
                let area = rect(control.area, place);
                (control, area)
            })
            .collect();
        let mut buttons = self.lock();
        let changed = *buttons != new;
        *buttons = new;
        changed
    }

    /// The whole tree, as it is now.
    #[must_use]
    pub fn tree(&self) -> TreeUpdate {
        let buttons = self.lock();
        // On macOS the panel is a window already, and another one in it would be one more stop on the
        // way to the buttons.
        let mut bar = Node::new(if cfg!(target_os = "macos") {
            Role::GenericContainer
        } else {
            Role::Window
        });
        bar.set_label(BAR);
        bar.set_children(
            buttons
                .iter()
                .map(|(control, _)| id(control.action))
                .collect::<Vec<_>>(),
        );
        let buttons = buttons.iter().map(|(control, area)| {
            let mut button = Node::new(Role::Button);
            button.set_label(control.name.as_str());
            button.set_bounds(*area);
            button.add_action(Asked::Click);
            (id(control.action), button)
        });
        TreeUpdate {
            nodes: std::iter::once((ROOT, bar)).chain(buttons).collect(),
            tree: Some(TreeInfo::new(ROOT)),
            tree_id: TreeId::ROOT,
            focus: ROOT,
        }
    }

    /// What answers the system when a button is pressed: `tell` gets it beside what the pointer does.
    pub fn presses<T: FnMut(PointerEvent)>(&self, tell: T) -> Presses<T> {
        Presses {
            buttons: self.clone(),
            tell,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<(Control, Rect)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl ActivationHandler for Buttons {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        Some(self.tree())
    }
}

/// The buttons are kept all the same: they are a few words.
impl DeactivationHandler for Buttons {
    fn deactivate_accessibility(&mut self) {}
}

pub struct Presses<T> {
    buttons: Buttons,
    tell: T,
}

impl<T: FnMut(PointerEvent)> ActionHandler for Presses<T> {
    fn do_action(&mut self, request: ActionRequest) {
        // A request for the focus, for one, is of no use here.
        if request.action != Asked::Click {
            return;
        }
        let chosen = {
            let buttons = self.buttons.lock();
            let mut actions = buttons.iter().map(|(control, _)| control.action);
            actions.find(|action| id(*action) == request.target_node)
        };
        if let Some(action) = chosen {
            (self.tell)(PointerEvent::Chosen(action));
        }
    }
}

/// Two faces of one button are the same one with another name, so whoever pressed it is still on it.
const fn id(action: Action) -> NodeId {
    NodeId(match action {
        Action::Pause | Action::Resume => 1,
        Action::OpenText | Action::CloseText => 2,
        Action::Stop => 3,
        Action::Cancel => 4,
        Action::Copy => 5,
    })
}

/// A window on the screen, as AccessKit takes it.
#[must_use]
pub fn screen_rect((left, top): (i32, i32), (width, height): (i32, i32)) -> Rect {
    Rect::new(
        left.into(),
        top.into(),
        (left + width).into(),
        (top + height).into(),
    )
}

fn rect(area: Area, place: Place) -> Rect {
    let (x, y) = (f64::from(area.x), f64::from(area.y));
    let (right, bottom) = (x + f64::from(area.width), y + f64::from(area.height));
    Rect::new(
        place.x + x * place.scale,
        place.y + y * place.scale,
        place.x + right * place.scale,
        place.y + bottom * place.scale,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(action: Action, name: &str, x: f32) -> Control {
        Control {
            action,
            name: name.to_owned(),
            area: Area {
                x,
                y: 26.0,
                width: 24.0,
                height: 24.0,
            },
        }
    }

    fn reading() -> Vec<Control> {
        vec![
            control(Action::Pause, "Pausar leitura", 60.0),
            control(Action::Stop, "Parar leitura", 90.0),
        ]
    }

    fn named(tree: &TreeUpdate) -> Vec<(NodeId, String)> {
        let buttons = tree.nodes.iter().filter(|(_, n)| n.role() == Role::Button);
        buttons
            .map(|(id, node)| (*id, node.label().unwrap().to_owned()))
            .collect()
    }

    fn ask(action: Asked, target_node: NodeId) -> ActionRequest {
        ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        }
    }

    #[test]
    fn each_button_has_its_name_its_place_and_its_press() {
        let buttons = Buttons::default();
        let place = Place {
            x: 100.0,
            y: 10.0,
            scale: 2.0,
        };
        assert!(buttons.set(reading(), place));
        let tree = buttons.tree();
        let (_, bar) = &tree.nodes[0];
        assert_eq!(bar.children(), [id(Action::Pause), id(Action::Stop)]);
        let (_, pause) = &tree.nodes[1];
        assert_eq!(pause.label(), Some("Pausar leitura"));
        assert_eq!(pause.bounds(), Some(Rect::new(220.0, 62.0, 268.0, 110.0)));
        assert!(pause.supports_action(Asked::Click));
    }

    #[test]
    fn nothing_takes_the_focus_or_talks_by_itself() {
        let buttons = Buttons::default();
        let _changed = buttons.set(reading(), Place::WHOLE);
        let tree = buttons.tree();
        assert_eq!(tree.focus, ROOT);
        for (_, node) in &tree.nodes {
            assert!(!node.supports_action(Asked::Focus));
            assert_eq!(node.live(), None);
        }
    }

    #[test]
    fn a_button_that_changes_its_face_is_the_same_with_another_name() {
        let buttons = Buttons::default();
        assert!(buttons.set(reading(), Place::WHOLE));
        let before = named(&buttons.tree());
        let mut paused = reading();
        paused[0] = control(Action::Resume, "Retomar leitura", 60.0);
        assert!(buttons.set(paused.clone(), Place::WHOLE));
        let after = named(&buttons.tree());
        assert_eq!(before[0].0, after[0].0);
        assert_eq!(after[0].1, "Retomar leitura");
        assert!(!buttons.set(paused, Place::WHOLE));
    }

    #[test]
    fn a_press_is_told_and_nothing_else_is() {
        let (send, told) = std::sync::mpsc::channel();
        let buttons = Buttons::default();
        let _changed = buttons.set(reading(), Place::WHOLE);
        let mut presses = buttons.presses(move |event| send.send(event).unwrap());
        presses.do_action(ask(Asked::Click, id(Action::Stop)));
        assert_eq!(told.try_recv(), Ok(PointerEvent::Chosen(Action::Stop)));
        presses.do_action(ask(Asked::Focus, id(Action::Stop)));
        presses.do_action(ask(Asked::Click, id(Action::Cancel)));
        presses.do_action(ask(Asked::Click, ROOT));
        let _changed = buttons.set(Vec::new(), Place::WHOLE);
        presses.do_action(ask(Asked::Click, id(Action::Stop)));
        assert!(told.try_recv().is_err());
    }

    #[test]
    fn a_hidden_bar_has_no_button() {
        let buttons = Buttons::default();
        let _changed = buttons.set(reading(), Place::WHOLE);
        assert!(buttons.set(Vec::new(), Place::WHOLE));
        assert!(named(&buttons.tree()).is_empty());
    }
}
