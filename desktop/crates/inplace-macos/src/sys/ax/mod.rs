//! The accessibility tree.
#![allow(
    unsafe_code,
    reason = "the accessibility API takes untyped attributes and out pointers"
)]

mod ask;
mod font;
mod mode;

use std::ops::Range;
use std::ptr::NonNull;

use audie_inplace::SurfaceError;
use audie_inplace::space::{AxPoints, Rect};
use objc2_application_services::{
    AXError, AXTextMarker, AXTextMarkerRange, AXUIElement, AXValue, AXValueType,
};
use objc2_core_foundation::{
    CFArray, CFNumber, CFRange, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
    ConcreteType, Type,
};

use super::Mac;
use crate::host::{Patience, RunFont, Step, Stretch, Tree, WindowNumber};
use ask::{answer, answer_or_none, attribute};
pub(super) use mode::turn_off;

/// Something of accessibility, on any thread.
pub(crate) struct Shared<T>(CFRetained<T>);

// SAFETY: Core Foundation counts references atomically, and the values kept here (elements, markers
// and their ranges) never change once made. Accessibility takes calls from any thread.
unsafe impl<T> Send for Shared<T> {}

impl<T: Type> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

type Element = Shared<AXUIElement>;

/// Seconds an app has to answer each question.
const LOOKUP: f32 = 0.25;
const TICK: f32 = 0.05;
/// On the element of the whole system the limit is the default of the process, so this is the value
/// that the reader of the selection sets there too.
const SYSTEM: f32 = 0.5;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    /// Private, and the same since macOS 10: the only way from a window of accessibility to the
    /// number that the window server and `orderWindow:relativeTo:` know it by.
    fn _AXUIElementGetWindow(element: &AXUIElement, window: *mut u32) -> AXError;
}

fn limit(element: &AXUIElement, seconds: f32) {
    // SAFETY: it only takes the element and a number.
    let error = unsafe { element.set_messaging_timeout(seconds) };
    if error != AXError::Success {
        tracing::debug!(code = error.0, "no time limit on an accessibility element");
    }
}

/// Every element another app gives comes through here, so none is asked with no limit.
fn element(raw: CFRetained<AXUIElement>) -> Element {
    limit(&raw, TICK);
    Shared(raw)
}

/// The element of a whole app.
fn application(process: i32) -> CFRetained<AXUIElement> {
    // SAFETY: any number will do. The element of a process that is not there answers with errors.
    let app = unsafe { AXUIElement::new_application(process) };
    limit(&app, LOOKUP);
    app
}

fn focused_of(whole: &AXUIElement) -> Option<Element> {
    attribute(whole, "AXFocusedUIElement").ok().map(element)
}

/// What an `AXValue` can hold.
trait Packed: Sized {
    const KIND: AXValueType;
    const ZERO: Self;
}

impl Packed for CGPoint {
    const KIND: AXValueType = AXValueType::CGPoint;
    const ZERO: Self = Self::ZERO;
}

impl Packed for CGSize {
    const KIND: AXValueType = AXValueType::CGSize;
    const ZERO: Self = Self::ZERO;
}

impl Packed for CGRect {
    const KIND: AXValueType = AXValueType::CGRect;
    const ZERO: Self = Self::ZERO;
}

impl Packed for CFRange {
    const KIND: AXValueType = AXValueType::CFRange;
    const ZERO: Self = Self {
        location: 0,
        length: 0,
    };
}

/// The value inside an `AXValue`, or `None` for another kind of value.
fn unpack<T: Packed>(value: &AXValue) -> Option<T> {
    let mut out = T::ZERO;
    // SAFETY: the pointer is to a live local of the type that the kind names, and a value of any
    // other kind is refused.
    let read = unsafe { value.value(T::KIND, NonNull::from(&mut out).cast()) };
    read.then_some(out)
}

fn rect(origin: CGPoint, size: CGSize) -> Rect<AxPoints> {
    Rect::new(origin.x, origin.y, size.width, size.height)
}

