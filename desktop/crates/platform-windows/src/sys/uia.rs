//! The elements of UI Automation.
#![allow(unsafe_code, reason = "calls to UI Automation")]

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationTextRange, IUIAutomationTreeWalker, TextPatternRangeEndpoint,
    TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start, TextUnit_Character,
    UIA_E_TIMEOUT, UIA_TextPatternId,
};
use windows::core::{Error, Result as Returned};

use crate::host::{Silence, Tree};

/// Windows waits 2 seconds to reach an app and 20 for its answer when nothing is set.
const LIMIT_MS: u32 = 300;

pub(super) struct Uia {
    automation: IUIAutomation2,
    walker: IUIAutomationTreeWalker,
}

impl Uia {
    pub(super) fn new() -> Returned<Self> {
        // SAFETY: COM is on in the thread that calls this, and the class implements the interface
        // since Windows 8.
        let automation: IUIAutomation2 =
            unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }?;
        // SAFETY: a plain setting of an object that is alive.
        unsafe { automation.SetConnectionTimeout(LIMIT_MS) }?;
        // SAFETY: the same.
        unsafe { automation.SetTransactionTimeout(LIMIT_MS) }?;
        // Asking about an element must not bring it to the front.
        // SAFETY: the same.
        unsafe { automation.SetAutoSetFocus(false) }?;
        // SAFETY: the object is alive, and what it returns is checked.
        let walker = unsafe { automation.RawViewWalker() }?;
        Ok(Self { automation, walker })
    }

    #[cfg(test)]
    pub(super) fn element_of(
        &self,
        window: windows::Win32::Foundation::HWND,
    ) -> IUIAutomationElement {
        // SAFETY: a handle that is no window is an error, not undefined.
        unsafe { self.automation.ElementFromHandle(window) }.unwrap()
    }
}

impl Tree for Uia {
    type Element = IUIAutomationElement;

    fn focused(&self) -> Result<Self::Element, Silence> {
        // SAFETY: the object is alive, and what it returns is checked.
        unsafe { self.automation.GetFocusedElement() }.map_err(silence)
    }

    fn parent(&self, element: &Self::Element) -> Option<Self::Element> {
        // SAFETY: both objects are alive. The top of the tree gives an error.
        unsafe { self.walker.GetParentElement(element) }.ok()
    }

    fn process(&self, element: &Self::Element) -> Option<u32> {
        // SAFETY: the element is alive.
        let process = unsafe { element.CurrentProcessId() }.ok()?;
        u32::try_from(process).ok()
    }

    fn is_password(&self, element: &Self::Element) -> Result<bool, Silence> {
        // SAFETY: the element is alive.
        unsafe { element.CurrentIsPassword() }
            .map(|password| password.as_bool())
            .map_err(silence)
    }

    fn framework(&self, element: &Self::Element) -> Option<String> {
        // SAFETY: the element is alive, and the string it returns is ours.
        unsafe { element.CurrentFrameworkId() }
            .ok()
            .map(|name| name.to_string())
    }

    fn selected_text(&self, element: &Self::Element) -> Result<String, Silence> {
        let ranges = selected(&text_pattern(element)?).map_err(silence)?;
        let parts: Returned<Vec<String>> = ranges.iter().map(text_of).collect();
        Ok(parts.map_err(silence)?.join("\n"))
    }

    fn around(&self, element: &Self::Element, reach: i32) -> Result<(String, String), Silence> {
        let pattern = text_pattern(element)?;
        let ranges = selected(&pattern).map_err(silence)?;
        let selection = ranges.first().ok_or(Silence::Nothing)?;
        // SAFETY: the pattern is alive, and what it returns is checked.
        let whole = unsafe { pattern.DocumentRange() }.map_err(silence)?;
        let side = |edge, reach| beside(selection, &whole, edge, reach).map_err(silence);
        Ok((
            side(TextPatternRangeEndpoint_Start, -reach)?,
            side(TextPatternRangeEndpoint_End, reach)?,
        ))
    }
}

fn silence(error: Error) -> Silence {
    if error.code().0.cast_unsigned() == UIA_E_TIMEOUT {
        Silence::TimedOut
    } else {
        Silence::Unknown
    }
}

fn text_pattern(element: &IUIAutomationElement) -> Result<IUIAutomationTextPattern, Silence> {
    // SAFETY: the element is alive, and the pattern of this id has this interface. An element
    // without it gives an error.
    unsafe { element.GetCurrentPatternAs(UIA_TextPatternId) }.map_err(silence)
}

