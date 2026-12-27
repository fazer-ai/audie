#![allow(unsafe_code, reason = "UI Automation is COM")]

use std::slice;

use audie_inplace::SurfaceError;
use audie_inplace::space::{Physical, Rect};
use windows::Win32::Foundation::{CO_E_OBJNOTCONNECTED, RPC_E_DISCONNECTED, WIN32_ERROR};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, SAFEARRAY};
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetUBound, SafeArrayUnaccessData,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationTextRange, IUIAutomationTreeWalker, TextPatternRangeEndpoint,
    TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start, TextUnit_Character,
    UIA_BackgroundColorAttributeId, UIA_E_ELEMENTNOTAVAILABLE, UIA_FontNameAttributeId,
    UIA_FontSizeAttributeId, UIA_FontWeightAttributeId, UIA_ForegroundColorAttributeId,
    UIA_IsItalicAttributeId, UIA_TEXTATTRIBUTE_ID, UIA_TextPatternId,
};
use windows::core::{BSTR, Error, HRESULT, Result};

use super::com::{Apartment, Shared};
use super::windows::PhysicalPixels;
use crate::face::Face;
use crate::host::{Answer, Element, End, Passage, PassageFont, TextColors};

/// How long a call to an app may take, in milliseconds. Without it one that hangs keeps the caller
/// for 20 seconds. Raising it only helps a page that is still cold, which is asked again anyway.
const CALL_LIMIT: u32 = 300;

/// The process of the app ended. Windows calls it `RPC_S_SERVER_UNAVAILABLE`.
const SERVER_UNAVAILABLE: WIN32_ERROR = WIN32_ERROR(1722);

/// The client of UI Automation.
#[derive(Clone)]
pub(super) struct Automation {
    client: Shared<IUIAutomation2>,
    tree: Shared<IUIAutomationTreeWalker>,
}

impl Automation {
    /// To be called on a thread that never set COM up, one at a time.
    pub(super) fn new() -> Result<Self> {
        let apartment = Apartment::open()?;
        // SAFETY: the class implements the interface asked for, since Windows 8.
        let client: IUIAutomation2 =
            unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }?;
        // SAFETY: a setter on an object that is alive.
        unsafe { client.SetConnectionTimeout(CALL_LIMIT) }?;
        // SAFETY: as above.
        unsafe { client.SetTransactionTimeout(CALL_LIMIT) }?;
        // SAFETY: a getter on an object that is alive.
        let tree = unsafe { client.RawViewWalker() }?;
        Ok(Self {
            client: Shared::new(client, &apartment),
            tree: Shared::new(tree, &apartment),
        })
    }

    pub(super) fn focused(&self) -> Answer<UiaElement> {
        // SAFETY: a query on an object that is alive.
        let element = unsafe { self.client.GetFocusedElement() }.map_err(unanswered)?;
        Ok(self.element(element))
    }

    /// The element of a window made by a test.
    #[cfg(test)]
    pub(super) fn of_window(&self, window: windows::Win32::Foundation::HWND) -> Answer<UiaElement> {
        // SAFETY: a query on an object that is alive. A window that is gone is an error.
        let element = unsafe { self.client.ElementFromHandle(window) }.map_err(unanswered)?;
        Ok(self.element(element))
    }

    fn element(&self, element: IUIAutomationElement) -> UiaElement {
        UiaElement {
            element: self.client.with(element),
            tree: self.tree.clone(),
        }
    }
}

pub(crate) struct UiaElement {
    element: Shared<IUIAutomationElement>,
    tree: Shared<IUIAutomationTreeWalker>,
}

impl UiaElement {
    fn text_pattern(&self) -> Answer<Option<IUIAutomationTextPattern>> {
        // SAFETY: the interface is the one of the pattern with this number.
        present(unsafe {
            self.element
                .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
        })
    }
}

impl Element for UiaElement {
    type Passage = UiaPassage;