fn cf_range(range: Range<u32>) -> Option<CFRetained<CFType>> {
    let length = range.end.checked_sub(range.start)?;
    let mut range = CFRange::new(
        isize::try_from(range.start).ok()?,
        isize::try_from(length).ok()?,
    );
    // SAFETY: the pointer is to a live local of the type that is named, copied by the call.
    let value = unsafe { AXValue::new(AXValueType::CFRange, NonNull::from(&mut range).cast()) };
    value.map(|value| CFRetained::<CFType>::from(&**value))
}

/// Asks about a stretch, with the attribute for each way to say it.
fn about<T: ConcreteType>(
    of: &Element,
    stretch: &Stretch<Shared<AXTextMarkerRange>>,
    by_index: &'static str,
    by_marker: &'static str,
) -> Result<CFRetained<T>, SurfaceError> {
    match stretch {
        Stretch::Index(range) => {
            let range = cf_range(range.clone()).ok_or(SurfaceError::Failed)?;
            answer(&of.0, by_index, &range)
        }
        Stretch::Marked(marked) => answer(&of.0, by_marker, &marked.0),
    }
}

impl Tree for Mac {
    type Element = Element;
    type Marker = Shared<AXTextMarker>;
    type Marked = Shared<AXTextMarkerRange>;

    fn focused(&self) -> Option<Element> {
        // SAFETY: it takes nothing and gives an owned element.
        let system = unsafe { AXUIElement::new_system_wide() };
        limit(&system, SYSTEM);
        focused_of(&system)
    }

    fn focused_in(&self, process: i32) -> Option<Element> {
        focused_of(&application(process))
    }

    fn set_patience(&self, element: &Element, patience: Patience) {
        limit(
            &element.0,
            match patience {
                Patience::Lookup => LOOKUP,
                Patience::Tick => TICK,
            },
        );
    }

    fn process(&self, element: &Element) -> Option<i32> {
        let mut process = 0;
        // SAFETY: the pointer is to a live local of the right type.
        let error = unsafe { element.0.pid(NonNull::from(&mut process)) };
        (error == AXError::Success).then_some(process)
    }

    fn parent(&self, of: &Element) -> Option<Element> {
        attribute(&of.0, "AXParent").ok().map(element)
    }

    fn children(&self, of: &Element) -> Vec<Element> {
        let Ok(children) = attribute::<CFArray>(&of.0, "AXChildren") else {
            return Vec::new();
        };
        // SAFETY: an array that accessibility gives holds Core Foundation objects.
        let children = unsafe { CFRetained::cast_unchecked::<CFArray<CFType>>(children) };
        children
            .iter()
            .filter_map(|child| child.downcast::<AXUIElement>().ok())
            .map(element)
            .collect()
    }

    fn role(&self, of: &Element) -> Option<String> {
        attribute::<CFString>(&of.0, "AXRole")
            .ok()
            .map(|role| role.to_string())
    }

    fn frame(&self, of: &Element) -> Option<Rect<AxPoints>> {
        let origin = attribute::<AXValue>(&of.0, "AXPosition").ok()?;
        let size = attribute::<AXValue>(&of.0, "AXSize").ok()?;
        Some(rect(unpack(&origin)?, unpack(&size)?))
    }

    fn window(&self, of: &Element) -> Option<WindowNumber> {
        let window: CFRetained<AXUIElement> = attribute(&of.0, "AXWindow")
            .or_else(|_| attribute(&of.0, "AXTopLevelUIElement"))
            .ok()?;
        limit(&window, LOOKUP);
        let mut number = 0;
        // SAFETY: the element is alive and the pointer is to a live local of the right type.
        let error = unsafe { _AXUIElementGetWindow(&window, &raw mut number) };
        (error == AXError::Success && number != 0).then_some(WindowNumber(number))
    }

    fn selection_start(&self, of: &Element) -> Result<u32, SurfaceError> {
        let value: CFRetained<AXValue> = attribute(&of.0, "AXSelectedTextRange")?;
        unpack::<CFRange>(&value)
            .and_then(|range| u32::try_from(range.location).ok())
            .ok_or(SurfaceError::Failed)
    }

    fn selected(&self, of: &Element) -> Result<Self::Marked, SurfaceError> {
        attribute(&of.0, "AXSelectedTextMarkerRange").map(Shared)
    }

