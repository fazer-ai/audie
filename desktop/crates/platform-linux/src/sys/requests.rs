//! Asking the app that has a selection for what is on it, which goes through a property of a window
//! of ours.

use std::thread;
use std::time::{Duration, Instant};

use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Property};

use super::xserver::{Failure, Server, refused};
use crate::host::{Answer, Item, Silence};

/// For an app to start answering, and again for each part of a long answer.
pub(super) const PATIENCE: Duration = Duration::from_secs(1);
const POLL: Duration = Duration::from_millis(1);

pub(super) struct Requester {
    server: Server,
    property: u32,
    incremental: u32,
}

impl Requester {
    pub(super) fn connect() -> Result<Self, Failure> {
        let server = Server::connect()?;
        Ok(Self {
            property: server.atom("AUDIE_SELECTION")?,
            incremental: server.atom("INCR")?,
            server,
        })
    }

    pub(super) fn server(&self) -> &Server {
        &self.server
    }

    /// What is on `selection` as `target`. `None` when it does not come in that format.
    pub(super) fn ask(
        &self,
        selection: u32,
        target: u32,
        patience: Duration,
    ) -> Answer<Option<Item>> {
        // A window for each question: an answer that comes too late finds nobody.
        let window = self.server.hidden_window().map_err(refused)?;
        let answer = self.ask_from(window, selection, target, patience);
        self.server
            .connection
            .destroy_window(window)
            .map_err(refused)?;
        answer
    }

    fn ask_from(
        &self,
        window: u32,
        selection: u32,
        target: u32,
        patience: Duration,
    ) -> Answer<Option<Item>> {
        let connection = &self.server.connection;
        connection
            .convert_selection(
                window,
                selection,
                target,
                self.property,
                x11rb::CURRENT_TIME,
            )
            .map_err(refused)?;
        let property = self.wait(patience, |event| match event {
            Event::SelectionNotify(event) if event.requestor == window => Some(event.property),
            _ => None,
        })?;
        if property == x11rb::NONE {
            return Ok(None);
        }
        let (kind, format, mut data) = self.take_property(window)?;
        if kind != self.incremental {
            return Ok(Some(Item {
                target,
                kind,
                format,
                data,
            }));
        }
        data.clear();
        loop {
            self.wait(patience, |event| match event {
                Event::PropertyNotify(event)
                    if event.window == window && event.state == Property::NEW_VALUE =>
                {
                    Some(())
                }
                _ => None,
            })?;
            let (kind, format, part) = self.take_property(window)?;
            if part.is_empty() {
                return Ok(Some(Item {
                    target,
                    kind,
                    format,
                    data,
                }));
            }
            data.extend(part);
        }
    }

    /// Reading it away tells the other app to send the next part.
    fn take_property(&self, window: u32) -> Answer<(u32, u8, Vec<u8>)> {
        let connection = &self.server.connection;
        let reply = connection
            .get_property(true, window, self.property, AtomEnum::ANY, 0, u32::MAX / 4)
            .map_err(refused)?
            .reply()
            .map_err(refused)?;
        Ok((reply.type_, reply.format, reply.value))
    }

    fn wait<T>(&self, patience: Duration, mut is_it: impl FnMut(Event) -> Option<T>) -> Answer<T> {
        let connection = &self.server.connection;
        connection.flush().map_err(refused)?;
        let deadline = Instant::now() + patience;
        loop {
            while let Some(event) = connection.poll_for_event().map_err(refused)? {
                if let Some(found) = is_it(event) {
                    return Ok(found);
                }
            }
            if Instant::now() >= deadline {
                return Err(Silence::TimedOut);
            }
            thread::sleep(POLL);
        }
    }
}