    fn process(&self) -> Answer<u32> {
        // SAFETY: a query on an object that is alive.
        let process = unsafe { self.element.CurrentProcessId() }.map_err(unanswered)?;
        u32::try_from(process).map_err(|_| SurfaceError::Failed)
    }

    fn parent(&self) -> Answer<Option<Self>> {
        // SAFETY: a query on an object that is alive, about another one that is too.
        let parent = present(unsafe { self.tree.GetParentElement(&*self.element) })?;
        Ok(parent.map(|parent| Self {
            element: self.element.with(parent),
            tree: self.tree.clone(),
        }))
    }

    fn selections(&self) -> Answer<Vec<UiaPassage>> {
        let Some(pattern) = self.text_pattern()? else {
            return Ok(Vec::new());
        };
        // SAFETY: a query on an object that is alive.
        let Some(ranges) = present(unsafe { pattern.GetSelection() })? else {
            return Ok(Vec::new());
        };
        // SAFETY: a getter on an object that is alive.
        let count = unsafe { ranges.Length() }.map_err(unanswered)?;
        (0..count)
            .map(|at| {
                // SAFETY: a getter on an object that is alive, inside of its length.
                let range = unsafe { ranges.GetElement(at) }.map_err(unanswered)?;
                Ok(UiaPassage(self.element.with(range)))
            })
            .collect()
    }

    fn whole(&self) -> Answer<Option<UiaPassage>> {
        let Some(pattern) = self.text_pattern()? else {
            return Ok(None);
        };
        // SAFETY: a query on an object that is alive.
        let range = present(unsafe { pattern.DocumentRange() })?;
        Ok(range.map(|range| UiaPassage(self.element.with(range))))
    }

    fn frame(&self) -> Option<Rect<Physical>> {
        let _pixels = PhysicalPixels::enter();
        // SAFETY: a query on an object that is alive.
        let frame = unsafe { self.element.CurrentBoundingRectangle() }.ok()?;
        Some(super::windows::rect(&frame)).filter(|r| !r.is_empty())
    }

    fn framework(&self) -> String {
        // SAFETY: a query on an object that is alive.
        name(unsafe { self.element.CurrentFrameworkId() })
    }

    fn class(&self) -> String {
        // SAFETY: a query on an object that is alive.
        name(unsafe { self.element.CurrentClassName() })
    }
}

pub(crate) struct UiaPassage(Shared<IUIAutomationTextRange>);

impl UiaPassage {
    fn attribute(&self, attribute: UIA_TEXTATTRIBUTE_ID) -> Option<VARIANT> {
        // SAFETY: a query on an object that is alive.
        unsafe { self.0.GetAttributeValue(attribute) }.ok()
    }
}

impl Passage for UiaPassage {
    fn copy(&self) -> Answer<Self> {
        // SAFETY: a query on an object that is alive.
        let range = unsafe { self.0.Clone() }.map_err(unanswered)?;
        Ok(Self(self.0.with(range)))
    }

    fn text(&self) -> Answer<String> {
        // SAFETY: a query on an object that is alive. -1 is no limit of length.
        let text = unsafe { self.0.GetText(-1) }.map_err(unanswered)?;
        Ok(String::from_utf16_lossy(&text))
    }

    fn rects(&self) -> Answer<Vec<Rect<Physical>>> {
        let _pixels = PhysicalPixels::enter();
        // SAFETY: a query on an object that is alive.
        let array = unsafe { self.0.GetBoundingRectangles() }.map_err(unanswered)?;
        let numbers = Numbers(array).read().map_err(unanswered)?;
        let (rects, _) = numbers.as_chunks::<4>();
        Ok(rects
            .iter()
            .map(|[x, y, w, h]| Rect::new(*x, *y, *w, *h))
            .collect())
    }

    fn step(&self, end: End, by: i32) -> Answer<i32> {
        // SAFETY: a call on an object that is alive.
        unsafe {
            self.0
                .MoveEndpointByUnit(endpoint(end), TextUnit_Character, by)
        }
        .map_err(unanswered)
    }

