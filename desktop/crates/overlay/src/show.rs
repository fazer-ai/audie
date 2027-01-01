//! What the thread of the bar does, with the time given to it: it takes messages, and draws when it
//! is due.

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::content::{Content, Item};
use crate::draw::{Drawn, draw};
use crate::motion::FRAME;
use crate::stage::{Animation, Frame, Moving, Program, Subject};
use crate::text::Fonts;
use crate::view::{Action, Look, Names, Notice, View};
use crate::window::{BarWindow, PointerEvent};

/// A notice is for a moment, and a time without end would not fit in a clock.
const LONGEST_NOTICE: Duration = Duration::from_secs(3_600);

pub(crate) enum Message {
    Show(View),
    Hide,
    Notice(Notice, Duration),
    Word(Option<Range<usize>>),
    Level(f32),
    Look(Look),
    Names(Names),
    Pointer(PointerEvent),
}

/// A subject laid out, and what of it moves.
struct Scene {
    subject: Subject,
    scale: f32,
    content: Content,
    moving: Moving,
}

/// What is on the screen.
struct Up {
    frame: Frame,
    /// Of the picture, in pixels.
    size: (u32, u32),
    /// Where the content is in the picture.
    origin: (f32, f32),
}

pub(crate) struct Show {
    window: Box<dyn BarWindow>,
    actions: Box<dyn FnMut(Action) + Send>,
    look: Look,
    names: Names,
    fonts: Fonts,
    program: Program,
    animation: Animation,
    scene: Option<Scene>,
    up: Option<Up>,
    /// The picture up is not of the scene, even if the frame is the same.
    stale: bool,
    /// When the last picture went up.
    last: Option<Instant>,
    pointer: Option<(f64, f64)>,
    pressed: Option<Action>,
}

impl Show {
    pub(crate) fn new(
        window: Box<dyn BarWindow>,
        look: Look,
        actions: Box<dyn FnMut(Action) + Send>,
        now: Instant,
    ) -> Self {
        Self {
            window,
            actions,
            look,
            names: Names::default(),
            fonts: Fonts::load(),
            program: Program::default(),
            animation: Animation::new(now),
            scene: None,
            up: None,
            stale: false,
            last: None,
            pointer: None,
            pressed: None,
        }
    }

    pub(crate) fn receive(&mut self, message: Message, now: Instant) {
        match message {
            Message::Show(view) => self.program.show(view),
            Message::Hide => self.program.hide(),
            Message::Notice(notice, time) => {
                self.program.notice(notice, now + time.min(LONGEST_NOTICE));
            }
            Message::Word(word) => self.program.word(word),
            Message::Level(level) => {
                if self.program.listening() {
                    self.animation.meter.level(level, now);
                }
            }
            Message::Look(look) => {
                if look != self.look {
                    self.look = look;
                    self.stale = true;
                }
            }
            Message::Names(names) => {
                if names != self.names {
                    self.names = names;
                    self.stale = true;
                }
            }
            Message::Pointer(event) => self.point(event),
        }
    }

    /// Draws what is due. Tells when to be called again if no message comes, and `None` is never.
    pub(crate) fn turn(&mut self, now: Instant) -> Option<Instant> {
        if let Some(due) = self.last.map(|last| last + FRAME).filter(|due| *due > now) {
            return Some(due);
        }
        let on = self.program.on(now);
        let still = self.look.reduced_motion;
        if let Some(subject) = on {
            self.stage(subject, now);
            self.animation.appear(now, still);
        } else {
            self.animation.vanish(now, still);
            if self.animation.gone(now) {
                self.take_down();
                return None;
            }
        }
        self.put_up(now);

        let moves = self
            .scene
            .as_ref()
            .is_some_and(|scene| self.animation.moving(scene.moving, now, still));
        let next = moves.then(|| now + FRAME);
        [next, self.program.next_change()]
            .into_iter()
            .flatten()
            .min()
    }

    /// Lays the subject out, unless it is there already.
    fn stage(&mut self, subject: Subject, now: Instant) {
        let scale = self.window.scale().max(0.5) as f32;
        let scene = match self.scene.take() {
            Some(scene) if scene.scale == scale && scene.subject == subject => scene,
            before => self.lay_out(subject, scale, before.as_ref(), now),
        };
        if let Some(line) = first_line(&scene) {
            self.animation
                .scroll_to(line, now, self.look.reduced_motion);
        }
        self.scene = Some(scene);
    }

