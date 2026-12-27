#![allow(
    unsafe_code,
    reason = "the accessibility API takes untyped attributes and out pointers"
)]

use std::ops::Range;
use std::ptr::{self, NonNull};

use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFNumber, CFRange, CFRetained, CFString, CFType, ConcreteType};

use audie_user_text::UserText;

use crate::host::{Silence, Tree};

use super::Mac;

/// Seconds an app has to answer each question. The system's own limit is several times that, and an
/// app that hangs would hold the shortcut for as long.
const ANSWER_WITHIN: f32 = 0.5;

impl Tree for Mac {
    type Element = CFRetained<AXUIElement>;

    /// Asks the whole system, not the front app: a search panel takes the keyboard without coming
    /// to the front.
    fn focused(&self) -> Result<Self::Element, Silence> {
        // SAFETY: it takes nothing and gives an owned element.
        let system = unsafe { AXUIElement::new_system_wide() };
        // On this element the limit is the default of the process. It is always the same value, so
        // two threads here do not disturb each other.
        limit(&system);
        let element: CFRetained<AXUIElement> = attribute(&system, "AXFocusedUIElement")?;
        limit(&element);
        Ok(element)
    }

    fn parent(&self, element: &Self::Element) -> Option<Self::Element> {
        let parent: CFRetained<AXUIElement> = attribute(element, "AXParent").ok()?;
        limit(&parent);
        Some(parent)
    }

    fn process(&self, element: &Self::Element) -> Option<u32> {
        let mut process = 0;
        // SAFETY: the pointer is to a live local of the right type.
        let error = unsafe { element.pid(NonNull::from(&mut process)) };
        check(error).ok()?;
        u32::try_from(process).ok()
    }

    fn role(&self, element: &Self::Element) -> Option<String> {
        attribute::<CFString>(element, "AXRole")
            .ok()
            .map(|role| role.to_string())
    }

    fn subrole(&self, element: &Self::Element) -> Option<String> {
        attribute::<CFString>(element, "AXSubrole")
            .ok()
            .map(|subrole| subrole.to_string())
    }

    fn selected_text(&self, element: &Self::Element) -> Result<UserText, Silence> {
        attribute(element, "AXSelectedText").map(text)
    }

    fn marked_text(&self, element: &Self::Element) -> Result<UserText, Silence> {
        let markers: CFRetained<CFType> = raw_attribute(element, "AXSelectedTextMarkerRange")?;
        answer(element, "AXStringForTextMarkerRange", &markers).map(text)
    }

    fn selected_range(&self, element: &Self::Element) -> Result<Range<usize>, Silence> {
        let value: CFRetained<AXValue> = attribute(element, "AXSelectedTextRange")?;
        let mut range = CFRange {
            location: 0,
            length: 0,
        };
        // SAFETY: the pointer is to a live local of the type that is asked for, and a value of any
        // other type is refused.
        let read = unsafe { value.value(AXValueType::CFRange, NonNull::from(&mut range).cast()) };
        if !read {
            return Err(Silence::Unknown);
        }
        let start = index(range.location)?;
        Ok(start..start.saturating_add(index(range.length)?))
    }

    fn length(&self, element: &Self::Element) -> Result<usize, Silence> {
        let count: CFRetained<CFNumber> = attribute(element, "AXNumberOfCharacters")?;
        index(count.as_isize().ok_or(Silence::Unknown)?)
    }

    fn text_in(&self, element: &Self::Element, range: Range<usize>) -> Result<UserText, Silence> {
        let mut range = CFRange {
            location: index(range.start)?,
            length: index(range.len())?,
        };
        // SAFETY: the pointer is to a live local of the type that is named, copied by the call.
        let range = unsafe { AXValue::new(AXValueType::CFRange, NonNull::from(&mut range).cast()) }
            .ok_or(Silence::Unknown)?;
        answer(element, "AXStringForRange", &range).map(text)
    }
}

fn index<T, U: TryFrom<T>>(at: T) -> Result<U, Silence> {
    U::try_from(at).map_err(|_| Silence::Unknown)
}

/// Half an emoji, which some apps give, becomes a replacement character.
fn text(string: CFRetained<CFString>) -> UserText {
    UserText::new(string.to_string())
}

fn limit(element: &AXUIElement) {
    // SAFETY: it only takes the element and a number.
    let error = unsafe { element.set_messaging_timeout(ANSWER_WITHIN) };
    if error != AXError::Success {
        tracing::debug!(code = error.0, "no time limit on an accessibility element");
    }
}

fn attribute<T: ConcreteType>(
    element: &AXUIElement,
    name: &'static str,
) -> Result<CFRetained<T>, Silence> {
    typed(raw_attribute(element, name)?)
}

fn raw_attribute(element: &AXUIElement, name: &'static str) -> Result<CFRetained<CFType>, Silence> {
    let mut value = ptr::null();
    // SAFETY: the pointer is to a live local of the right type.
    let error = unsafe {
        element.copy_attribute_value(&CFString::from_static_str(name), NonNull::from(&mut value))
    };
    copied(error, value)
}

fn answer<T: ConcreteType>(
    element: &AXUIElement,
    name: &'static str,
    question: &CFType,
) -> Result<CFRetained<T>, Silence> {
    let mut value = ptr::null();
    // SAFETY: the pointer is to a live local of the right type, and the question is the type the
    // attribute takes. An app that gets another one answers with an error.
    let error = unsafe {
        element.copy_parameterized_attribute_value(
            &CFString::from_static_str(name),
            question,
            NonNull::from(&mut value),
        )
    };
    typed(copied(error, value)?)
}

fn copied(error: AXError, value: *const CFType) -> Result<CFRetained<CFType>, Silence> {
    check(error)?;
    let value = NonNull::new(value.cast_mut()).ok_or(Silence::Nothing)?;
    // SAFETY: a call named Copy that succeeded hands over a reference, taken here once.
    Ok(unsafe { CFRetained::from_raw(value) })
}

fn typed<T: ConcreteType>(value: CFRetained<CFType>) -> Result<CFRetained<T>, Silence> {
    value.downcast().map_err(|_| Silence::Unknown)
}

fn check(error: AXError) -> Result<(), Silence> {
    match error {
        AXError::Success => Ok(()),
        AXError::NoValue => Err(Silence::Nothing),
        AXError::CannotComplete => Err(Silence::TimedOut),
        _ => Err(Silence::Unknown),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_time_out_and_no_value_mean_something() {
        assert_eq!(check(AXError::Success), Ok(()));
        assert_eq!(check(AXError::NoValue), Err(Silence::Nothing));
        assert_eq!(check(AXError::CannotComplete), Err(Silence::TimedOut));
        assert_eq!(check(AXError::APIDisabled), Err(Silence::Unknown));
        assert_eq!(check(AXError::AttributeUnsupported), Err(Silence::Unknown));
    }

    #[test]
    fn a_value_of_the_wrong_type_is_refused() {
        let string: CFRetained<CFString> = CFString::from_static_str("x");
        let value: CFRetained<CFType> = CFRetained::<CFType>::from(&**string);
        assert!(typed::<AXValue>(value.clone()).is_err());
        assert!(typed::<CFString>(value).is_ok());
    }
}
