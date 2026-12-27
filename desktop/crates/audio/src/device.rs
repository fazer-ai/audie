use std::fmt;

/// Names a device across restarts, for the settings. It may hold a hardware address, so it does not
/// print itself.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct DeviceId(String);

impl DeviceId {
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DeviceId(..)")
    }
}

/// A microphone or a sound output.
///
/// `Debug` leaves the name out: people name their headphones after themselves.
#[derive(Clone, PartialEq, Eq)]
pub struct Device {
    pub id: DeviceId,
    /// What the system calls it, for a list on the screen.
    pub name: String,
    pub connection: Connection,
    /// The one the system uses when no other is asked for.
    pub is_default: bool,
    /// Whether `id` still names this device after it is plugged in again. Only ALSA, on a Linux
    /// without a sound server, cannot promise it.
    pub id_is_stable: bool,
}

impl fmt::Debug for Device {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Device")
            .field("connection", &self.connection)
            .field("is_default", &self.is_default)
            .finish_non_exhaustive()
    }
}

/// How the device reaches the computer, as far as the app cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connection {
    BuiltIn,
    Bluetooth,
    /// Anything else, or the system does not say.
    Other,
}
