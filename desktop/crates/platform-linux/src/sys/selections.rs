//! The clipboard and the primary selection, through the X server. On Wayland that is XWayland: GNOME
//! keeps its selections equal to its own, and gives them to an app that is not in focus, which it
//! does not do for a Wayland app.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use audie_user_text::UserText;
use x11rb::protocol::xproto::ConnectionExt as _;

use super::offers::Offers;
use super::requests::{PATIENCE, Requester};
use super::xserver::{Failure, refused};
use crate::formats::{is_image, worth_saving};
use crate::host::{Answer, Contents, Item, Silence, Which};

/// To save the text on the clipboard. The formats that did not come by then are lost.
const SAVE_TIME: Duration = Duration::from_secs(2);

/// An app turns a large image into a PNG only when asked, and this is how long one may take.
const IMAGE_PATIENCE: Duration = Duration::from_secs(4);

/// For GNOME to see new text and tell the app in focus. It takes a few milliseconds.
const NOTICE_TIME: Duration = Duration::from_millis(300);

/// Text, in the formats that apps ask for, the best first.
const TEXT_TARGETS: [&str; 4] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
];

/// What password managers put next to a password, so that clipboard histories skip it.
const SECRET_HINT: (&str, &[u8]) = ("x-kde-passwordManagerHint", b"secret");

/// Connected on the first use, which is also when XWayland starts, and again after it breaks.
#[derive(Default)]
pub(super) struct Selections(Mutex<Option<Board>>);

impl Selections {
    pub(super) fn with<T>(&self, use_it: impl FnOnce(&Board) -> Answer<T>) -> Answer<T> {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let board = match slot.take().filter(Board::is_alive) {
            Some(board) => board,
            None => Board::open().map_err(refused)?,
        };
        use_it(slot.insert(board))
    }
}

pub(super) struct Board {
    requester: Requester,
    offers: Offers,
    primary: u32,
    clipboard: u32,
    targets: u32,
}

impl Board {
    fn open() -> Result<Self, Failure> {
        let requester = Requester::connect()?;
        let server = requester.server();
        Ok(Self {
            primary: server.atom("PRIMARY")?,
            clipboard: server.atom("CLIPBOARD")?,
            targets: server.atom("TARGETS")?,
            offers: Offers::open()?,
            requester,
        })
    }

    fn is_alive(&self) -> bool {
        self.offers.is_ours(self.clipboard).is_ok()
            && self.requester.server().atom("TARGETS").is_ok()
    }

    pub(super) fn text(&self, which: Which) -> Answer<Option<UserText>> {
        let target = self
            .requester
            .server()
            .atom("UTF8_STRING")
            .map_err(refused)?;
        let answer = self.requester.ask(self.atom_of(which), target, PATIENCE)?;
        Ok(answer.map(|item| UserText::new(String::from_utf8_lossy(&item.data))))
    }

    pub(super) fn contents(&self, which: Which) -> Answer<Contents> {
        let selection = self.atom_of(which);
        // Refused by an empty selection.
        let Some(listed) = self.requester.ask(selection, self.targets, PATIENCE)? else {
            return Ok(Contents::default());
        };
        let (targets, _) = listed.data.as_chunks::<4>();
        let targets: Vec<u32> = targets.iter().copied().map(u32::from_ne_bytes).collect();
        let names = targets
            .iter()
            .map(|target| self.name(*target).map_err(refused))
            .collect::<Answer<Vec<String>>>()?;
        let worth = worth_saving(&names);
        let deadline = Instant::now() + SAVE_TIME;
        let mut items = Vec::with_capacity(worth.len());
        let mut has_image = false;
        let mut image_lost = None;
        for at in &worth {
            let image = is_image(&names[*at]);
            let needed = image && !has_image && image_lost.is_none();
            if Instant::now() >= deadline && !needed {
                continue;
            }
            let patience = if needed { IMAGE_PATIENCE } else { PATIENCE };
            match self.requester.ask(selection, targets[*at], patience) {
                Ok(Some(item)) => {
                    has_image |= image;
                    items.push(item);
                }
                Err(silence) if image => image_lost = Some(silence),
                Ok(None) | Err(_) => {}
            }
        }
        // Writing over an image that could not be saved would lose it for good.
        if let (false, Some(silence)) = (has_image, image_lost) {
            return Err(silence);
        }
        if items.is_empty() && !worth.is_empty() {
            return Err(Silence::TimedOut);
        }
        if items.len() < worth.len() {
            tracing::debug!(
                lost = worth.len() - items.len(),
                "formats that did not come"
            );
        }
        Ok(Contents(items))
    }

    pub(super) fn replace(&self, which: Which, contents: &Contents) -> Answer<()> {
        self.offer(which, contents.0.clone())
    }

    pub(super) fn write_passing(&self, which: Which, text: &UserText) -> Answer<()> {
        let text = text.expose().as_bytes();
        let items = TEXT_TARGETS
            .into_iter()
            .map(|target| (target, text))
            .chain([SECRET_HINT])
            .map(|(target, data)| {
                let target = self.requester.server().atom(target)?;
                Ok(Item {
                    target,
                    kind: target,
                    format: 8,
                    data: data.to_vec(),
                })
            })
            .collect::<Result<Vec<Item>, Failure>>()
            .map_err(refused)?;
        self.offer(which, items)?;
        self.offers
            .wait_until_known(self.atom_of(which), NOTICE_TIME);
        Ok(())
    }

    pub(super) fn is_ours(&self, which: Which) -> Answer<bool> {
        self.offers.is_ours(self.atom_of(which)).map_err(refused)
    }

    fn offer(&self, which: Which, items: Vec<Item>) -> Answer<()> {
        self.offers
            .offer(self.atom_of(which), items)
            .map_err(refused)
    }

    fn atom_of(&self, which: Which) -> u32 {
        match which {
            Which::Primary => self.primary,
            Which::Clipboard => self.clipboard,
        }
    }

    fn name(&self, atom: u32) -> Result<String, Failure> {
        let connection = &self.requester.server().connection;
        let name = connection.get_atom_name(atom)?.reply()?.name;
        Ok(String::from_utf8_lossy(&name).into_owned())
    }
}
