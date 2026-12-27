import {
  type FocusEvent,
  type KeyboardEvent,
  type RefObject,
  useEffect,
  useLayoutEffect,
  useRef,
} from "react";

// NOTE: below this height the dialog itself scrolls, instead of its title, description and body
// (docs/modals.md). The classes write the same query out, since Tailwind only generates literals.
const SHORT_WINDOW = "(max-height: 30rem)";

function isShort(): boolean {
  return (
    typeof window.matchMedia === "function" &&
    window.matchMedia(SHORT_WINDOW).matches
  );
}

// NOTE: #867. Where the dialog itself scrolls, Radix moves the focus with `preventScroll` when Tab
// wraps around (Shift+Tab from the first control to the last, Tab from the last back to the first),
// so the focused control would sit out of sight. Bring it into view; `nearest` leaves a control
// already in view where it is. Only for a move inside the dialog: the focus Radix puts on Close when
// the dialog opens comes from outside, and scrolling to it would push the start of a long title out
// of view if Close ever sat below it. And only after a Tab: a press focuses with
// `preventScroll` on purpose where the pointer's coordinates matter (the capture editor's redaction
// boxes), a press in a text field places the caret, and scrolling under the pointer would move what
// it drags. `:focus-visible` does not tell them apart, since a clicked text field matches it.
export function useTabIntoView() {
  const tabbed = useRef(false);
  return {
    onKeyDownCapture: (e: KeyboardEvent<HTMLElement>) => {
      if (e.key === "Tab") tabbed.current = true;
    },
    onPointerDownCapture: () => {
      tabbed.current = false;
    },
    onFocus: (e: FocusEvent<HTMLElement>) => {
      const dialog = e.currentTarget;
      if (e.target === dialog) return;
      const from = e.relatedTarget;
      if (!(from instanceof Node) || !dialog.contains(from)) return;
      if (!tabbed.current) return;
      if (dialog.scrollHeight <= dialog.clientHeight + 1) return;
      e.target.scrollIntoView({ block: "nearest", inline: "nearest" });
    },
  };
}

type TextPosition = { node: Node; offset: number };
// Where the person was reading: a position in the text, and how far below the top of the box that
// scrolls it was painted.
type Reading = TextPosition & { below: number };

function textAt(x: number, y: number): TextPosition | null {
  // NOTE: the standard one is missing in Safari, which has the other.
  if (typeof document.caretPositionFromPoint === "function") {
    const at = document.caretPositionFromPoint(x, y);
    return at && { node: at.offsetNode, offset: at.offset };
  }
  if (typeof document.caretRangeFromPoint === "function") {
    const at = document.caretRangeFromPoint(x, y);
    return at && { node: at.startContainer, offset: at.startOffset };
  }
  return null;
}

function paintedTop({ node, offset }: TextPosition): number | null {
  if (node instanceof Text) {
    const range = document.createRange();
    range.setStart(node, Math.min(offset, node.length));
    range.setEnd(node, Math.min(offset + 1, node.length));
    const rect = range.getClientRects()[0];
    if (rect) return rect.top;
  }
  const child = node.childNodes[offset];
  const element =
    child instanceof Element
      ? child
      : node instanceof Element
        ? node
        : node.parentElement;
  return element?.getBoundingClientRect().top ?? null;
}

