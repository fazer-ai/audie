import { type RefObject, useCallback, useLayoutEffect, useRef } from "react";

// NOTE: #966. Radix gives the focus back only to a <Dialog.Trigger>. The app's dialogs are opened by
// a controller and have none, so the focus fell to the body when one closed. This keeps where the
// focus was when the dialog opened and puts it back when it closes (docs/modals.md, "Where the
// focus goes when it closes").
type Origin = {
  element: HTMLElement;
  // NOTE: its ancestors at that moment, nearest first: where it was, for when it is gone.
  ancestors: HTMLElement[];
  // NOTE: the origin of the dialog it was in, for when that dialog closed too.
  outer: Origin | null;
};
type Dialog = {
  content: RefObject<HTMLElement | null>;
  origin: Origin | null;
};

const DIALOG = "[data-app-modal]";
const CLOSED_DIALOG = `${DIALOG}[data-state=closed]`;
// NOTE: a list is usually read again only after the confirmation closed, so the row that opened it
// can go away right after it took the focus back.
const WATCH_MS = 5000;

const dialogs = new Set<Dialog>();

function ancestorsOf(element: HTMLElement): HTMLElement[] {
  const ancestors: HTMLElement[] = [];
  let at = element.parentElement;
  while (at && at !== document.body) {
    ancestors.push(at);
    at = at.parentElement;
  }
  return ancestors;
}

// NOTE: an item goes away with its menu, so the origin is the menu's trigger, which Radix names in
// the menu's `aria-labelledby`. A submenu's trigger is itself an item of the menu above it.
function outOfMenus(element: HTMLElement): HTMLElement {
  const menu = element.closest("[role=menu]");
  const id = menu?.getAttribute("aria-labelledby");
  const trigger = id ? document.getElementById(id) : null;
  if (!trigger || menu?.contains(trigger)) return element;
  return outOfMenus(trigger);
}

function focusLost(): boolean {
  const active = document.activeElement;
  return !active || active === document.body;
}

function currentOrigin(): Origin | null {
  const active = document.activeElement;
  if (focusLost() || !(active instanceof HTMLElement)) return null;
  const element = outOfMenus(active);
  const around = element.closest(DIALOG);
  const dialog = [...dialogs].find(({ content }) => content.current === around);
  return {
    element,
    ancestors: ancestorsOf(element),
    outer: (around && dialog?.origin) || null,
  };
}

const present = (element: HTMLElement) =>
  element.isConnected && !element.closest(CLOSED_DIALOG);

function focusOn(element: HTMLElement): boolean {
  if (!present(element)) return false;
  element.focus({ preventScroll: true });
  return document.activeElement === element;
}

// NOTE: the nearest ancestor still there, focusable only while it holds the focus, so Tab goes on
// from where the element was. One as wide as the page says nothing, and <main> stands for it.
function focusOnPlace(ancestors: HTMLElement[]): boolean {
  const main = document.getElementById("main-content");
  const nearest = ancestors.find(present);
  if (!nearest) return false;
  const place = main && nearest.contains(main) ? main : nearest;
  if (!place.hasAttribute("tabindex")) {
    place.tabIndex = -1;
    place.style.outline = "none";
    const release = () => {
      place.removeAttribute("tabindex");
      place.style.outline = "";
    };
    place.addEventListener("blur", release, { once: true });
  }
  return focusOn(place);
}

function watchForRemoval({ element, ancestors }: Origin): void {
  const observer = new MutationObserver(() => {
    if (element.isConnected) return;
    stop();
    if (focusLost()) focusOnPlace(ancestors);
  });
  const stop = () => {
    observer.disconnect();
    clearTimeout(timer);
  };
  const timer = setTimeout(stop, WATCH_MS);
  observer.observe(document.body, { childList: true, subtree: true });
}

function giveBack(origin: Origin | null): void {
  for (let at = origin; at; at = at.outer) {
    if (focusOn(at.element)) {
      watchForRemoval(at);
      return;
    }
    if (focusOnPlace(at.ancestors)) return;
  }
  document.getElementById("main-content")?.focus({ preventScroll: true });
}

export function useReturnFocus(
  isOpen: boolean,
  content: RefObject<HTMLElement | null>,
): () => void {
  const dialog = useRef<Dialog>({ content, origin: null });
  useLayoutEffect(() => {
    const self = dialog.current;
    dialogs.add(self);
    return () => {
      dialogs.delete(self);
    };
  }, []);
  // NOTE: a layout effect, before Radix moves the focus into the dialog. Reopened while it still
  // fades out, the focus is inside it, and the origin it already has is the right one.
  useLayoutEffect(() => {
    if (!isOpen || content.current?.contains(document.activeElement)) return;
    dialog.current.origin = currentOrigin();
  }, [isOpen, content]);
  return useCallback(() => {
    // NOTE: whatever took the focus meanwhile keeps it: a dialog that replaced this one, a page or
    // an action that moved it on purpose.
    if (focusLost()) giveBack(dialog.current.origin);
  }, []);
}
