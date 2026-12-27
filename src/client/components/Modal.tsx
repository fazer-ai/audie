import * as DialogPrimitive from "@radix-ui/react-dialog";
import { X } from "lucide-react";
import {
  type CSSProperties,
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { flushSync } from "react-dom";
import { useTranslation } from "react-i18next";
import { useBusyFocus } from "@/client/hooks/useBusyFocus";
import { useReturnFocus } from "@/client/hooks/useReturnFocus";
import {
  useShortWindowScroll,
  useStepFromTop,
  useTabIntoView,
} from "@/client/hooks/useShortWindowDialog";
import { usePageNavGuard } from "@/client/lib/pageNavGuard";
import {
  nextBackOrder,
  useBackGuard,
  useBeforeUnload,
} from "@/client/lib/unsavedGuard";
import { cn } from "@/client/lib/utils";
import { DiscardDialog } from "./DiscardDialog";
import { DOCS_LINK_ROW } from "./DocsLink";

// NOTE: every modal layer (overlay AND content) sits at the same --z-modal.
// Stacking is then decided by DOM order, and Radix portals each open dialog to
// the end of <body>, so DOM order IS open order: a modal opened later paints
// above every earlier one, its overlay included, and therefore dims them.
// Do NOT reintroduce a lower z-index for the overlay. It looks tidier ("the
// overlay sits just below the content it obscures") but it breaks sibling
// modals: two modals rendered next to each other by the same page both land on
// the same level, so the second one's overlay ends up below the first one's
// content and cannot dim it. DOM order gets sibling AND nested stacking right
// with no bookkeeping at all.

// NOTE: Wrap both branches in tuples to stop TS from distributing over union
// payload types. Without it, `T = Instance | null` collapses to a function
// union whose parameter becomes `Instance & null` (i.e. `never`) and no call
// typechecks.
// biome-ignore lint/suspicious/noConfusingVoidType: `void` is the sentinel for "no payload" and matches the generic default on useModalController; it is only ever used inside this type-level distribution check.
type OpenFn<T> = [T] extends [void]
  ? () => void
  : [T] extends [undefined]
    ? () => void
    : (payload: T) => void;

export type ModalController<T = void> = {
  isOpen: boolean;
  payload: T | undefined;
  open: OpenFn<T>;
  close: () => void;
};

const ModalControllerContext = createContext<ModalController<unknown> | null>(
  null,
);

// NOTE: Controller API — state lifted from the modal wrapper into a hook the
// parent owns. Payload is retained across `close()` so Radix can play its exit
// animation with the last-opened data still rendered; it's only overwritten
// on the next `open()`. Do NOT unmount the <Modal> via `{flag && <Modal/>}` —
// the Radix Dialog.Root must stay alive through the exit animation or it is
// skipped entirely.
export function useModalController<T = void>(opts?: {
  onOpen?: (payload: T | undefined) => void;
  onClose?: () => void;
}): ModalController<T> {
  const [isOpen, setIsOpen] = useState(false);
  const [payload, setPayload] = useState<T | undefined>(undefined);
  const onOpenRef = useRef(opts?.onOpen);
  const onCloseRef = useRef(opts?.onClose);
  onOpenRef.current = opts?.onOpen;
  onCloseRef.current = opts?.onClose;

  const open = useCallback((nextPayload?: T) => {
    setPayload(nextPayload);
    setIsOpen(true);
    onOpenRef.current?.(nextPayload);
  }, []);

  const close = useCallback(() => {
    setIsOpen(false);
    onCloseRef.current?.();
  }, []);

  return useMemo(
    () =>
      ({
        isOpen,
        payload,
        open: open as OpenFn<T>,
        close,
      }) satisfies ModalController<T>,
    [isOpen, payload, open, close],
  );
}

export function useModal<T = void>(): ModalController<T> {
  const ctx = useContext(ModalControllerContext);
  if (!ctx) {
    throw new Error(
      "useModal must be used inside a <Modal modal={...}> subtree.",
    );
  }
  return ctx as unknown as ModalController<T>;
}

// NOTE: Convenience for the common "init state when the modal opens" pattern.
// Fires `effect` each time the passed controller's `isOpen` transitions from
// false to true, and runs the optional cleanup when it transitions back to
// false. Takes the controller directly (not the boolean) because this hook
// is typically called in the wrapper component *before* `<Modal>` mounts its
// `ModalControllerContext.Provider`, so it cannot read the controller from
// context the way `useModal` does. The effect closure is refreshed on every
// render, so it always sees the latest props and state without re-firing
// mid-open (which would clobber user edits on an unrelated prop change). For
// behavior that must react to changes while the modal is open, use
// `useEffect` directly.
export function useOnModalOpen(
  modal: Pick<ModalController<unknown>, "isOpen">,
  // biome-ignore lint/suspicious/noConfusingVoidType: matches React's EffectCallback shape — `void` means "caller ignores any non-cleanup return", and `(() => void)` is the optional cleanup.
  effect: () => void | (() => void),
) {
  const { isOpen } = modal;
  const effectRef = useRef(effect);
  effectRef.current = effect;
  useEffect(() => {
    if (!isOpen) return;
    return effectRef.current();
  }, [isOpen]);
}

// NOTE: lets a modal BODY report that it holds unsaved changes. Each <Modal>
// provides its own context; the aggregate of every reporter is OR-ed with the
// `unsavedChanges` prop.
type ModalDirtyContextValue = {
  report: (id: string, dirty: boolean) => void;
  requestClose: () => void;
};

const ModalDirtyContext = createContext<ModalDirtyContextValue | null>(null);

// The guarded close, for anything inside a modal that offers the user a way out
// (a Cancel button, a "back to list" link). `modal.close()` skips the unsaved
// check on purpose: that one is for a save that succeeded. Anything the USER
// clicks to leave has to go through here, or it silently drops their input.
// The `footer` prop takes the same function as an argument, since it is rendered
// outside this provider by the component that owns the modal.
export function useRequestClose(): () => void {
  const ctx = useContext(ModalDirtyContext);
  if (!ctx) {
    throw new Error(
      "useRequestClose must be used inside a <Modal modal={...}> subtree.",
    );
  }
  return ctx.requestClose;
}

// Report unsaved changes from inside a modal body (or any descendant). While
// `isDirty` is true, the enclosing <Modal> answers a user-driven close with a
// "discard changes?" confirmation and arms the browser guards.
//
// Outside any <Modal> — an inline page form — it still arms the native unload
// prompt, which covers refresh, tab close and navigation to an external URL. It
// does NOT cover in-app <Link> navigation; see docs/unsaved-changes.md.
//
// Two ways in on purpose: the `unsavedChanges` prop when the form state lives in
// the component that RENDERS the modal (outside its subtree, where this hook
// would read null), this hook when the form is a child rendered as the body.
export function useUnsavedChanges(isDirty: boolean) {
  const ctx = useContext(ModalDirtyContext);
  const id = useId();
  useEffect(() => {
    ctx?.report(id, isDirty);
  }, [ctx, id, isDirty]);
  // Clear this reporter's bit when the body unmounts, or a closed modal would
  // stay "dirty" forever.
  useEffect(() => () => ctx?.report(id, false), [ctx, id]);
  useBeforeUnload(!ctx && isDirty);
  // NOTE: outside a modal, also guard in-app links and Back (NavGuardProvider).
  usePageNavGuard(!ctx && isDirty);
}

interface ModalProps {
  // NOTE: optional. A modal whose entire body is its `description` (see
  // <ConfirmDialog>) passes none, and the body wrapper is then skipped so it does
  // not leave a padded empty block above the footer.
  children?: ReactNode;
  // biome-ignore lint/suspicious/noExplicitAny: Modal only reads isOpen/close; accept any controller variant so ModalController<T> for any T can pass through without unsafe casts at every call site.
  modal: ModalController<any>;
  title?: string;
  // NOTE: #798, a small control on the title's line, before the X: the dialog's guide (DocsLink, in
  // its compact form). Shown only with a `title`, since it lives in the title's header.
  headerAction?: ReactNode;
  description?: string;
  // NOTE: a function receives the guarded close, which is what a Cancel button
  // needs: `modal.close()` from here would bypass the unsaved-changes check that
  // Esc, the X and Back all go through.
  footer?: ReactNode | ((api: { requestClose: () => void }) => ReactNode);
  size?: "sm" | "md" | "lg" | "xl";
  className?: string;
  // NOTE: accessible name for the dialog when `title` is not rendered.
  // Assistive tech otherwise sees an unnamed dialog.
  ariaLabel?: string;
  // NOTE: when false, clicks outside the content do not close the modal.
  // Escape key still works. Use for flows where accidental dismiss is costly
  // (e.g. pricing/checkout modals).
  closeOnOutsideClick?: boolean;
  // NOTE: while true, every dismissal path is closed AND the header's X is
  // disabled. Use it for the "an action is running, do not dismiss this yet"
  // state: silencing the paths without disabling the button leaves a control
  // that looks actionable, takes focus, and does nothing when pressed.
  closeDisabled?: boolean;
  // NOTE: intercept user-driven close requests (Esc, outside click, X button)
  // to show a confirmation before closing. Called instead of `modal.close()`;
  // the handler is responsible for eventually calling `modal.close()` itself
  // (or not). Programmatic `modal.close()` calls from the parent are
  // unaffected.
  onCloseRequest?: () => void;
  // NOTE: while true, a user-driven close (Esc, outside click, X, Back) opens a
  // "discard changes?" confirmation instead of closing, and the browser guards
  // are armed. Pass the form's dirty flag. OR-ed with any `useUnsavedChanges`
  // reporter in the body, and it takes precedence over `onCloseRequest`.
  unsavedChanges?: boolean;
  // NOTE: #987, the step on screen of a dialog that has more than one. When it changes on a window
  // so short that the dialog itself scrolls, the new step starts at its top.
  step?: string;
}

const sizeClasses = {
  sm: "max-w-sm",
  md: "max-w-md",
  lg: "max-w-2xl",
  xl: "max-w-5xl",
};

// NOTE: the layout height with its fraction (the computed `height` is the
// border-box one, Tailwind's preflight sets `box-sizing: border-box`), since
// offsetHeight rounds to a whole pixel and a slide that started or ended on the
// rounded value moved the bottom edge by a fraction against its direction.
// Falls back to offsetHeight where there is no layout (happy-dom).
function layoutHeight(node: HTMLElement): number {
  const height = Number.parseFloat(getComputedStyle(node).height);
  return Number.isFinite(height) ? height : node.offsetHeight;
}

// NOTE: the computed `top`, which is where the box is painted in the middle of
// a transition too; offsetTop is rounded to a whole pixel and would move the
// box by a fraction when written back. Falls back to offsetTop where there is
// no layout (happy-dom).
function layoutTop(node: HTMLElement): number {
  const top = Number.parseFloat(getComputedStyle(node).top);
  return Number.isFinite(top) ? top : node.offsetTop;
}

// NOTE: every comparison of positions in the slide is on fractional geometry (the
// computed `top` and `height`, which are layout values, so the entry zoom
// does not count either) with this tolerance. offsetTop and offsetHeight
// round to whole pixels: at a 900px viewport an unchanged 865px dialog is
// centered at 17.5px, offsetTop read 18, `18 + 865` read as cut at the
// bottom edge, and a slide that moved nothing started, settled on its 400ms
// timer and started again for as long as the dialog was open (every frame
// under reduced motion).
const SUBPIXEL = 0.5;

export function Modal({
  children,
  modal,
  title,
  headerAction,
  description,
  footer,
  size = "md",
  className,
  ariaLabel,
  closeOnOutsideClick = true,
  closeDisabled,
  onCloseRequest,
  unsavedChanges = false,
  step,
}: ModalProps) {
  const { t } = useTranslation();
  const { isOpen } = modal;

  // Aggregate the dirty signals: the prop, OR-ed with every reporter inside the
  // body. A Set keyed by the reporter's id, so two dirty children cannot clear
  // each other's bit.
  const dirtyIds = useRef<Set<string>>(new Set());
  const [hasDirty, setHasDirty] = useState(false);
  // NOTE: read through a ref so the context value stays stable; `requestClose`
  // itself is defined further down, after the state it closes over.
  const requestCloseRef = useRef<() => void>(() => undefined);
  const report = useCallback((id: string, dirty: boolean) => {
    const ids = dirtyIds.current;
    if (dirty === ids.has(id)) return;
    if (dirty) ids.add(id);
    else ids.delete(id);
    setHasDirty(ids.size > 0);
  }, []);
  const dirtyCtx = useMemo(
    () => ({ report, requestClose: () => requestCloseRef.current() }),
    [report],
  );
  // NOTE: gated on isOpen because the controller retains its payload across
  // close() for the exit animation, so a body can still compute isDirty === true
  // for a frame after closing. Without the gate that re-arms the prompt and can
  // flash a stray confirmation.
  const guardActive = isOpen && (unsavedChanges || hasDirty);

  const [discardOpen, setDiscardOpen] = useState(false);
  const guardActiveRef = useRef(guardActive);
  guardActiveRef.current = guardActive;
  const closeRef = useRef(modal.close);
  closeRef.current = modal.close;
  const onCloseRequestRef = useRef(onCloseRequest);
  onCloseRequestRef.current = onCloseRequest;

  // The single funnel for every user-driven close. Esc, the X button and the
  // outside click all reach Radix's onOpenChange(false); Back reaches it through
  // useBackGuard. A programmatic modal.close() from the parent (after a
  // successful save) bypasses this by design.
  const requestClose = useCallback(() => {
    if (guardActiveRef.current) {
      setDiscardOpen(true);
      return;
    }
    (onCloseRequestRef.current ?? closeRef.current)();
  }, []);
  requestCloseRef.current = requestClose;

  // A programmatic close while the confirmation is up leaves it orphaned.
  useEffect(() => {
    if (!isOpen) setDiscardOpen(false);
  }, [isOpen]);

  // NOTE: taken during the render that OPENS the modal, not from an effect. The
  // guard below reads this value while RENDERING, so an effect would assign it
  // after the blocker had already registered, and a ref assignment does not
  // re-render to correct it: a modal opening already dirty would keep the ticket
  // it had (0 on a first open) and rank under a modal that opened earlier, which
  // is the ordering bug this ticket exists to prevent. React re-renders on a
  // state update made during render before committing, so the guard sees it.
  const [openOrder, setOpenOrder] = useState(0);
  const [wasOpen, setWasOpen] = useState(false);
  // NOTE: one per opening, so the baseline below is taken again after the
  // commit of every opening, even one whose pin did not change.
  const [openGeneration, setOpenGeneration] = useState(0);
  if (isOpen !== wasOpen) {
    setWasOpen(isOpen);
    if (isOpen) {
      setOpenOrder(nextBackOrder());
      setOpenGeneration((generation) => generation + 1);
    }
  }

  useBeforeUnload(guardActive);
  useBackGuard(guardActive, requestClose, openOrder);

  // NOTE: `false`/`null` are what a caller's `{cond && <X/>}` collapses to, so
  // they count as "no body" alongside an omitted prop.
  const hasBody =
    children !== undefined && children !== null && children !== false;
  // NOTE: held in state, not a ref: the portal mounts the content a commit after the open.
  const [titleEl, titleRef] = useState<HTMLHeadingElement | null>(null);
  const [descriptionEl, descriptionRef] = useState<HTMLParagraphElement | null>(
    null,
  );
  useKeyboardScroll(titleEl, title);
  useKeyboardScroll(descriptionEl, description);
  const [bodyEl, setBodyEl] = useState<HTMLDivElement | null>(null);
  const contentRef = useRef<HTMLDivElement>(null);
  const returnFocus = useReturnFocus(isOpen, contentRef);
  // NOTE: since @radix-ui/react-dialog 1.1.17, `onPointerDownOutside` is
  // dispatched deferred, on `click`, i.e. after `pointerup`. Radix therefore
  // already refuses to dismiss on a press that never completes as a click,
  // which is the drag-out case (select text inside the modal, release outside)
  // this component used to hand-roll a pointerdown/pointerup latch for. That
  // latch is not just redundant now, it is broken by the deferral: armed after
  // the `pointerup` it was meant to gate, it always lagged one gesture behind
  // and the first click on the backdrop did nothing.
  // What the deferral does NOT cover is the reverse drag: press on the overlay,
  // release inside the content. `click` still fires on the common ancestor and
  // Radix dismisses. So record where the release landed and veto the dismissal
  // in that case. A veto rather than a latch: if this listener never runs, the
  // modal still closes normally instead of never closing.
  const releasedInsideRef = useRef(false);
  const tabIntoView = useTabIntoView();

  // NOTE: a centered modal sits on its own height (`translate -50%`), so a body
  // that changes height while open (an answer landing over its loading state, an
  // error in its place) moved the top edge by half the difference in one frame,
  // which reads as the dialog jumping. The dialog is placed through
  // `--modal-top`, centered on the height in `anchorHeight` (first measured when
  // the content node mounts, in the commit, before paint), and what happens to a
  // later change of height depends on whether the person has touched it yet
  // (see docs/modals.md, "A modal that changes height while open"):
  // - Until a `pointerdown` or `keydown` lands inside the content, every change
  //   SLIDES to the new center: both edges move together over 260ms and no
  //   frame is painted at the new height first.
  // - After that, the top edge stays where it is and the change happens at the
  //   bottom edge, so nothing moves under the cursor or the caret; except when
  //   the dialog reaches the bottom edge with room above it, which slides it to
  //   the center the same way, since a cut dialog is worse than one that moves.
  // A change of viewport size re-centers at once, without the slide: the pin is
  // a height in pixels against a `50dvh` that moved (measured downstream: a
  // dialog opened at 900px and resized to 1100px sat 116px from the top and 16px
  // from the bottom). Ported from another fazer.ai app, then reworked because a
  // pinned top left a dialog whose body shrank far off center.
  const [anchorHeight, setAnchorHeight] = useState<number | null>(null);
  const [contentNode, setContentNode] = useState<HTMLDivElement | null>(null);
  const anchorContent = useCallback((node: HTMLDivElement | null) => {
    contentRef.current = node;
    setContentNode(node);
    setAnchorHeight(node ? layoutHeight(node) : null);
  }, []);
  const anchored = anchorHeight !== null;

  // NOTE: #965. Stacking is open order, read from the DOM (docs/modals.md). Since
  // @radix-ui/react-portal 1.3 the portal is in its first render, and React
  // inserts a child before its parent: a parent and a child opened in the same
  // commit reached <body> child first, and the parent covered the child that
  // held the focus. So a dialog opens only after the layout effect of its own
  // mount, still before the paint: a child mounts with its parent's body, and
  // by then the parent is in <body>.
  const [mounted, setMounted] = useState(false);
  useLayoutEffect(() => setMounted(true), []);

  useLayoutEffect(() => {
    const node = contentRef.current;
    if (anchorHeight === null && node) setAnchorHeight(layoutHeight(node));
  }, [anchorHeight]);

  // NOTE: a reopen that catches the panel still fading out gets the same node
  // back (Radix keeps it mounted through the exit animation), with the pin of
  // the last opening and, if it closed in the middle of a slide, frozen inline
  // values. Every opening starts centered on its own height, so a retained
  // node starts fresh whatever state it closed in: the inline values come off
  // and the pin is dropped, and the renders that follow (before paint) center
  // it and measure the new pin. Keyed on "retained", not on "frozen": a panel
  // closed while idle is not frozen, and one that a touch had pinned off
  // center came back there, with a baseline that matched it, so no report
  // ever corrected it (found downstream on a port of fullstack#416).
  useLayoutEffect(() => {
    const node = contentNode;
    if (!isOpen || !node || node.dataset.modalRetained === undefined) return;
    delete node.dataset.modalRetained;
    node.style.transition = "none";
    node.style.height = "";
    node.style.top = "";
    node.style.maxHeight = "";
    node.style.overflow = "";
    setAnchorHeight(null);
    void node.offsetTop;
    node.style.transition = "";
  }, [isOpen, contentNode]);

  // NOTE: the geometry a change of height is compared against and a slide
  // starts from: the height and top of the frame painted before the change.
  // It is never carried in a variable next to the pin: it is read from the
  // node, and only after the commit that set the pin (this layout effect runs
  // after every commit that changes the pin or opens the dialog, and the
  // handlers below read it again right after their own flushSync). Every bug
  // from review round 2 to 4 of fullstack#416 was a height kept in the observer's
  // closure and read at a moment React or the DOM had not caught up with:
  // round 4 measured a reopened panel before its dropped pin had committed,
  // got the old capped height, and slid it from there off center.
  const baselineRef = useRef<{
    height: number;
    top: number;
    generation: number;
  } | null>(null);
  useLayoutEffect(() => {
    const node = contentNode;
    if (!isOpen || !node || anchorHeight === null) return;
    baselineRef.current = {
      height: layoutHeight(node),
      top: layoutTop(node),
      generation: openGeneration,
    };
  }, [isOpen, anchorHeight, openGeneration, contentNode]);

  // NOTE: a layout effect, so the observer is attached before the first frame
  // is painted, and the height it starts from is the one the top was centered
  // on, not whatever the first report sees.
  // Four invariants hold on every path below, and each was broken once:
  // - Nothing moves under a pointer that is pressed inside the dialog, or under
  //   the caret once the person typed in it. A slide running when the person
  //   presses or types is frozen where it is painted, and the bottom-edge slide
  //   waits for the pointer to come up.
  // - Measuring changes nothing the person can see: the natural height is only
  //   measured when the height changed or the dialog is cut, and every scrolled
  //   element inside keeps its scroll position across the measurement (lifting
  //   `max-height` grows the scroll area and clamps its scrollTop to 0).
  // - Every report is checked for a dialog cut at the bottom edge, the first one
  //   included: once capped, more growth does not change its size and nothing
  //   would report it again.
  // - Nothing painted moves between the last frame of a slide and the unmount:
  //   a close in the middle of a slide (or of a held box) freezes it where it is
  //   painted, since Radix keeps the panel on screen through its exit animation
  //   and clearing the inline values there snapped it back to the old pin and
  //   to its natural height while it faded out.
  // Every state and event is in the table in docs/modals.md ("The states of a
  // slide"); a change here is checked against every cell of it.
  useLayoutEffect(() => {
    const node = contentNode;
    if (!isOpen || !node) return;
    const remPx = () =>
      Number.parseFloat(getComputedStyle(document.documentElement).fontSize) ||
      16;
    const center = (height: number) =>
      `max(1rem, calc(50dvh - ${height / 2}px))`;
    const reducedMotion = () =>
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    // NOTE: the height `dvh` resolves to, which is what the pin's
    // `max(1rem, calc(50dvh - h/2))` and the max-height are computed against.
    // Read from a fixed element 100dvh tall rather than from innerHeight: a
    // decision that compares where CSS put the dialog with a center computed
    // from another viewport height disagrees with itself whenever the two
    // differ by half a pixel, and a check that keeps finding the dialog off
    // center keeps starting slides that move nothing.
    const viewport = document.createElement("div");
    viewport.setAttribute("aria-hidden", "true");
    viewport.style.cssText =
      "position:fixed;top:0;left:0;width:0;height:100dvh;visibility:hidden;pointer-events:none";
    document.body.appendChild(viewport);
    const viewportHeight = () => {
      const height = viewport.getBoundingClientRect().height;
      return height > 0 ? height : window.innerHeight;
    };
    // NOTE: read from the node, after a commit or in the observer's callback
    // (after layout): what the frame about to be painted shows.
    const sample = () => {
      baselineRef.current = {
        height: layoutHeight(node),
        top: layoutTop(node),
        generation: baselineRef.current?.generation ?? 0,
      };
    };
    let interacted = false;
    let pressed = false;
    let deferred = false;
    // A slide frozen by a press, held at its height until the pointer is up.
    let held = false;
    let slide: {
      to: number;
      timer: ReturnType<typeof setTimeout>;
      onEnd: (e: TransitionEvent) => void;
    } | null = null;
    let frame = 0;
    // The frame after a pointerup, a pointercancel or a keystroke, when a held
    // box lets its height go or a deferred check runs.
    let liftFrame = 0;
    let observer: ResizeObserver | null = null;

    const clearInline = () => {
      node.style.transition = "";
      node.style.height = "";
      node.style.top = "";
      node.style.maxHeight = "";
      node.style.overflow = "";
    };
    // NOTE: observing again delivers the size the node has at that moment, so a
    // change made while it was unobserved is picked up then. It is never done
    // from inside the observer's own callback: an observation added there is not
    // deeper than the one being delivered, so the browser skips it and reports
    // "ResizeObserver loop completed with undelivered notifications".
    const observeAgain = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => observer?.observe(node));
    };
    // NOTE: where a running slide was last painted. Each frame of it reads its
    // value in requestAnimationFrame (after the frame's animations are updated)
    // and takes it as painted only when a message posted from there arrives,
    // which is after that frame's paint. A press is frozen at the painted
    // value, not at the computed one of the moment: Chromium can deliver a
    // pointerdown after the next frame's animations were updated and before it
    // is painted, and the computed value is then one frame ahead of what the
    // person pressed on (measured: pressed at 162.4px, frozen at 153.8px).
    let lastPainted = { top: 0, height: 0 };
    let pending: { top: number; height: number } | null = null;
    let slideFrame = 0;
    const painting =
      typeof MessageChannel === "undefined" ? null : new MessageChannel();
    if (painting) {
      painting.port1.onmessage = () => {
        if (slide && pending) lastPainted = pending;
        pending = null;
      };
    }
    const trackSlide = () => {
      if (!slide) return;
      pending = { top: layoutTop(node), height: layoutHeight(node) };
      if (painting) painting.port2.postMessage(0);
      else lastPainted = pending;
      slideFrame = requestAnimationFrame(trackSlide);
    };
    const stopSlide = () => {
      if (!slide) return;
      cancelAnimationFrame(slideFrame);
      clearTimeout(slide.timer);
      node.removeEventListener("transitionend", slide.onEnd);
      slide = null;
    };
    const settle = () => {
      if (!slide) return;
      const { to } = slide;
      stopSlide();
      // NOTE: committed synchronously, so `--modal-top` already holds the new
      // center when the inline values come off and no frame sits in between.
      flushSync(() => setAnchorHeight(to));
      // NOTE: before the inline values come off: what is painted is the slide's
      // end, and a body that changed during the slide is a change from there,
      // seen when it is observed again.
      sample();
      clearInline();
      observer?.observe(node);
    };
    // Drops a slide or a held box without settling it, for a resize or a close.
    const cancel = () => {
      const unobserved = slide !== null || held;
      stopSlide();
      held = false;
      clearInline();
      return unobserved;
    };
    // NOTE: the pin is a height the top is centered on, so the height whose
    // center is the painted top keeps the box where it is.
    const pinTopAt = (top: number) => {
      flushSync(() => setAnchorHeight(Math.max(0, viewportHeight() - 2 * top)));
    };
    // Stops a running slide where it is painted now: top and height are read
    // mid-transition and written back with no transition, and the pin moves to
    // that top. The height stays inline while the pointer is down, since letting
    // it go changes the bottom edge, where a footer button may be under it.
    const freeze = () => {
      if (!slide) return;
      stopSlide();
      const { top, height } = lastPainted;
      node.style.transition = "none";
      node.style.top = `${top}px`;
      node.style.height = `${height}px`;
      void node.offsetTop;
      pinTopAt(top);
      node.style.top = "";
      sample();
      held = true;
      // NOTE: a keystroke lets the height go on the next frame, for the reason
      // given in `afterTheGesture`: the Escape that closes the dialog is one.
      if (!pressed) afterTheGesture();
    };
    const release = () => {
      if (!held) return;
      held = false;
      clearInline();
      observer?.observe(node);
    };
    // Every scrolled element inside the dialog, the dialog included, with where
    // it is scrolled to.
    const scrollPositions = () => {
      const scrolled: [Element, number, number][] = [];
      for (const element of [node, ...node.querySelectorAll("*")]) {
        if (element.scrollTop !== 0 || element.scrollLeft !== 0) {
          scrolled.push([element, element.scrollTop, element.scrollLeft]);
        }
      }
      return scrolled;
    };
    const naturalHeight = () => {
      const scrolled = scrollPositions();
      node.style.maxHeight = "none";
      const natural = layoutHeight(node);
      node.style.maxHeight = "";
      for (const [element, top, left] of scrolled) {
        element.scrollTop = top;
        element.scrollLeft = left;
      }
      return natural;
    };
    // Moves the dialog from where it was painted to the center of `to`. Runs
    // with the node unobserved, inside the observer's callback (after layout,
    // before paint) or on a pointerup, so the frame about to be painted is the
    // starting one.
    const moveToCenter = (from: number, to: number) => {
      if (reducedMotion()) {
        // NOTE: the global reduced-motion rule (public/index.css) shortens every
        // transition to 0.01ms instead of removing it, and `transition-property`
        // defaults to `all`, so `top` would still start one: a frame painted at
        // the old top. No transition while the new center is applied, and the
        // style is computed before it comes back.
        node.style.transition = "none";
        flushSync(() => setAnchorHeight(to));
        void node.offsetTop;
        node.style.transition = "";
        sample();
        observeAgain();
        return;
      }
      const fromTop = layoutTop(node);
      node.style.overflow = "hidden";
      node.style.maxHeight = "none";
      node.style.transition = "none";
      node.style.height = `${from}px`;
      node.style.top = `${fromTop}px`;
      void node.offsetHeight;
      const easing = "260ms cubic-bezier(0.2, 0, 0, 1)";
      node.style.transition = `top ${easing}, height ${easing}`;
      node.style.height = `${to}px`;
      node.style.top = center(to);
      // NOTE: a slide at the same height has no `height` transition to end.
      const last = Math.abs(to - from) < SUBPIXEL ? "top" : "height";
      const onEnd = (e: TransitionEvent) => {
        if (e.target === node && e.propertyName === last) settle();
      };
      node.addEventListener("transitionend", onEnd);
      // NOTE: a transition that never ends (a hidden tab, an engine that skips
      // a zero-length one) must not leave the inline values in place.
      slide = { to, onEnd, timer: setTimeout(settle, 400) };
      lastPainted = { top: fromTop, height: from };
      slideFrame = requestAnimationFrame(trackSlide);
    };
    const check = () => {
      const base = baselineRef.current;
      if (slide || held || !base) return;
      const edge = remPx();
      const viewHeight = viewportHeight();
      const current = layoutHeight(node);
      const top = layoutTop(node);
      const cutAtTheBottom =
        top > edge + SUBPIXEL && top + current >= viewHeight - edge - SUBPIXEL;
      // NOTE: an untouched dialog is centered on the height it has, so where
      // it is painted is checked against that, not only its height against
      // the baseline's. A baseline can be read after the pin and disagree with
      // it: a body that changes height in its own mount effect commits after
      // the pin was measured and before the baseline is read, the baseline
      // then matched the new height, and the dialog stayed centered on the
      // height it had for one render (found downstream on a port of #416).
      // Every baseline is followed by a report (the first one after opening,
      // or the one that observing again delivers), so this is where a pin
      // that disagrees with the height is caught.
      const offCenter =
        !interacted &&
        Math.abs(top - Math.max(edge, (viewHeight - current) / 2)) >= SUBPIXEL;
      // NOTE: a report of a change of width only.
      if (
        Math.abs(current - base.height) < SUBPIXEL &&
        !cutAtTheBottom &&
        !offCenter
      ) {
        return;
      }
      if (interacted && !cutAtTheBottom) {
        sample();
        return;
      }
      if (interacted && pressed) {
        sample();
        deferred = true;
        return;
      }
      const to = Math.min(naturalHeight(), viewHeight - 2 * edge);
      // NOTE: a slide whose end is where the dialog is painted moves nothing,
      // and is never started: the same height at the same top. A cut dialog at
      // the same height still moves, since its top is what is off.
      const targetTop = Math.max(edge, (viewHeight - to) / 2);
      if (
        Math.abs(to - base.height) < SUBPIXEL &&
        Math.abs(targetTop - top) < SUBPIXEL
      ) {
        sample();
        return;
      }
      observer?.unobserve(node);
      moveToCenter(base.height, to);
    };
    observer =
      typeof ResizeObserver === "undefined" ? null : new ResizeObserver(check);
    observer?.observe(node);

    const touched = (e: Event) => {
      if (!(e.target instanceof Node && node.contains(e.target))) return;
      interacted = true;
      if (e.type === "pointerdown") pressed = true;
      freeze();
    };
    // NOTE: on the next frame, not in the pointerup or keydown itself: the
    // `click` that follows the pointerup, and the close it or an Escape makes
    // (committed in a microtask), come before it, and a close must still find
    // the box held to keep it where it is through the exit animation. A new
    // press in between keeps it held.
    const afterTheGesture = () => {
      cancelAnimationFrame(liftFrame);
      liftFrame = requestAnimationFrame(() => {
        if (pressed) return;
        if (held) {
          release();
          return;
        }
        if (deferred) {
          deferred = false;
          check();
        }
      });
    };
    const lifted = () => {
      if (!pressed) return;
      pressed = false;
      afterTheGesture();
    };
    document.addEventListener("pointerdown", touched, true);
    document.addEventListener("keydown", touched, true);
    document.addEventListener("pointerup", lifted, true);
    document.addEventListener("pointercancel", lifted, true);
    // NOTE: synchronous, so the observer's next report already sees the dialog
    // centered on its own height and does not read the re-centering as a
    // change of height to slide. Without a transition, for the reason given
    // in moveToCenter.
    const reanchor = () => {
      const unobserved = cancel();
      node.style.transition = "none";
      flushSync(() => setAnchorHeight(null));
      node.style.transition = "";
      sample();
      if (unobserved) observer?.observe(node);
    };
    window.addEventListener("resize", reanchor);
    // Leaves a sliding or held box where it is painted, for the exit animation.
    const freezeForExit = () => {
      if (!slide && !held) return;
      const sliding = slide !== null;
      stopSlide();
      held = false;
      const { top, height } = sliding
        ? lastPainted
        : { top: layoutTop(node), height: layoutHeight(node) };
      node.style.transition = "none";
      node.style.maxHeight = "none";
      node.style.overflow = "hidden";
      node.style.top = `${top}px`;
      node.style.height = `${height}px`;
    };
    return () => {
      viewport.remove();
      freezeForExit();
      // NOTE: whatever it closed in; read by the reset above if it reopens.
      node.dataset.modalRetained = "";
      cancelAnimationFrame(frame);
      cancelAnimationFrame(liftFrame);
      painting?.port1.close();
      observer?.disconnect();
      document.removeEventListener("pointerdown", touched, true);
      document.removeEventListener("keydown", touched, true);
      document.removeEventListener("pointerup", lifted, true);
      document.removeEventListener("pointercancel", lifted, true);
      window.removeEventListener("resize", reanchor);
    };
  }, [isOpen, contentNode]);

  // NOTE: after the effect above, so on a resize the dialog is already centered again.
  const regionsRef = useRef<(HTMLElement | null)[]>([]);
  regionsRef.current = [titleEl, descriptionEl, bodyEl];
  useShortWindowScroll(isOpen ? contentNode : null, regionsRef);
  useStepFromTop(contentNode, step);
  useBusyFocus(contentNode);

  useEffect(() => {
    if (!isOpen) return;
    const handlePointerUp = (e: PointerEvent) => {
      const target = e.target as Node | null;
      releasedInsideRef.current =
        !!target && !!contentRef.current?.contains(target);
    };
    document.addEventListener("pointerup", handlePointerUp, true);
    return () => {
      document.removeEventListener("pointerup", handlePointerUp, true);
      releasedInsideRef.current = false;
    };
  }, [isOpen]);

  return (
    <ModalControllerContext.Provider value={modal}>
      <DialogPrimitive.Root
        open={isOpen && mounted}
        onOpenChange={(open) => {
          if (!open && !closeDisabled) requestClose();
        }}
      >
        <DialogPrimitive.Portal>
          <DialogPrimitive.Overlay
            className={cn(
              "data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 bg-overlay data-[state=closed]:animate-out data-[state=open]:animate-in fixed inset-0 z-(--z-modal)",
            )}
          />
          <DialogPrimitive.Content
            ref={anchorContent}
            // NOTE: read by reportSuggestion.ts (#551): no report suggestion while a modal is open.
            data-app-modal=""
            onCloseAutoFocus={returnFocus}
            onPointerDownOutside={(e) => {
              if (!closeOnOutsideClick || releasedInsideRef.current) {
                e.preventDefault();
              }
            }}
            {...tabIntoView}
            // NOTE: Radix Dialog warns in dev when Content has no Description
            // child, and `aria-describedby={undefined}` is its documented way to
            // acknowledge the absence. It is an OVERRIDE, not a default: Radix
            // spreads the caller's props over its own computed aria-describedby,
            // so leaving the key in place while `description` renders a real
            // <Dialog.Description> strips the link and the dialog announces its
            // title alone. Hence the key is omitted entirely in that case:
            // spreading `{}` leaves Radix's own value standing.
            {...(description ? {} : { "aria-describedby": undefined })}
            // NOTE: when `title` renders a <DialogPrimitive.Title>, Radix wires
            // `aria-labelledby` from it automatically. When no title is
            // provided, `ariaLabel` gives the dialog an accessible name.
            aria-label={!title && ariaLabel ? ariaLabel : undefined}
            // NOTE: `origin-top` so the entry zoom does not move the top edge
            // the first frame was centered at.
            className={cn(
              "data-[state=closed]:fade-out-0 data-[state=closed]:zoom-out-95 data-[state=open]:fade-in-0 data-[state=open]:zoom-in-95 border-border bg-bg-secondary data-[state=closed]:animate-out data-[state=open]:animate-in fixed left-1/2 z-(--z-modal) flex w-[calc(100vw-2rem)] origin-top -translate-x-1/2 flex-col rounded-xl border focus:outline-none",
              {
                "top-[50dvh] max-h-[calc(100dvh-2rem)] -translate-y-1/2":
                  !anchored,
                "top-(--modal-top) max-h-[calc(100dvh-var(--modal-top)-1rem)]":
                  anchored,
              },
              // NOTE: #867. Below 30rem of height (a short landscape screen, a high zoom) the title,
              // the description and the footer may not fit together, and a long name with no spaces
              // wraps the title into many lines. There the dialog itself scrolls and its parts keep
              // their natural height (the title uncapped, the description and the body unshrunk):
              // one scroll that reaches every action. The same media query is written out on each
              // part, since Tailwind only generates what it finds as a literal in the source.
              "[@media(max-height:30rem)]:overflow-y-auto",
              sizeClasses[size],
              className,
            )}
            style={
              anchored
                ? ({
                    "--modal-top": `max(1rem, calc(50dvh - ${anchorHeight / 2}px))`,
                  } as CSSProperties)
                : undefined
            }
          >
            {title && (
              <div
                className={cn(
                  DOCS_LINK_ROW,
                  "border-border flex shrink-0 items-center justify-between gap-3 border-b px-6 py-4",
                  // NOTE: #994. Where the dialog scrolls, a long title has no cap, and an X centered on
                  // it opened below the fold with the keyboard's focus on it.
                  "[@media(max-height:30rem)]:items-start",
                )}
              >
                {/* NOTE: #850. A long name with no spaces wraps into many lines; capped, the title
                    scrolls on its own and never pushes the footer's actions off a short screen. */}
                <DialogPrimitive.Title
                  ref={titleRef}
                  className={cn(
                    "text-text-primary max-h-[25dvh] min-w-0 overflow-y-auto text-xl font-semibold break-words",
                    "[@media(max-height:30rem)]:max-h-none",
                  )}
                >
                  {title}
                </DialogPrimitive.Title>
                <div
                  className={cn(
                    "flex shrink-0 items-center gap-3",
                    !!headerAction && "max-sm:gap-1",
                  )}
                >
                  {headerAction}
                  <DialogPrimitive.Close
                    // t('common.close', 'Close')
                    aria-label={t("common.close", "Close")}
                    disabled={closeDisabled}
                    className={cn(
                      "text-text-muted rounded-lg p-1 transition-colors",
                      {
                        "hover:bg-bg-tertiary hover:text-text-primary":
                          !closeDisabled,
                        "cursor-not-allowed opacity-50": !!closeDisabled,
                      },
                    )}
                  >
                    <X className="h-5 w-5" aria-hidden="true" />
                  </DialogPrimitive.Close>
                </div>
              </div>
            )}
            {description && (
              // NOTE: #850. The description shrinks and scrolls in the room the title and the
              // footer leave, so a long one (every host of an MCP client) never pushes the actions out.
              // #866: beside a body it keeps its height up to a cap instead, since the body, the
              // one that grows, would otherwise squeeze a short description into a one-line scroll.
              // A long value with no spaces (a host, a token) wraps instead of widening the dialog.
              <DialogPrimitive.Description
                ref={descriptionRef}
                className={cn(
                  "text-text-secondary min-h-0 overflow-y-auto px-6 pt-4 text-sm break-words",
                  "[@media(max-height:30rem)]:max-h-none [@media(max-height:30rem)]:shrink-0",
                  {
                    "shrink pb-4": !hasBody,
                    "max-h-[25dvh] shrink-0": hasBody,
                  },
                )}
              >
                {description}
              </DialogPrimitive.Description>
            )}
            {hasBody && (
              <div
                // NOTE: #850, how the layout check finds the body: the title and the description
                // scroll too, so `.overflow-y-auto` no longer names it.
                data-modal-body=""
                ref={setBodyEl}
                className={cn(
                  "flex-1 overflow-y-auto",
                  "[@media(max-height:30rem)]:flex-none",
                  {
                    "px-6 py-4": !!title,
                  },
                )}
              >
                <ModalDirtyContext.Provider value={dirtyCtx}>
                  {children}
                </ModalDirtyContext.Provider>
              </div>
            )}
            {footer && (
              // NOTE: #776. The actions sit on the right, a lone one passed with no row of its own
              // included, and wrap when they do not fit. A footer that brings its own row takes the
              // whole width and lays itself out (docs/modals.md, "The footer").
              <div className="border-border flex shrink-0 flex-wrap items-center justify-end gap-2 border-t px-6 py-4 [&>div]:w-full">
                <ModalDirtyContext.Provider value={dirtyCtx}>
                  {typeof footer === "function"
                    ? footer({ requestClose })
                    : footer}
                </ModalDirtyContext.Provider>
              </div>
            )}
          </DialogPrimitive.Content>
        </DialogPrimitive.Portal>
      </DialogPrimitive.Root>
      {/* NOTE: a sibling of the dialog root, always rendered, so it can outlive
          the parent's own open state during the exit animation. */}
      <DiscardDialog
        open={discardOpen}
        onKeep={() => setDiscardOpen(false)}
        onDiscard={() => {
          setDiscardOpen(false);
          modal.close();
        }}
      />
    </ModalControllerContext.Provider>
  );
}

// NOTE: #850. A capped title or description that overflows takes a tab stop, so a keyboard can
// scroll it (Safari never makes a scroll container focusable on its own); one that fits takes none.
function useKeyboardScroll(el: HTMLElement | null, content: ReactNode) {
  // biome-ignore lint/correctness/useExhaustiveDependencies: `content` changes what overflows
  useLayoutEffect(() => {
    if (!el) return;
    const read = () => {
      if (el.scrollHeight > el.clientHeight) el.tabIndex = 0;
      else {
        // NOTE: #993. Losing the tab stop would drop its focus to the body, out of the dialog.
        if (document.activeElement === el)
          el.closest<HTMLElement>("[role=dialog]")?.focus({
            preventScroll: true,
          });
        el.removeAttribute("tabindex");
      }
    };
    read();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(read);
    observer.observe(el);
    return () => observer.disconnect();
  }, [el, content]);
}