// NOTE: #987. Crossing 30rem of height swaps the box that scrolls, and the new one starts at its
// top: the text being read, or the focused action, would go out of view with nobody having moved it.
// `regions` are the parts that scroll on their own in a taller window.
export function useShortWindowScroll(
  dialog: HTMLElement | null,
  regions: RefObject<(HTMLElement | null)[]>,
) {
  useEffect(() => {
    if (!dialog) return;
    let reading: Reading | null = null;
    // What the person did last: used the focused control, or scrolled (wheel, touch, keys, the bar).
    let scrolledSinceFocus = false;
    // NOTE: a scroll the person did not ask for arrives in the frame after what caused it: the browser
    // showing a control that took the focus or the caret being typed at, or this hook on a resize.
    let settling = 0;
    const settle = () => {
      cancelAnimationFrame(settling);
      settling = requestAnimationFrame(() => {
        settling = requestAnimationFrame(() => {
          settling = 0;
        });
      });
    };
    let short = isShort();
    const regionOf = (node: Node) =>
      regions.current.find((region) => region?.contains(node)) ?? null;

    const onScroll = (e: Event) => {
      const box = e.target;
      if (!(box instanceof HTMLElement)) return;
      if (box !== dialog && !regions.current.includes(box)) return;
      if (!settling) scrolledSinceFocus = true;
      if (box.scrollTop <= 0) {
        // NOTE: the box a resize retired lands at its top, and says nothing of the reading.
        if (!settling) reading = null;
        return;
      }
      const rect = box.getBoundingClientRect();
      const at = textAt(rect.left + rect.width / 2, rect.top + 8);
      // NOTE: another layer over the dialog (the discard question) hides the text, and moves nothing.
      if (at && !dialog.contains(at.node)) return;
      const top = at && paintedTop(at);
      reading = at && top !== null ? { ...at, below: top - rect.top } : null;
    };
    const onUse = () => {
      scrolledSinceFocus = false;
      settle();
    };
    // NOTE: #993. Coming back from another app, or from the discard question, the browser focuses the
    // same control again, and the person did not use it.
    let focused: EventTarget | null = document.activeElement;
    const onFocus = (e: globalThis.FocusEvent) => {
      if (e.target === focused) return settle();
      focused = e.target;
      onUse();
    };
    // NOTE: a control that really lost the focus (a phone's keyboard dismissed) is used when it takes it
    // again. Leaving the app keeps it as the active element, and the discard question is where it went.
    const onBlur = (e: globalThis.FocusEvent) => {
      if (!e.relatedTarget && document.activeElement !== e.target)
        focused = null;
    };

    const onResize = () => {
      const wasShort = short;
      short = isShort();
      settle();
      if (!short && !wasShort) return;
      // NOTE: read before the scroll below, whose event replaces it.
      const kept = reading?.node.isConnected ? reading : null;
      const box = kept && (short ? dialog : regionOf(kept.node));
      if (kept && box) {
        const top = paintedTop(kept);
        if (top !== null)
          box.scrollTop += top - box.getBoundingClientRect().top - kept.below;
      }
      if (scrolledSinceFocus) return;
      const active = document.activeElement;
      if (!(active instanceof HTMLElement) || active === dialog) return;
      if (!dialog.contains(active)) return;
      // NOTE: a focused region the person is reading is as tall as its text. A field is not one: with its
      // top just cut off, the reading falls inside it, and it still comes whole into view.
      if (
        kept &&
        active.contains(kept.node) &&
        (regions.current.includes(active) ||
          active.offsetHeight > dialog.clientHeight)
      )
        return;
      active.scrollIntoView({ block: "nearest", inline: "nearest" });
    };

    dialog.addEventListener("scroll", onScroll, true);
    dialog.addEventListener("focusin", onFocus);
    dialog.addEventListener("focusout", onBlur);
    dialog.addEventListener("input", onUse);
    window.addEventListener("resize", onResize);
    return () => {
      dialog.removeEventListener("scroll", onScroll, true);
      cancelAnimationFrame(settling);
      dialog.removeEventListener("focusin", onFocus);
      dialog.removeEventListener("focusout", onBlur);
      dialog.removeEventListener("input", onUse);
      window.removeEventListener("resize", onResize);
    };
  }, [dialog, regions]);
}

// NOTE: #987. A new step starts at its top. Only the dialog's own scroll, which exists below 30rem
// alone, and only on the change of step: a keystroke or an error leaves it where it is.
export function useStepFromTop(
  dialog: HTMLElement | null,
  step: string | undefined,
) {
  // biome-ignore lint/correctness/useExhaustiveDependencies: `step` is what sends it to the top
  useLayoutEffect(() => {
    if (dialog) dialog.scrollTop = 0;
  }, [dialog, step]);
}
