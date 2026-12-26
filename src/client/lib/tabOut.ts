import { type RefObject, useEffect } from "react";

// NOTE: #1041, for a non-modal Radix popover, which draws `<TabEnd />` inside its content and passes
// `returnFocusOnTabOut` as its `onFocusOutside`. Radix goes around inside the panel only on a plain Tab
// from the last control. Safari skips buttons and links on a plain Tab, and Option+Tab is not handled
// at all, so there Tab runs off the end of the document and the focus ends on <body>.
const MARK = "data-tab-end";

// NOTE: a focusable element after everything else on the page, which catches Tab on its way out. Only
// at the end: Radix's own `FocusGuards` puts one at the start too, and with a help box opened by the
// pointer the first Tab into the page would land on it instead of on the first control.
export function TabEnd() {
  useEffect(() => {
    const end = document.createElement("span");
    end.tabIndex = 0;
    end.setAttribute(MARK, "");
    end.style.cssText =
      "position:fixed;opacity:0;outline:none;pointer-events:none";
    document.body.append(end);
    return () => end.remove();
  }, []);
  return null;
}

// NOTE: the popover closes, and the focus goes back to the trigger, or to the control it left when that
// one is not in the popover (a help box opened by the pointer). A person who pressed or tabbed onto a
// control of the page keeps it.
export function returnFocusOnTabOut(trigger: RefObject<HTMLElement | null>) {
  return (
    event: CustomEvent<{ originalEvent: { relatedTarget?: unknown } }>,
  ) => {
    if (!(event.target instanceof Element) || !event.target.hasAttribute(MARK))
      return;
    const left = event.detail.originalEvent.relatedTarget;
    const outside =
      left instanceof HTMLElement &&
      !left.closest("[data-radix-popper-content-wrapper]");
    (outside ? left : trigger.current)?.focus();
  };
}
