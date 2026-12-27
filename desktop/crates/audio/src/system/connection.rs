//! How a device is connected, which each system says in its own way.

use crate::Connection;

/// The connection of the device cpal calls `id`.
#[cfg(target_os = "macos")]
pub(super) fn of(id: &cpal::DeviceId) -> Connection {
    super::coreaudio::connection(id.id())
}

/// The connection of the device cpal calls `id`.
#[cfg(target_os = "windows")]
pub(super) fn of(id: &cpal::DeviceId) -> Connection {
    use cpal::traits::{DeviceTrait, HostTrait};

    let interface = cpal::default_host()
        .device_by_id(id)
        .and_then(|device| device.description().ok())
        .map(|description| description.interface_type());
    match interface {
        Some(cpal::InterfaceType::BuiltIn) => Connection::BuiltIn,
        Some(cpal::InterfaceType::Bluetooth) => Connection::Bluetooth,
        _ => Connection::Other,
    }
}

/// The connection of the device cpal calls `id`.
#[cfg(target_os = "linux")]
pub(super) fn of(id: &cpal::DeviceId) -> Connection {
    from_pulse_name(id.id())
}

/// PulseAudio, and PipeWire in its place, name a device after how they reached it. A name from
/// plain ALSA says nothing.
#[cfg(any(target_os = "linux", test))]
fn from_pulse_name(name: &str) -> Connection {
    let (_, path) = name.split_once('.').unwrap_or_default();
    if name.starts_with("bluez_") {
        Connection::Bluetooth
    } else if name.starts_with("alsa_")
        && (path.starts_with("pci-") || path.starts_with("platform-"))
    {
        Connection::BuiltIn
    } else {
        Connection::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pulse_name_says_the_connection() {
        for (name, expected) in [
            ("bluez_input.00_11_22_33_44_55.0", Connection::Bluetooth),
            (
                "bluez_source.00_11_22_33_44_55.handsfree_head_unit",
                Connection::Bluetooth,
            ),
            (
                "alsa_input.pci-0000_00_1f.3.analog-stereo",
                Connection::BuiltIn,
            ),
            (
                "alsa_input.platform-sound.stereo-fallback",
                Connection::BuiltIn,
            ),
            (
                "alsa_input.usb-Some_Webcam-02.mono-fallback",
                Connection::Other,
            ),
            ("default", Connection::Other),
        ] {
            assert_eq!(from_pulse_name(name), expected, "{name}");
        }
    }
}
