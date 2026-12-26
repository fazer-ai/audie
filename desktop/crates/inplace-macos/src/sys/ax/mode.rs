//! The accessibility mode of a Chromium app.

use audie_inplace::chromium::{Family, ModeSwitch};
use objc2_application_services::AXError;
use objc2_core_foundation::{CFBoolean, CFNumber, CFRetained, CFString, CFType};

use super::application;
use super::ask::raw_attribute;
use crate::sys::Mac;

impl ModeSwitch for Mac {
    fn is_on(&self, process: i32, family: Family) -> Option<bool> {
        reading(raw_attribute(&application(process), family.attribute()))
    }

    fn turn_on(&self, process: i32, family: Family) -> bool {
        took(set(process, family, true))
    }
}

/// Whether there is nothing left to turn off.
pub(crate) fn turn_off(process: i32, family: Family) -> bool {
    let error = set(process, family, false);
    took(error) || error == AXError::InvalidUIElement
}

fn set(process: i32, family: Family, on: bool) -> AXError {
    let name = CFString::from_static_str(family.attribute());
    // SAFETY: the attribute takes a boolean.
    let error = unsafe { application(process).set_attribute_value(&name, CFBoolean::new(on)) };
    tracing::debug!(
        process,
        ?family,
        on,
        code = error.0,
        "in-place highlight: the mode is set"
    );
    error
}

/// Chromium answers "not implemented" to the attribute, and applies it.
fn took(error: AXError) -> bool {
    matches!(error, AXError::Success | AXError::NotImplemented)
}

/// An attribute with no value, or one the app does not know, is off: Electron answers so before it
/// is ever set. No answer, or one that is not a flag, is `None` and never off: a mode that another
/// app turned on would be taken for ours and turned off later.
fn reading(answer: Result<Option<CFRetained<CFType>>, AXError>) -> Option<bool> {
    match answer {
        Ok(None) | Err(AXError::NoValue | AXError::AttributeUnsupported) => Some(false),
        Ok(Some(value)) => match value.downcast::<CFBoolean>() {
            Ok(flag) => Some(flag.as_bool()),
            Err(value) => Some(value.downcast::<CFNumber>().ok()?.as_i64()? != 0),
        },
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_with_no_answer_is_unknown_and_never_off() {
        assert_eq!(reading(Ok(None)), Some(false));
        assert_eq!(reading(Err(AXError::NoValue)), Some(false));
        assert_eq!(reading(Err(AXError::AttributeUnsupported)), Some(false));
        assert_eq!(reading(Err(AXError::CannotComplete)), None);
        assert_eq!(reading(Err(AXError::APIDisabled)), None);
    }

    #[test]
    fn a_mode_is_a_flag_or_a_number() {
        let value = |value: &CFType| CFRetained::<CFType>::from(value);
        assert_eq!(reading(Ok(Some(value(CFBoolean::new(true))))), Some(true));
        assert_eq!(reading(Ok(Some(value(CFBoolean::new(false))))), Some(false));
        assert_eq!(reading(Ok(Some(value(&CFNumber::new_i32(1))))), Some(true));
        assert_eq!(reading(Ok(Some(value(&CFNumber::new_i32(0))))), Some(false));
        let text = CFString::from_static_str("1");
        assert_eq!(reading(Ok(Some(value(&text)))), None);
    }

    #[test]
    fn chromium_says_not_implemented_and_applies_it() {
        assert!(took(AXError::Success));
        assert!(took(AXError::NotImplemented));
        assert!(!took(AXError::CannotComplete));
    }
}
