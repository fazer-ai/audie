#![allow(
    unsafe_code,
    reason = "the options are untyped, and those of macOS 27.3 are looked up by name"
)]

use std::ffi::CStr;
use std::process::Command;

use objc2_application_services::{
    AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFString, CFType};
use objc2_core_graphics::CGRequestPostEventAccess;
use objc2_foundation::NSBundle;

use crate::host::Trust;

use super::Mac;

const TARGET: &CStr = c"kAXTrustedCheckOptionTargetBundleIdentifier";
const ALL_APPS: &CStr = c"kAXTrustedCheckTargetAllApplications";

impl Trust for Mac {
    fn trusted(&self) -> bool {
        // SAFETY: it takes nothing and reads the state of this process.
        unsafe { AXIsProcessTrusted() }
    }

    fn trusted_for_all(&self) -> Option<bool> {
        Some(check(option(TARGET)?, option(ALL_APPS)?))
    }

    fn trusted_for(&self, bundle: &str) -> bool {
        option(TARGET).is_some_and(|target| check(target, &CFString::from_str(bundle)))
    }
}

/// Shows the question. From macOS 27.3 on it shows nothing, and puts the app among those offered in
/// the settings.
pub(crate) fn ask() {
    // SAFETY: a constant of the framework, set before any code of ours runs.
    let prompt = unsafe { kAXTrustedCheckOptionPrompt };
    check(prompt, CFBoolean::new(true));
    CGRequestPostEventAccess();
}

/// Only an app has an identifier to forget: a bare binary would clear nothing.
pub(crate) fn forget_answer() {
    let Some(bundle) = NSBundle::mainBundle().bundleIdentifier() else {
        return;
    };
    let reset = Command::new("/usr/bin/tccutil")
        .args(["reset", "Accessibility", &bundle.to_string()])
        .output();
    match reset {
        Ok(output) if output.status.success() => {}
        Ok(output) => tracing::warn!(status = %output.status, "the old answer was not cleared"),
        Err(error) => tracing::warn!(%error, "tccutil did not run"),
    }
}

fn check(option: &CFString, value: &CFType) -> bool {
    let options = CFDictionary::<CFString, CFType>::from_slices(&[option], &[value]);
    // SAFETY: the option is one that macOS defines, with a value of the type it takes.
    unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) }
}

/// The options that came with macOS 27.3. Linked by name, the app would not start on older ones.
fn option(name: &CStr) -> Option<&'static CFString> {
    // SAFETY: the name ends in a zero, and the default handle is always valid.
    let symbol = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
    let symbol = symbol.cast::<Option<&'static CFString>>();
    // SAFETY: a symbol with this name is a constant that holds a CFString, or nothing.
    unsafe { symbol.as_ref() }.copied().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_option_is_none() {
        assert!(option(c"kAXTrustedCheckOptionThatNeverWas").is_none());
    }
}
