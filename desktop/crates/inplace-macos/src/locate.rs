//! From a text that was just selected to where it is on screen.

use std::sync::Arc;
use std::time::Duration;

use audie_inplace::TextSurface;
use audie_inplace::space::AxPoints;

use crate::host::{Host, Patience};
use crate::modes::Modes;
use crate::native::NativeText;
use crate::view::LEVELS;
use crate::web::WebText;

/// How far up the selection is looked for: Safari puts it on the page, above the element in focus.
const SELECTION_LEVELS: usize = 4;

/// After this long no other element is tried: the reading has started, and does without.
const LOOKUP_LIMIT: Duration = Duration::from_millis(500);

/// Where `text`, the selection of `process`, is. `None` when that app has no way to place it.
///
/// A page of a Chromium app gets its complete accessibility mode turned on first, so that its word
/// rectangles come while the reading starts. A native field of the same app does not need it.
///
/// Until something asks for that mode, such an app may show no page at all. So it is also turned on
/// when the text was not found, for the next look to find it.
pub(crate) fn locate<H: Host>(
    host: &H,
    modes: &Arc<Modes<H>>,
    process: Option<u32>,
    text: &str,
) -> Option<Box<dyn TextSurface<AxPoints>>> {
    let found = look(host, modes, process, text);
    if found.is_none()
        && let Some(process) = process
            .and_then(|process| i32::try_from(process).ok())
            .or_else(|| host.front())
        && let Some(family) = host.family(process)
    {
        modes.request(process, family);
    }
    found
}

fn look<H: Host>(
    host: &H,
    modes: &Arc<Modes<H>>,
    process: Option<u32>,
    text: &str,
) -> Option<Box<dyn TextSurface<AxPoints>>> {
    let started = host.now();
    let element = focused(host, process)?;
    // The process the element is in, which the mode is asked of.
    let process = host.process(&element)?;
    if let Some(family) = host.family(process)
        && let Some(page) = page_of(host, &element)
    {
        modes.request(process, family);
        let found = WebText::find(host, modes, process, family, page, &element, text)?;
        calm(host, &element);
        tracing::debug!(process, ?family, "in-place highlight: found in a page");
        return Some(Box::new(found));
    }
    let mut current = Some(element);
    for _ in 0..SELECTION_LEVELS {
        let element = current?;
        host.set_patience(&element, Patience::Lookup);
        if let Some(found) = NativeText::find(host, element.clone(), text) {
            calm(host, &element);
            tracing::debug!(process, "in-place highlight: found in an element");
            return Some(Box::new(found));
        }
        if host.now().saturating_duration_since(started) >= LOOKUP_LIMIT {
            return None;
        }
        current = host.parent(&element);
    }
    None
}

/// The element with the keyboard, in the app the selection was read from.
///
/// The whole system is asked first, as the reader of the selection does: a page can live in a
/// process that is not the app's, and a search panel takes the keyboard without coming to the front.
fn focused<H: Host>(host: &H, process: Option<u32>) -> Option<H::Element> {
    let wanted = process.and_then(|process| i32::try_from(process).ok());
    let focused = host
        .focused()
        .filter(|element| wanted.is_none() || host.process(element) == wanted);
    let element = match focused {
        Some(element) => element,
        None => host.focused_in(wanted.or_else(|| host.front())?)?,
    };
    host.set_patience(&element, Patience::Lookup);
    Some(element)
}

/// The page that holds `element`: itself, or one of the elements around it.
fn page_of<H: Host>(host: &H, element: &H::Element) -> Option<H::Element> {
    let mut current = element.clone();
    for _ in 0..LEVELS {
        host.set_patience(&current, Patience::Lookup);
        if host.role(&current).as_deref() == Some("AXWebArea") {
            return Some(current);
        }
        current = host.parent(&current)?;
    }
    None
}

/// From here on the element is asked many times a second.
fn calm<H: Host>(host: &H, element: &H::Element) {
    host.set_patience(element, Patience::Tick);
}
