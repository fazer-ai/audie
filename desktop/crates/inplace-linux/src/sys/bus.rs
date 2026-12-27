//! The two buses: the session's, and the one apps describe themselves on.

use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use zbus::blocking::{Connection, connection};
use zbus::zvariant::{OwnedValue, Type};

/// The longest a call waits. GTK 4.14 has calls it never answers.
const CALL_LIMIT: Duration = Duration::from_millis(200);

pub(super) const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

const A11Y: Address<'static> = Address {
    name: "org.a11y.Bus",
    path: "/org/a11y/bus",
};

/// Who is called: a connection of the bus and an object of it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Address<'a> {
    pub(super) name: &'a str,
    pub(super) path: &'a str,
}

pub(super) fn session() -> zbus::Result<Connection> {
    connection::Builder::session()?
        .method_timeout(CALL_LIMIT)
        .build()
}

pub(super) fn accessibility(session: &Connection) -> zbus::Result<Connection> {
    let address: String = call(session, A11Y, "org.a11y.Bus", "GetAddress", &())?;
    connection::Builder::address(address.as_str())?
        .method_timeout(CALL_LIMIT)
        .build()
}

/// The switch that makes browsers describe themselves.
pub(super) fn support_on(session: &Connection) -> bool {
    property(session, A11Y, "org.a11y.Status", "IsEnabled").unwrap_or(false)
}

pub(super) fn call<B, R>(
    bus: &Connection,
    to: Address<'_>,
    interface: &str,
    method: &str,
    body: &B,
) -> zbus::Result<R>
where
    B: Serialize + Type,
    R: DeserializeOwned + Type,
{
    let reply = bus.call_method(Some(to.name), to.path, Some(interface), method, body)?;
    reply.body().deserialize()
}

pub(super) fn property<T>(
    bus: &Connection,
    of: Address<'_>,
    interface: &str,
    name: &str,
) -> zbus::Result<T>
where
    T: TryFrom<OwnedValue>,
    zbus::Error: From<T::Error>,
{
    let value: OwnedValue = call(bus, of, PROPERTIES, "Get", &(interface, name))?;
    Ok(T::try_from(value)?)
}
