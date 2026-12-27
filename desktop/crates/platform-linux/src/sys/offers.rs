//! What this app has on the selections, given to whoever asks for as long as nobody else writes.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use x11rb::connection::{Connection as _, RequestConnection as _};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, EventMask, PropMode, Property,
    PropertyNotifyEvent, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, SelectionRequestEvent,
};
use x11rb::wrapper::ConnectionExt as _;

use super::xserver::{Failure, Server};
use crate::host::Item;

/// The other limit is the server's, for one request.
const LARGEST_PART: usize = 256 * 1024;

pub(super) struct Offers {
    shared: Arc<Shared>,
}

struct Shared {
    server: Server,
    window: u32,
    targets: u32,
    incremental: u32,
    /// By selection.
    offered: Mutex<HashMap<u32, Offer>>,
    asked: Condvar,
}

struct Offer {
    items: Arc<Vec<Item>>,
    /// Whether anybody asked which formats there are.
    is_known: bool,
}

/// An answer too long for one property, given a part at a time.
struct Sending {
    window: u32,
    property: u32,
    offer: Arc<Vec<Item>>,
    item: usize,
    sent: usize,
}

impl Offers {
    pub(super) fn open() -> Result<Self, Failure> {
        let server = Server::connect()?;
        let shared = Arc::new(Shared {
            window: server.hidden_window()?,
            targets: server.atom("TARGETS")?,
            incremental: server.atom("INCR")?,
            offered: Mutex::default(),
            asked: Condvar::new(),
            server,
        });
        let served = Arc::clone(&shared);
        thread::Builder::new()
            .name("audie-clipboard-x11".to_owned())
            .spawn(move || {
                if let Err(error) = served.serve() {
                    tracing::warn!(%error, "the clipboard is no longer served");
                }
            })?;
        Ok(Self { shared })
    }

    /// With nothing to offer the selection is left with no owner.
    pub(super) fn offer(&self, selection: u32, items: Vec<Item>) -> Result<(), Failure> {
        let connection = &self.shared.server.connection;
        let owner = if items.is_empty() {
            self.shared.offered().remove(&selection);
            x11rb::NONE
        } else {
            let offer = Offer {
                items: Arc::new(items),
                is_known: false,
            };
            self.shared.offered().insert(selection, offer);
            self.shared.window
        };
        connection
            .set_selection_owner(owner, selection, x11rb::CURRENT_TIME)?
            .check()?;
        Ok(())
    }

    /// Waits, up to `limit`, for GNOME to ask which formats there are, which is when Wayland apps
    /// start to see the offer.
    pub(super) fn wait_until_known(&self, selection: u32, limit: Duration) {
        let unknown = |offered: &mut HashMap<u32, Offer>| {
            offered.get(&selection).is_some_and(|offer| !offer.is_known)
        };
        let waited = self
            .shared
            .asked
            .wait_timeout_while(self.shared.offered(), limit, unknown)
            .unwrap_or_else(PoisonError::into_inner);
        if waited.1.timed_out() {
            tracing::debug!("nobody asked for the formats");
        }
    }

    pub(super) fn is_ours(&self, selection: u32) -> Result<bool, Failure> {
        let connection = &self.shared.server.connection;
        let owner = connection.get_selection_owner(selection)?.reply()?.owner;
        Ok(owner == self.shared.window)
    }
}

/// The server closes the window, and with it the loop that serves.
impl Drop for Offers {
    fn drop(&mut self) {
        let connection = &self.shared.server.connection;
        let gone = connection
            .destroy_window(self.shared.window)
            .map(drop)
            .and_then(|()| connection.flush());
        if let Err(error) = gone {
            tracing::debug!(%error, "the X server is already gone");
        }
    }
}

impl Shared {
    fn offered(&self) -> MutexGuard<'_, HashMap<u32, Offer>> {
        self.offered.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn serve(&self) -> Result<(), Failure> {
        let connection = &self.server.connection;
        connection.change_window_attributes(
            self.window,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
        )?;
        connection.flush()?;
        let mut sending: Vec<Sending> = Vec::new();
        loop {
            match connection.wait_for_event()? {
                Event::SelectionRequest(request) => sending.extend(self.answer(request)?),
                Event::SelectionClear(event) if event.owner == self.window => {
                    self.lose(event.selection)?;
                }
                Event::PropertyNotify(event) if event.state == Property::DELETE => {
                    self.send_next(&mut sending, event)?;
                }
                Event::DestroyNotify(event) if event.window == self.window => return Ok(()),
                Event::DestroyNotify(event) => sending.retain(|to| to.window != event.window),
                // The other app closed in the middle of an answer.
                Event::Error(error) => tracing::debug!(?error, "an answer found nobody"),
                _ => {}
            }
            connection.flush()?;
        }
    }