/// Usually one range, empty when it is just the cursor.
fn selected(pattern: &IUIAutomationTextPattern) -> Returned<Vec<IUIAutomationTextRange>> {
    // SAFETY: the pattern is alive, and what it returns is checked.
    let ranges = unsafe { pattern.GetSelection() }?;
    // SAFETY: the list is alive.
    let count = unsafe { ranges.Length() }?;
    (0..count)
        // SAFETY: the index is inside the list.
        .map(|index| unsafe { ranges.GetElement(index) })
        .collect()
}

fn text_of(range: &IUIAutomationTextRange) -> Returned<String> {
    // SAFETY: the range is alive, and -1 asks for all of the text.
    let text = unsafe { range.GetText(-1) }?;
    Ok(String::from_utf16_lossy(&text))
}

/// The text from one edge of the selection outwards, `reach` characters at most. In a page the range
/// can leave the field, so it is cut at the ends of `whole`.
fn beside(
    selection: &IUIAutomationTextRange,
    whole: &IUIAutomationTextRange,
    edge: TextPatternRangeEndpoint,
    reach: i32,
) -> Returned<String> {
    let other = if edge == TextPatternRangeEndpoint_Start {
        TextPatternRangeEndpoint_End
    } else {
        TextPatternRangeEndpoint_Start
    };
    // SAFETY: the range is alive.
    let range = unsafe { selection.Clone() }?;
    // SAFETY: both ranges are alive and of the same text.
    unsafe { range.MoveEndpointByRange(other, selection, edge) }?;
    // SAFETY: the range is alive.
    unsafe { range.MoveEndpointByUnit(edge, TextUnit_Character, reach) }?;
    // SAFETY: both ranges are alive and of the same text.
    let past = unsafe { range.CompareEndpoints(edge, whole, edge) }?;
    if past.signum() == reach.signum() {
        // SAFETY: both ranges are alive and of the same text.
        unsafe { range.MoveEndpointByRange(edge, whole, edge) }?;
    }
    text_of(&range)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use windows::Win32::UI::Controls::EM_SETSEL;

    use super::super::com::Apartment;
    use super::super::station;
    use super::*;

    const ES_MULTILINE: u32 = 0x4;
    const ES_PASSWORD: u32 = 0x20;

    /// With the characters of `selection` selected.
    fn field(text: &'static str, style: u32, selection: (usize, isize)) -> station::Window {
        let window = station::Window::open(station::RICH_EDIT, text, style);
        window.send(EM_SETSEL, selection.0, selection.1);
        window
    }

    #[test]
    fn a_field_gives_its_selection_and_what_is_around_it() {
        let _turn = station::enter();
        let _apartment = Apartment::multithreaded();
        let uia = Uia::new().unwrap();
        let field = field("um dois três", ES_MULTILINE, (3, 7));
        let element = uia.element_of(field.handle);

        assert_eq!(uia.is_password(&element), Ok(false));
        assert_eq!(uia.framework(&element).as_deref(), Some("Win32"));
        assert_eq!(uia.process(&element), Some(std::process::id()));
        assert_eq!(uia.selected_text(&element).as_deref(), Ok("dois"));
        let sides = |reach| uia.around(&element, reach).unwrap();
        assert_eq!(sides(200), ("um ".to_owned(), " três".to_owned()));
        assert_eq!(sides(2), ("m ".to_owned(), " t".to_owned()));
    }

    #[test]
    fn just_the_cursor_is_an_empty_selection() {
        let _turn = station::enter();
        let _apartment = Apartment::multithreaded();
        let uia = Uia::new().unwrap();
        let field = field("um dois", ES_MULTILINE, (7, 7));
        let element = uia.element_of(field.handle);
        assert_eq!(uia.selected_text(&element).as_deref(), Ok(""));
        assert_eq!(
            uia.around(&element, 4),
            Ok(("dois".to_owned(), String::new()))
        );
    }

    #[test]
    fn a_password_field_says_so() {
        let _turn = station::enter();
        let _apartment = Apartment::multithreaded();
        let uia = Uia::new().unwrap();
        let field = field("segredo", ES_PASSWORD, (0, 7));
        let element = uia.element_of(field.handle);
        assert_eq!(uia.is_password(&element), Ok(true));
    }

    #[test]
    fn a_window_that_hangs_costs_the_limit_and_no_more() {
        let _turn = station::enter();
        let _apartment = Apartment::multithreaded();
        let uia = Uia::new().unwrap();
        let window = field("um dois", ES_MULTILINE, (0, 2));
        let element = uia.element_of(window.handle);
        window.hang();
        let asked = Instant::now();
        assert_eq!(uia.selected_text(&element), Err(Silence::TimedOut));
        assert!(
            asked.elapsed() < Duration::from_secs(2),
            "{:?}",
            asked.elapsed()
        );
    }
}
