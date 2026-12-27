import { useEffect, useRef } from "react";

// Browser-level guards against losing typed input, kept as module-level state on
// purpose: the listeners have to outlive any single component and compose across
// several simultaneously-dirty forms, which per-component state cannot do.
//
// Two independent, ref-counted mechanisms:
//   - the native "Leave site?" prompt (refresh, tab close, external navigation);
//   - a Back-button trap, since inside an SPA the browser's Back never triggers
//     that native prompt.

const isBrowser = typeof window !== "undefined";

let beforeUnloadCount = 0;

function onBeforeUnload(event: BeforeUnloadEvent) {
  // NOTE: both lines are needed. preventDefault() is the modern contract;
  // returnValue is what older engines still read. The browser shows its own
  // wording either way — a custom message has been ignored for a decade.
  event.preventDefault();
  event.returnValue = "";
}

// Arms the native unload prompt. Returns the release function; the listener is
// attached on the first acquire and removed on the last release, so several
// dirty forms cannot detach each other's guard.
export function acquireBeforeUnload(): () => void {
  if (!isBrowser) return () => undefined;
  beforeUnloadCount += 1;
  if (beforeUnloadCount === 1) {
    window.addEventListener("beforeunload", onBeforeUnload);
  }
  let released = false;
  return () => {
    if (released) return;
    released = true;
    beforeUnloadCount -= 1;
    if (beforeUnloadCount === 0) {
      window.removeEventListener("beforeunload", onBeforeUnload);
    }
  };
}

// NOTE: #688. Whether some form holds input a reload would lose.
export function unsavedInput(): boolean {
  return beforeUnloadCount > 0;
}

const SENTINEL_KEY = "__unsavedBackGuard";

type BackBlocker = () => void;

// NOTE: `order` is the modal's OPEN order, not the order in which its dirty
// state happened to activate. Back must address the modal the user is looking
// at, which is the one opened last (docs/modals.md: stacking is open order, not
// nesting depth, because sibling modals stack too). Registration order gets this
// wrong whenever an outer modal turns dirty after an inner one already is: the
// outer would answer Back, and discarding it unmounts the inner form with the
// changes still in it.
// NOTE: `modal` is whether the blocker came with a modal's open order (a page form passes none), which
// is how a navigation the app did not start (a push click, #614) tells a dirty modal from a dirty page.
type BackBlockerEntry = { onBack: BackBlocker; order: number; modal: boolean };

const blockers: BackBlockerEntry[] = [];
let orderSeq = 0;

// A ticket for the ordering above. <Modal> takes one each time it opens.
export function nextBackOrder(): number {
  orderSeq += 1;
  return orderSeq;
}
let armed = false;
let listenerAttached = false;
// NOTE: whether this module has queued a cleanup traversal that has not landed
// yet. `history.back()` is asynchronous, so a disarm and a re-arm in the same
// tick (switching straight from one dirty modal to another) both complete before
// it is processed. A BOOLEAN, not a counter: there is at most one sentinel, so
// there must be at most one traversal in flight for it. See onPopState, disarm,
// and the gotcha in docs/unsaved-changes.md.
let cleanupPopPending = false;

function sentinelState(): unknown {
  const current =
    (window.history.state as Record<string, unknown> | null) ?? {};
  return { ...current, [SENTINEL_KEY]: true };
}

function hasSentinel(): boolean {
  const state = window.history.state as Record<string, unknown> | null;
  return !!state && state[SENTINEL_KEY] === true;
}

function onPopState() {
  if (cleanupPopPending) {
    cleanupPopPending = false;
    // Our own cleanup landing, not a user Back. If a blocker was registered
    // again while the traversal sat queued, the sentinel it needs is the one
    // this traversal just consumed, so put it back. Silently: the whole point
    // is that nobody pressed anything.
    if (armed && !hasSentinel()) window.history.pushState(sentinelState(), "");
    return;
  }
  if (blockers.length === 0) return;
  // Re-push immediately so the trap survives the user dismissing the prompt and
  // pressing Back again.
  window.history.pushState(sentinelState(), "");
  // The topmost guard answers: highest open order, ties going to whichever
  // registered last.
  let top = blockers[0];
  for (const entry of blockers) {
    if (top && entry.order >= top.order) top = entry;
  }
  top?.onBack();
}

function arm() {
  if (armed) return;
  armed = true;
  // NOTE: attached once and kept. See the counter above: a listener that comes
  // and goes cannot observe its own cleanup pop, which is what let a queued
  // traversal be read as a user Back after a re-arm.
  if (!listenerAttached) {
    listenerAttached = true;
    window.addEventListener("popstate", onPopState);
  }
  // A same-URL history entry: popping it leaves the router's location untouched,
  // so Back "closes the modal" instead of navigating the app. Skipped when one
  // is already in place: a cleanup pop queued in this same tick has not landed
  // yet, so its sentinel is still on the stack and pushing a second one here
  // would leave one behind once the traversal finally runs.
  if (!hasSentinel()) window.history.pushState(sentinelState(), "");
}

function disarm() {
  if (!armed) return;
  armed = false;
  // NOTE: one traversal per sentinel. A disarm -> arm -> disarm inside the
  // window would otherwise queue a second back() for a sentinel the first one
  // is already removing, and that second traversal pops a REAL history entry:
  // measured in Chrome, the app navigated itself off /admin. When it lands, the
  // pending traversal reads `armed` (false by then) and leaves the sentinel off.
  if (cleanupPopPending) return;
  if (hasSentinel()) {
    cleanupPopPending = true;
    window.history.back();
  }
}

// NOTE: #688. Lets go of the Back trap without taking its sentinel off the history: with a reload on
// its way, that traversal is a navigation of its own and cancels it.
export function dropBackGuard(): void {
  blockers.length = 0;
  armed = false;
}

// Registers a Back-button blocker and returns its remover. While at least one is
// registered, a single history sentinel is kept in place.
export function pushBackBlocker(
  onBack: BackBlocker,
  // Defaults to a fresh ticket, so a caller with no modal behind it (a page
  // form) keeps plain registration order.
  order?: number,
): () => void {
  if (!isBrowser) return () => undefined;
  const entry: BackBlockerEntry = {
    onBack,
    order: order ?? nextBackOrder(),
    modal: order !== undefined,
  };
  blockers.push(entry);
  arm();
  let removed = false;
  return () => {
    if (removed) return;
    removed = true;
    const index = blockers.lastIndexOf(entry);
    if (index >= 0) blockers.splice(index, 1);
    if (blockers.length === 0) disarm();
  };
}

// NOTE: #614. Whether a modal with unsaved changes is open. A navigation the person did not start from
// the page (a click on a Web Push, docs/web-push.md) has no modal close to go through, so it waits
// instead of unmounting the modal with the draft in it.
export function dirtyModalOpen(): boolean {
  return blockers.some((entry) => entry.modal);
}

export function useBeforeUnload(active: boolean) {
  useEffect(() => {
    if (!active) return;
    return acquireBeforeUnload();
  }, [active]);
}

export function useBackGuard(
  active: boolean,
  onBack: () => void,
  // The caller's place in the modal stack; see BackBlockerEntry.
  order?: number,
) {
  // The callback is read through a ref so re-arming never depends on its
  // identity: a new closure on every render would otherwise pop and re-push the
  // sentinel continuously.
  const onBackRef = useRef(onBack);
  onBackRef.current = onBack;
  useEffect(() => {
    if (!active) return;
    return pushBackBlocker(() => onBackRef.current(), order);
  }, [active, order]);
}
