//! AT-SPI, over the D-Bus connection that apps describe themselves on.

use std::ops::Range;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use audie_user_text::UserText;
use serde::Serialize;
use serde::de::DeserializeOwned;
use zbus::Connection;
use zbus::wire::{DynamicType, OwnedObjectPath, OwnedVariant, Type};

use crate::host::{Answer, Role, Silence, States};

/// For each call. GTK 4.14 has questions it never answers.
const CALL_TIME: Duration = Duration::from_millis(250);

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const TEXT: &str = "org.a11y.atspi.Text";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const ROOT: &str = "/org/a11y/atspi/accessible/root";

/// Numbers of `AtspiRole` and `AtspiStateType`.
const ROLE_PASSWORD: u32 = 40;
const ROLE_TERMINAL: u32 = 60;
const STATE_ACTIVE: u32 = 1;
const STATE_FOCUSED: u32 = 12;
const STATE_SHOWING: u32 = 25;

/// `ATSPI_Collection_MATCH_ALL`, and the order of the tree.
const MATCH_ALL: i32 = 1;
const ORDER_CANONICAL: u32 = 1;

/// An object: the connection of its app and a path in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Node {
    bus: String,
    path: String,
}

type Reference = (String, OwnedObjectPath);

fn node((bus, path): Reference) -> Node {
    Node {
        bus,
        path: path.to_string(),
    }
}

/// The connection, made on the first question and again after it breaks.
#[derive(Default)]
pub(super) struct Bus(Mutex<Option<Connection>>);

impl Bus {
    pub(super) fn apps(&self) -> Answer<Vec<Node>> {
        self.children(&Node {
            bus: "org.a11y.atspi.Registry".to_owned(),
            path: ROOT.to_owned(),
        })
    }

    pub(super) fn children(&self, of: &Node) -> Answer<Vec<Node>> {
        let children: Vec<Reference> = self.ask(of, ACCESSIBLE, "GetChildren", &())?;
        Ok(children.into_iter().map(node).collect())
    }

    pub(super) fn states(&self, of: &Node) -> Answer<States> {
        let words: Vec<u32> = self.ask(of, ACCESSIBLE, "GetState", &())?;
        let has = |state: u32| {
            let at = usize::try_from(state / 32).unwrap_or(usize::MAX);
            words
                .get(at)
                .is_some_and(|word| word & (1 << (state % 32)) != 0)
        };
        Ok(States {
            active: has(STATE_ACTIVE),
            focused: has(STATE_FOCUSED),
            showing: has(STATE_SHOWING),
        })
    }

    pub(super) fn role(&self, of: &Node) -> Answer<Role> {
        Ok(match self.ask::<u32>(of, ACCESSIBLE, "GetRole", &())? {
            ROLE_PASSWORD => Role::Password,
            ROLE_TERMINAL => Role::Terminal,
            _ => Role::Other,
        })
    }

    pub(super) fn toolkit(&self, of: &Node) -> Answer<String> {
        let app = Node {
            bus: of.bus.clone(),
            path: ROOT.to_owned(),
        };
        self.property(&app, "org.a11y.atspi.Application", "ToolkitName")
    }

    pub(super) fn process(&self, of: &Node) -> Answer<u32> {
        let bus = Node {
            bus: "org.freedesktop.DBus".to_owned(),
            path: "/org/freedesktop/DBus".to_owned(),
        };
        self.ask(
            &bus,
            "org.freedesktop.DBus",
            "GetConnectionUnixProcessID",
            &of.bus,
        )
    }

    /// The deepest one: a page and the field in it can both say they are in focus.
    pub(super) fn find_focused(&self, window: &Node) -> Answer<Option<Node>> {
        let states = [1_i32 << STATE_FOCUSED, 0];
        let nothing: [i32; 0] = [];
        let no_attributes = std::collections::HashMap::<&str, &str>::new();
        let no_interfaces: [&str; 0] = [];
        let rule = (
            states.as_slice(),
            MATCH_ALL,
            no_attributes,
            MATCH_ALL,
            nothing.as_slice(),
            MATCH_ALL,
            no_interfaces.as_slice(),
            MATCH_ALL,
            false,
        );
        let found: Vec<Reference> = self.ask(
            window,
            "org.a11y.atspi.Collection",
            "GetMatches",
            &(rule, ORDER_CANONICAL, 0_i32, true),
        )?;
        Ok(found.into_iter().next_back().map(node))
    }

    /// An empty selection is just the cursor.
    pub(super) fn selected(&self, of: &Node) -> Answer<Option<Range<i32>>> {
        if self.ask::<i32>(of, TEXT, "GetNSelections", &())? < 1 {
            return Ok(None);
        }
        let (start, end): (i32, i32) = self.ask(of, TEXT, "GetSelection", &0_i32)?;
        Ok((start != end).then(|| start.min(end)..start.max(end)))
    }

    pub(super) fn text(&self, of: &Node, range: Range<i32>) -> Answer<UserText> {
        self.ask::<String>(of, TEXT, "GetText", &(range.start, range.end))
            .map(UserText::new)
    }

    pub(super) fn text_property(&self, of: &Node, name: &str) -> Answer<i32> {
        self.property(of, TEXT, name)
    }

    fn property<T>(&self, of: &Node, interface: &str, name: &str) -> Answer<T>
    where
        T: TryFrom<OwnedVariant>,
    {
        self.ask::<OwnedVariant>(of, PROPERTIES, "Get", &(interface, name))?
            .try_into()
            .map_err(|_| Silence::Refused)
    }

    fn ask<T>(
        &self,
        of: &Node,
        interface: &str,
        method: &str,
        body: &(impl Serialize + DynamicType),
    ) -> Answer<T>
    where
        T: DeserializeOwned + Type,
    {
        let connection = self.connection()?;
        let answer = zbus::block_on(connection.call_method(
            Some(of.bus.as_str()),
            of.path.as_str(),
            Some(interface),
            method,
            body,
        ))
        .map_err(|error| self.silence(&error))?;
        answer.body().deserialize().map_err(|_| Silence::Refused)
    }

    fn silence(&self, error: &zbus::Error) -> Silence {
        match error {
            zbus::Error::MethodError(..) => Silence::Refused,
            zbus::Error::InputOutput(io) if io.kind() == std::io::ErrorKind::TimedOut => {
                Silence::TimedOut
            }
            _ => {
                *self.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
                Silence::Refused
            }
        }
    }

    fn connection(&self) -> Answer<Connection> {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(connection) = slot.as_ref() {
            return Ok(connection.clone());
        }
        let connection = zbus::block_on(connect()).map_err(|error| {
            tracing::warn!(%error, "apps cannot be asked about their text");
            Silence::Refused
        })?;
        Ok(slot.insert(connection).clone())
    }
}

/// The bus of accessibility is not the one of the session, which only says where it is. This does
/// not turn accessibility on.
async fn connect() -> zbus::Result<Connection> {
    let session = Connection::session().await?;
    let address: String = session
        .call_method(
            Some("org.a11y.Bus"),
            "/org/a11y/bus",
            Some("org.a11y.Bus"),
            "GetAddress",
            &(),
        )
        .await?
        .body()
        .deserialize()?;
    zbus::connection::Builder::address(address.as_str())
        .method_timeout(CALL_TIME)
        .build()
        .await
}