    fn lay_out(
        &mut self,
        subject: Subject,
        scale: f32,
        before: Option<&Scene>,
        now: Instant,
    ) -> Scene {
        let same_scale = before.filter(|scene| scene.scale == scale);
        let content = Content::new(
            &subject,
            &mut self.fonts,
            scale,
            same_scale.map(|scene| (&scene.subject, &scene.content)),
        );
        let news = !before.is_some_and(|scene| scene.subject.same_kind(&subject));
        let scene = Scene {
            moving: Moving {
                meter: content
                    .items
                    .iter()
                    .any(|item| matches!(item, Item::Meter(_))),
                dots: content
                    .items
                    .iter()
                    .any(|item| matches!(item, Item::Dots(_))),
            },
            subject,
            scale,
            content,
        };
        self.animation
            .lay(&scene.content, news, now, self.look.reduced_motion);
        let same_text = before
            .and_then(|scene| scene.content.passage())
            .zip(scene.content.passage())
            .is_some_and(|(before, passage)| Arc::ptr_eq(&before.block, &passage.block));
        if !same_text {
            let line = first_line(&scene).unwrap_or_default();
            self.animation.scroll_to(line, now, true);
        }
        self.stale = true;
        scene
    }

    /// Draws the scene and puts it on the screen, unless it is what is there.
    fn put_up(&mut self, now: Instant) {
        let Some(scene) = &self.scene else { return };
        let mut frame = self
            .animation
            .frame(scene.moving, now, self.look.reduced_motion);
        frame.word = scene.subject.word().cloned();
        frame.hover = self.hit();
        frame.pressed = self.pressed;
        if !self.stale && self.up.as_ref().is_some_and(|up| up.frame == frame) {
            return;
        }
        let drawn = draw(
            &scene.content,
            &frame,
            &self.look,
            scene.scale,
            &mut self.fonts,
        );
        let Some(Drawn { picture, origin }) = drawn else {
            tracing::error!("a bar of a size that cannot be drawn");
            return;
        };
        let size = (picture.width, picture.height);
        // A bar on its way out has nothing to press.
        let controls = if self.animation.vanishing() {
            Vec::new()
        } else {
            let (content, subject) = (&scene.content, &scene.subject);
            content.controls(subject, &self.names, origin, scene.scale)
        };
        self.move_pointer(size);
        self.window.show(picture, controls, self.look.spot);
        self.up = Some(Up {
            frame,
            size,
            origin,
        });
        self.stale = false;
        self.last = Some(now);
    }

    pub(crate) fn close(&mut self) {
        self.window.hide();
    }

    fn take_down(&mut self) {
        if self.up.take().is_none() {
            return;
        }
        self.window.hide();
        self.last = None;
        self.scene = None;
        self.pointer = None;
        self.pressed = None;
        self.fonts.forget_glyphs();
    }

    fn point(&mut self, event: PointerEvent) {
        match event {
            PointerEvent::Moved { x, y } => self.pointer = Some((x, y)),
            PointerEvent::Left => self.pointer = None,
            PointerEvent::Pressed { x, y } => {
                self.pointer = Some((x, y));
                self.pressed = self.hit();
            }
            PointerEvent::Released { x, y } => {
                self.pointer = Some((x, y));
                // Let go somewhere else is a change of mind.
                let pressed = self.pressed.take();
                if let Some(action) = pressed.filter(|pressed| self.hit() == Some(*pressed)) {
                    (self.actions)(action);
                }
            }
            PointerEvent::Chosen(action) => {
                if self.offers(action) {
                    (self.actions)(action);
                }
            }
        }
    }

    /// Whether the button is still up. It may have changed since a screen reader found it.
    fn offers(&self, action: Action) -> bool {
        let up = self.up.is_some() && !self.animation.vanishing();
        up && self.scene.as_ref().is_some_and(|scene| {
            let mut items = scene.content.items.iter();
            items.any(|item| matches!(item, Item::Button(button) if button.action == action))
        })
    }

    /// The button under the pointer. A bar on its way out has none.
    fn hit(&self) -> Option<Action> {
        let ((x, y), up, scene) = (self.pointer?, self.up.as_ref()?, self.scene.as_ref()?);
        if self.animation.vanishing() {
            return None;
        }
        let point = |at: f64, origin: f32| (at as f32 - origin) / scene.scale;
        scene
            .content
            .button_at(point(x, up.origin.0), point(y, up.origin.1))
    }

    /// A picture of another size grows away from the edges it is against, so a pointer that
    /// stays where it is on the screen is somewhere else in it.
    fn move_pointer(&mut self, size: (u32, u32)) {
        let (Some((x, y)), Some(up)) = (&mut self.pointer, &self.up) else {
            return;
        };
        let spot = self.look.spot;
        *x += (f64::from(size.0) - f64::from(up.size.0)) * f64::from(spot.across.share());
        *y += (f64::from(size.1) - f64::from(up.size.1)) * f64::from(spot.down.share());
    }
}

/// Where the text has to be for the word to be seen. Between two words it stays.
fn first_line(scene: &Scene) -> Option<usize> {
    scene
        .content
        .passage()
        .zip(scene.subject.word())
        .and_then(|(passage, word)| passage.first_line(word))
}

#[cfg(test)]
mod tests;