    /// The message can be older than the last offer, which is then still the one that counts.
    fn lose(&self, selection: u32) -> Result<(), Failure> {
        let mut offered = self.offered();
        let owner = self.server.connection.get_selection_owner(selection)?;
        if owner.reply()?.owner != self.window {
            offered.remove(&selection);
        }
        Ok(())
    }

    fn answer(&self, request: SelectionRequestEvent) -> Result<Option<Sending>, Failure> {
        // Very old apps leave the property out and expect the name of the target.
        let property = match request.property {
            x11rb::NONE => request.target,
            property => property,
        };
        let offer = self
            .offered()
            .get(&request.selection)
            .map(|offer| Arc::clone(&offer.items));
        let mut long = None;
        let answered = match offer {
            None => false,
            Some(offer) if request.target == self.targets => {
                let mut targets: Vec<u32> = offer.iter().map(|item| item.target).collect();
                targets.push(self.targets);
                self.server.connection.change_property32(
                    PropMode::REPLACE,
                    request.requestor,
                    property,
                    AtomEnum::ATOM,
                    &targets,
                )?;
                true
            }
            Some(offer) => match offer.iter().position(|item| item.target == request.target) {
                None => false,
                Some(item) => {
                    let sending = Sending {
                        window: request.requestor,
                        property,
                        offer,
                        item,
                        sent: 0,
                    };
                    long = self.start(sending)?;
                    true
                }
            },
        };
        let event = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: request.requestor,
            selection: request.selection,
            target: request.target,
            property: if answered { property } else { x11rb::NONE },
        };
        self.server
            .connection
            .send_event(false, request.requestor, EventMask::NO_EVENT, event)?;
        if answered && request.target == self.targets {
            self.server.connection.flush()?;
            if let Some(offer) = self.offered().get_mut(&request.selection) {
                offer.is_known = true;
            }
            self.asked.notify_all();
        }
        Ok(long)
    }

    /// Sends it whole, or says that it goes in parts.
    fn start(&self, mut sending: Sending) -> Result<Option<Sending>, Failure> {
        let Some(item) = sending.offer.get(sending.item) else {
            return Ok(None);
        };
        if item.data.len() <= self.part() {
            self.send_part(&mut sending)?;
            return Ok(None);
        }
        let connection = &self.server.connection;
        // Told when each part is read, and when the window is gone.
        connection.change_window_attributes(
            sending.window,
            &ChangeWindowAttributesAux::new()
                .event_mask(EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY),
        )?;
        let size = u32::try_from(item.data.len()).unwrap_or(u32::MAX);
        connection.change_property32(
            PropMode::REPLACE,
            sending.window,
            sending.property,
            self.incremental,
            &[size],
        )?;
        Ok(Some(sending))
    }

    /// A part with nothing in it says the answer is over.
    fn send_next(
        &self,
        sending: &mut Vec<Sending>,
        read: PropertyNotifyEvent,
    ) -> Result<(), Failure> {
        let Some(at) = sending
            .iter()
            .position(|to| to.window == read.window && to.property == read.atom)
        else {
            return Ok(());
        };
        if self.send_part(&mut sending[at])? == 0 {
            sending.swap_remove(at);
        }
        Ok(())
    }

    fn send_part(&self, to: &mut Sending) -> Result<usize, Failure> {
        let Some(item) = to.offer.get(to.item) else {
            return Ok(0);
        };
        let rest = item.data.get(to.sent..).unwrap_or_default();
        let part = &rest[..rest.len().min(self.part())];
        let unit = usize::from(item.format / 8).max(1);
        self.server.connection.change_property(
            PropMode::REPLACE,
            to.window,
            to.property,
            item.kind,
            item.format,
            u32::try_from(part.len() / unit)?,
            part,
        )?;
        to.sent += part.len();
        Ok(part.len())
    }

    /// A multiple of four, so no unit is cut.
    fn part(&self) -> usize {
        let largest = self.server.connection.maximum_request_bytes() / 2;
        LARGEST_PART.min(largest) & !3
    }
}
