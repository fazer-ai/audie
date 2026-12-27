use crate::{Connection, Device, DeviceId};

/// Which microphone the person wants.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum MicrophonePreference {
    /// The default one of the system, unless it is a Bluetooth headset and the computer has its own.
    #[default]
    Automatic,
    /// The default one of the system, whatever it is.
    SystemDefault,
    /// This one, or `Automatic` while it is not there.
    Device(DeviceId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MicrophoneChoice {
    pub device: Device,
    pub reason: MicrophoneReason,
}

/// Why this microphone, for the screen to say when it is not the one the person expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MicrophoneReason {
    Preferred,
    SystemDefault,
    /// Opening the microphone of a Bluetooth headset drops its sound to the quality of a phone call
    /// and takes longer, so the one of the computer is used.
    AvoidsBluetooth,
    /// The one the person picked is not there.
    PreferredMissing,
}

/// Picks one of `devices`. None when there is none.
#[must_use]
pub fn choose_microphone(
    devices: &[Device],
    preference: &MicrophonePreference,
) -> Option<MicrophoneChoice> {
    let default = devices
        .iter()
        .find(|device| device.is_default)
        .or_else(|| devices.first())?;
    let own = devices
        .iter()
        .find(|device| device.connection == Connection::BuiltIn);
    let automatic = match own {
        Some(own) if default.connection == Connection::Bluetooth => {
            (own, MicrophoneReason::AvoidsBluetooth)
        }
        _ => (default, MicrophoneReason::SystemDefault),
    };
    let (device, reason) = match preference {
        MicrophonePreference::Automatic => automatic,
        MicrophonePreference::SystemDefault => (default, MicrophoneReason::SystemDefault),
        MicrophonePreference::Device(id) => devices.iter().find(|device| device.id == *id).map_or(
            (automatic.0, MicrophoneReason::PreferredMissing),
            |device| (device, MicrophoneReason::Preferred),
        ),
    };
    Some(MicrophoneChoice {
        device: device.clone(),
        reason,
    })
}
