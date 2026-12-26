//! The transport of a CoreAudio device, which cpal does not tell. Reading it opens nothing and asks
//! for no permission.
#![allow(unsafe_code, reason = "CoreAudio is a C interface")]

use std::ffi::c_void;
use std::ptr::NonNull;

use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectID, AudioObjectPropertyAddress,
    AudioObjectPropertySelector, kAudioDevicePropertyTransportType,
    kAudioDeviceTransportTypeBluetooth, kAudioDeviceTransportTypeBluetoothLE,
    kAudioDeviceTransportTypeBuiltIn, kAudioHardwarePropertyTranslateUIDToDevice,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject,
    kAudioObjectUnknown,
};
use objc2_core_foundation::{CFRetained, CFString};

use crate::Connection;

/// The connection of the device with this UID.
pub(super) fn connection(uid: &str) -> Connection {
    let uid = CFString::from_str(uid);
    #[allow(non_upper_case_globals, reason = "the names are Apple's")]
    match device(&uid).and_then(transport) {
        Some(kAudioDeviceTransportTypeBuiltIn) => Connection::BuiltIn,
        Some(kAudioDeviceTransportTypeBluetooth | kAudioDeviceTransportTypeBluetoothLE) => {
            Connection::Bluetooth
        }
        _ => Connection::Other,
    }
}

fn device(uid: &CFRetained<CFString>) -> Option<AudioObjectID> {
    // The qualifier is a `CFStringRef`, so what is passed is a pointer to the pointer.
    let reference: *const CFString = CFRetained::as_ptr(uid).as_ptr();
    read(
        kAudioObjectSystemObject as AudioObjectID,
        kAudioHardwarePropertyTranslateUIDToDevice,
        Some(&reference),
    )
    .filter(|device| *device != kAudioObjectUnknown)
}

fn transport(device: AudioObjectID) -> Option<u32> {
    read(device, kAudioDevicePropertyTransportType, None)
}

/// Reads a property that is one `u32`, asked about the string in `qualifier`.
fn read(
    object: AudioObjectID,
    selector: AudioObjectPropertySelector,
    qualifier: Option<&*const CFString>,
) -> Option<u32> {
    const SIZE: u32 = size_of::<u32>() as u32;
    let address = AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let (qualifier_size, qualifier): (u32, *const c_void) = match qualifier {
        Some(string) => (
            size_of::<*const CFString>() as u32,
            std::ptr::from_ref(string).cast(),
        ),
        None => (0, std::ptr::null()),
    };
    let mut value = 0_u32;
    let mut size = SIZE;
    // SAFETY: every pointer is to a value that lives until the call returns. `qualifier` holds
    // `qualifier_size` bytes, and `value` has room for the `size` bytes CoreAudio may write.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&address),
            qualifier_size,
            qualifier,
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    (status == 0 && size == SIZE).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_that_is_not_there_has_no_known_connection() {
        assert_eq!(connection("no such device"), Connection::Other);
    }
}
