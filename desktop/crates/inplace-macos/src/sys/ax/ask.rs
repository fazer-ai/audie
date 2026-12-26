//! One question to an app, with a typed answer.

use std::ptr::{self, NonNull};

use audie_inplace::SurfaceError;
use objc2_application_services::{AXError, AXUIElement};
use objc2_core_foundation::{CFRetained, CFString, CFType, ConcreteType};

pub(super) fn attribute<T: ConcreteType>(
    element: &AXUIElement,
    name: &'static str,
) -> Result<CFRetained<T>, SurfaceError> {
    raw_attribute(element, name)
        .map_err(failure)?
        .and_then(|value| value.downcast().ok())
        .ok_or(SurfaceError::Failed)
}

/// An attribute with whatever the app has for it, and its own error.
pub(super) fn raw_attribute(
    element: &AXUIElement,
    name: &'static str,
) -> Result<Option<CFRetained<CFType>>, AXError> {
    let mut value = ptr::null();
    // SAFETY: the pointer is to a live local of the right type.
    let error = unsafe {
        element.copy_attribute_value(&CFString::from_static_str(name), NonNull::from(&mut value))
    };
    copied(error, value)
}

pub(super) fn answer<T: ConcreteType>(
    element: &AXUIElement,
    name: &'static str,
    question: &CFType,
) -> Result<CFRetained<T>, SurfaceError> {
    answer_or_none(element, name, question)?.ok_or(SurfaceError::Failed)
}

/// `None` when the app answers that there is no such thing, or with something else.
pub(super) fn answer_or_none<T: ConcreteType>(
    element: &AXUIElement,
    name: &'static str,
    question: &CFType,
) -> Result<Option<CFRetained<T>>, SurfaceError> {
    let mut value = ptr::null();
    // SAFETY: the pointer is to a live local of the right type, and the question is of the type the
    // attribute takes. An app that gets another one answers with an error.
    let error = unsafe {
        element.copy_parameterized_attribute_value(
            &CFString::from_static_str(name),
            question,
            NonNull::from(&mut value),
        )
    };
    match copied(error, value) {
        Ok(value) => Ok(value.and_then(|value| value.downcast().ok())),
        Err(AXError::NoValue) => Ok(None),
        Err(error) => Err(failure(error)),
    }
}

fn copied(error: AXError, value: *const CFType) -> Result<Option<CFRetained<CFType>>, AXError> {
    if error != AXError::Success {
        return Err(error);
    }
    // SAFETY: a call named Copy that succeeded hands over a reference, taken here once.
    Ok(NonNull::new(value.cast_mut()).map(|value| unsafe { CFRetained::from_raw(value) }))
}

fn failure(error: AXError) -> SurfaceError {
    if error == AXError::InvalidUIElement {
        SurfaceError::Gone
    } else {
        SurfaceError::Failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_element_that_is_gone_is_given_up_on() {
        assert_eq!(failure(AXError::InvalidUIElement), SurfaceError::Gone);
        for error in [
            AXError::CannotComplete,
            AXError::APIDisabled,
            AXError::NoValue,
            AXError::AttributeUnsupported,
        ] {
            assert_eq!(failure(error), SurfaceError::Failed);
        }
    }

    #[test]
    fn half_an_emoji_reads_as_a_replacement_character() {
        let units = [0x61, 0xD83D, 0x62];
        // SAFETY: the pointer is to a live array with as many units as are named.
        let half = unsafe { CFString::with_characters(None, units.as_ptr(), 3) }.unwrap();
        assert_eq!(half.to_string(), "a\u{FFFD}b");
        assert_eq!(
            CFString::from_str("além \u{1F642}").to_string(),
            "além \u{1F642}"
        );
    }
}
