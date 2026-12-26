//! Finds the selection that is about to be read in the app it is in.

use std::time::Duration;

use audie_inplace::SurfaceError;

use crate::align::{Aligned, align, is_blank, only_place};
use crate::host::{Answer, Desktop, Element, Passage, Window};
use crate::walk::Walk;

/// A page of Chromium has no text until somebody asks for it, and builds it in about 200 ms. Any
/// other app that has the text answers at once.
const COLD_LIMIT: Duration = Duration::from_secs(1);
const COLD_RETRY: Duration = Duration::from_millis(50);
/// How far up from the focused element its text may be.
const ANCESTORS: usize = 14;

/// The selection, in its app.
pub(crate) struct Located<E: Element> {
    pub element: E,
    pub selection: E::Passage,
    pub text: Aligned,
    pub window: Window,
}

/// The selection of the focused element of `process`, when it is `text`. Without a process, of
/// whatever app is in front. Takes up to a second. `None` is an app that does not say where its text
/// is, or a selection that is another one by now.
pub(crate) fn locate<D: Desktop>(
    desktop: &D,
    process: Option<u32>,
    text: &str,
) -> Option<Located<D::Element>> {
    let until = desktop.now() + COLD_LIMIT;
    loop {
        match focused(desktop, process, text) {
            Ok(found) => return found,
            // It is still building its text, or slow. It never means that nothing is selected.
            Err(_) if desktop.now() < until => desktop.sleep(COLD_RETRY),
            Err(_) => return None,
        }
    }
}

fn focused<D: Desktop>(
    desktop: &D,
    process: Option<u32>,
    text: &str,
) -> Answer<Option<Located<D::Element>>> {
    let Some((window, front)) = desktop.foreground() else {
        return Ok(None);
    };
    let element = desktop.focused()?;
    let owner = element.process()?;
    // The page of an app made with WebView2 is of another process than its window.
    let asked = process.is_none_or(|process| process == owner || process == front);
    // A program that asks UI Automation about its own windows can hang on itself.
    if !asked || owner == std::process::id() {
        return Ok(None);
    }
    let until = desktop.now() + COLD_LIMIT;
    find(element, window, text, &|| desktop.now() >= until)
}

/// Looks for the selection in an element and in what is around it. `Failed` when the answer may
/// change soon.
pub(crate) fn find<E: Element>(
    element: E,
    window: Window,
    text: &str,
    late: &dyn Fn() -> bool,
) -> Answer<Option<Located<E>>> {
    let cold = element.framework() == "Chrome";
    let mut unanswered = false;
    let mut next = Some(element);
    for _ in 0..ANCESTORS {
        let Some(element) = next else { break };
        match selected(&element, text, late) {
            Ok(Some((selection, text))) => {
                return Ok(Some(Located {
                    element,
                    selection,
                    text,
                    window,
                }));
            }
            Ok(None) => {}
            Err(_) => unanswered = true,
        }
        next = element.parent()?;
    }
    if cold || unanswered {
        Err(SurfaceError::Failed)
    } else {
        Ok(None)
    }
}

fn selected<E: Element>(
    element: &E,
    text: &str,
    late: &dyn Fn() -> bool,
) -> Answer<Option<(E::Passage, Aligned)>> {
    let mut nothing = true;
    for selection in element.selections()? {
        let selected = selection.text()?;
        nothing &= selected.chars().all(is_blank);
        if let Some(aligned) = align(text, selected) {
            return Ok(Some((selection, aligned)));
        }
    }
    if nothing && element.framework() == "Gecko" {
        in_page(element, text, late)
    } else {
        Ok(None)
    }
}

/// Firefox only knows of a selection made after somebody first asked for its text, so the first one
/// that is read is looked for in the whole page.
fn in_page<E: Element>(
    element: &E,
    text: &str,
    late: &dyn Fn() -> bool,
) -> Answer<Option<(E::Passage, Aligned)>> {
    let Some(page) = element.whole()? else {
        return Ok(None);
    };
    let letters = page.text()?;
    let Some(place) = only_place(text, &letters) else {
        return Ok(None);
    };
    let Some(letters) = align(&letters.clone(), letters) else {
        return Ok(None);
    };
    let mut walk = Walk::new(letters, page);
    let Some(passage) = walk.place(place, late)? else {
        return Ok(None);
    };
    let passage = passage.copy()?;
    let aligned = align(text, passage.text()?);
    Ok(aligned.map(|aligned| (passage, aligned)))
}