    fn index_of(&self, of: &Element, at: &Self::Marker) -> Result<u32, SurfaceError> {
        answer::<CFNumber>(&of.0, "AXIndexForTextMarker", &at.0)?
            .as_i64()
            .and_then(|index| u32::try_from(index).ok())
            .ok_or(SurfaceError::Failed)
    }

    fn marked_at(&self, of: &Element, range: Range<u32>) -> Result<Self::Marked, SurfaceError> {
        let marker = |index: u32| {
            let index = CFNumber::new_i64(i64::from(index));
            answer::<AXTextMarker>(&of.0, "AXTextMarkerForIndex", &index)
        };
        let ends = CFArray::from_retained_objects(&[marker(range.start)?, marker(range.end)?]);
        answer(&of.0, "AXTextMarkerRangeForUnorderedTextMarkers", &ends).map(Shared)
    }

    fn ends(&self, marked: &Self::Marked) -> (Self::Marker, Self::Marker) {
        // SAFETY: the range is alive, and what is copied out of it is owned.
        let start = unsafe { marked.0.start_marker() };
        // SAFETY: as above.
        let end = unsafe { marked.0.end_marker() };
        (Shared(start), Shared(end))
    }

    fn between(&self, from: &Self::Marker, to: &Self::Marker) -> Self::Marked {
        // SAFETY: both markers are alive, and the range that is made is owned.
        Shared(unsafe { AXTextMarkerRange::new(None, &from.0, &to.0) })
    }

    fn same_place(&self, a: &Self::Marker, b: &Self::Marker) -> bool {
        a.0 == b.0
    }

    fn step(
        &self,
        page: &Element,
        step: Step,
        from: &Self::Marker,
    ) -> Result<Option<Self::Marker>, SurfaceError> {
        let name = match step {
            Step::WordEnd => "AXNextWordEndTextMarkerForTextMarker",
            Step::WordStart => "AXPreviousWordStartTextMarkerForTextMarker",
            Step::Character => "AXNextTextMarkerForTextMarker",
        };
        Ok(answer_or_none(&page.0, name, &from.0)?.map(Shared))
    }

    fn element_at(
        &self,
        page: &Element,
        at: &Self::Marker,
    ) -> Result<Option<Element>, SurfaceError> {
        Ok(answer_or_none(&page.0, "AXUIElementForTextMarker", &at.0)?.map(element))
    }

    fn marked_in(
        &self,
        page: &Element,
        element: &Element,
    ) -> Result<Option<Self::Marked>, SurfaceError> {
        let marked = answer_or_none(&page.0, "AXTextMarkerRangeForUIElement", &element.0)?;
        Ok(marked.map(Shared))
    }

    fn bounds(
        &self,
        element: &Element,
        stretch: &Stretch<Self::Marked>,
    ) -> Result<Rect<AxPoints>, SurfaceError> {
        let value: CFRetained<AXValue> = about(
            element,
            stretch,
            "AXBoundsForRange",
            "AXBoundsForTextMarkerRange",
        )?;
        unpack::<CGRect>(&value)
            .map(|found| rect(found.origin, found.size))
            .ok_or(SurfaceError::Failed)
    }

    /// Half an emoji, which Chromium gives as a word, becomes a replacement character.
    fn string(
        &self,
        element: &Element,
        stretch: &Stretch<Self::Marked>,
    ) -> Result<String, SurfaceError> {
        about::<CFString>(
            element,
            stretch,
            "AXStringForRange",
            "AXStringForTextMarkerRange",
        )
        .map(|text| text.to_string())
    }

    fn font(&self, element: &Element, stretch: &Stretch<Self::Marked>) -> Option<RunFont> {
        let text = about(
            element,
            stretch,
            "AXAttributedStringForRange",
            "AXAttributedStringForTextMarkerRange",
        );
        font::run_font(&*text.ok()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_that_is_not_there_answers_nothing() {
        let app = Shared(application(i32::MAX));
        assert_eq!(Mac.process(&app), Some(i32::MAX));
        assert_eq!(Mac.role(&app), None);
        assert!(Mac.children(&app).is_empty());
        assert!(Mac.focused_in(i32::MAX).is_none());
    }
}
