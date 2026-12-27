#![allow(unsafe_code, reason = "AVFoundation is generated without safety notes")]

use audie_platform::Access;
use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaType, AVMediaTypeAudio};

pub(crate) fn access() -> Access {
    let Some(audio) = audio() else {
        return Access::Denied;
    };
    // SAFETY: audio is one of the two media types it takes. It only reads the answer.
    let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) };
    match status {
        AVAuthorizationStatus::Authorized => Access::Full,
        AVAuthorizationStatus::NotDetermined => Access::NotAsked,
        _ => Access::Denied,
    }
}

/// Shows the question if it was never shown. The app needs `NSMicrophoneUsageDescription`, or macOS
/// ends it.
pub(crate) fn ask() {
    let Some(audio) = audio() else { return };
    let answered = RcBlock::new(|allowed: Bool| {
        tracing::debug!(allowed = allowed.as_bool(), "the microphone was asked for");
    });
    // SAFETY: audio is one of the two media types it takes, and the block can run on any thread.
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &answered) };
}

fn audio() -> Option<&'static AVMediaType> {
    // SAFETY: a constant of the framework, set before any code of ours runs.
    unsafe { AVMediaTypeAudio }
}