    fn meet(&self, end: End, other: &Self, to: End) -> Answer<()> {
        // SAFETY: a call on an object that is alive, about another one that is too.
        unsafe {
            self.0
                .MoveEndpointByRange(endpoint(end), &*other.0, endpoint(to))
        }
        .map_err(unanswered)
    }

    // An attribute the app does not give, or that changes inside of the passage, is a marker object
    // and not a value, so it does not convert.
    fn font(&self) -> Option<PassageFont> {
        let family = BSTR::try_from(&self.attribute(UIA_FontNameAttributeId)?).ok()?;
        let points = f64::try_from(&self.attribute(UIA_FontSizeAttributeId)?).ok()?;
        let weight = self.attribute(UIA_FontWeightAttributeId)?;
        let italic = self.attribute(UIA_IsItalicAttributeId)?;
        Some(PassageFont {
            face: Face::new(
                family.to_string(),
                i32::try_from(&weight).ok(),
                bool::try_from(&italic).unwrap_or(false),
            ),
            points,
        })
    }

    fn colors(&self) -> Option<TextColors> {
        let color = |attribute| u32::try_from(&self.attribute(attribute)?).ok();
        Some(TextColors {
            ink: color(UIA_ForegroundColorAttributeId)?,
            paper: color(UIA_BackgroundColorAttributeId)?,
        })
    }
}

/// An array of numbers that UI Automation gave, to be freed here.
struct Numbers(*mut SAFEARRAY);

impl Numbers {
    /// None is as good as empty: the text does not show.
    fn read(&self) -> Result<Vec<f64>> {
        if self.0.is_null() {
            return Ok(Vec::new());
        }
        // SAFETY: the array is alive until `drop`.
        let last = unsafe { SafeArrayGetUBound(self.0, 1) }?;
        let count = usize::try_from(last + 1).unwrap_or(0);
        let mut data = std::ptr::null_mut();
        // SAFETY: the array is alive, and the lock is given back below.
        unsafe { SafeArrayAccessData(self.0, &mut data) }?;
        let numbers = if count == 0 {
            Vec::new()
        } else {
            // SAFETY: the array starts at 0, holds `count` doubles, and is locked.
            unsafe { slice::from_raw_parts(data.cast::<f64>(), count) }.to_vec()
        };
        // SAFETY: it was locked above, and `data` is not used anymore.
        unsafe { SafeArrayUnaccessData(self.0) }?;
        Ok(numbers)
    }
}

impl Drop for Numbers {
    fn drop(&mut self) {
        if self.0.is_null() {
            return;
        }
        // SAFETY: the caller of UI Automation owns the array, and this is its only owner.
        if let Err(error) = unsafe { SafeArrayDestroy(self.0) } {
            tracing::debug!(%error, "an array of rectangles was not freed");
        }
    }
}

fn endpoint(end: End) -> TextPatternRangeEndpoint {
    match end {
        End::First => TextPatternRangeEndpoint_Start,
        End::Last => TextPatternRangeEndpoint_End,
    }
}

/// `None` when the call went well and there is no such object.
fn present<T>(result: Result<T>) -> Answer<Option<T>> {
    match result {
        Ok(object) => Ok(Some(object)),
        Err(error) if error.code().is_ok() => Ok(None),
        Err(error) => Err(unanswered(error)),
    }
}

fn unanswered(error: Error) -> SurfaceError {
    let gone = [
        HRESULT(UIA_E_ELEMENTNOTAVAILABLE.cast_signed()),
        RPC_E_DISCONNECTED,
        CO_E_OBJNOTCONNECTED,
        SERVER_UNAVAILABLE.to_hresult(),
    ];
    if gone.contains(&error.code()) {
        SurfaceError::Gone
    } else {
        SurfaceError::Failed
    }
}

/// Empty when it has none.
fn name(name: Result<BSTR>) -> String {
    name.map(|name| name.to_string()).unwrap_or_default()
}
