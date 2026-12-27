import * as PopoverPrimitive from "@radix-ui/react-popover";
import {
  type PointerEvent,
  type ReactElement,
  type ReactNode,
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react";
import { useTriggerShown } from "@/client/hooks/useTriggerShown";
import { returnFocusOnTabOut, TabEnd } from "@/client/lib/tabOut";
import { cn } from "@/client/lib/utils";

interface PopoverProps {
  // A plain string (blank lines become paragraphs, see renderContent) or rich JSX.
  content: ReactNode;
  // NOTE: always required. A popover is opened deliberately, so the thing that
  // opens it has to be something the caller chose to be clickable.
  children: ReactElement;
  // NOTE: the box's own accessible name. Radix renders the content as
  // `role="dialog"` and names it nothing, so without this a screen reader
  // announces "dialog" and every help box on a page is the same unnamed one.
  // The trigger's name does not carry over: `aria-controls` points at the box,
  // it does not name it.
  label?: string;
  side?: "top" | "right" | "bottom" | "left";
  align?: "start" | "center" | "end";
  sideOffset?: number;
  contentClassName?: string;
  // NOTE: read once, when the component mounts: the box shows with its trigger, pinned as a click
  // leaves it. A later change of the prop opens and closes nothing.
  defaultOpen?: boolean;
}

// NOTE: how long the box survives after the pointer leaves. It exists for the
// gap between the trigger and the box (`sideOffset`), which the pointer has to
// cross to reach the text: without it, the content closes underneath a pointer
// that is on its way there.
const CLOSE_DELAY_MS = 140;

// NOTE: a string `content` is split on blank lines and rendered as paragraphs.
// The alternative was to make every caller pass JSX, which puts markup in the
// translation catalogue, where a translator cannot see it and a lint rule cannot
// check it. A blank line is something a catalogue holds natively.
//
// The gap has to beat the LEADING, not merely exist: `leading-relaxed` already
// puts ~9px between two lines of the same paragraph, so a smaller paragraph gap
// makes the break invisible and the paragraphs read as one block again.
function renderContent(content: ReactNode): ReactNode {
  if (typeof content !== "string") return content;
  const paragraphs = content
    .split(/\n\s*\n/)
    .map((p) => p.trim())
    .filter(Boolean);
  if (paragraphs.length <= 1) {
    return <p className="break-words whitespace-pre-wrap">{content}</p>;
  }
  return (
    <div className="space-y-3">
      {paragraphs.map((p) => (
        <p key={p} className="break-words whitespace-pre-wrap">
          {p}
        </p>
      ))}
    </div>
  );
}

// NOTE: the counterpart to `Tooltip`, for content the user has to be able to
// READ rather than glance at. The two are not interchangeable, and the line
// between them is not a matter of taste: see docs/help-and-tooltips.md.
//
// A Radix tooltip cannot be opened on a touch device. Measured in
// `@radix-ui/react-tooltip@1.2.16`, three handlers close every route in:
// `onPointerMove` returns early for `pointerType === "touch"`, `onPointerDown`
// raises the flag that `onFocus` then consults before opening, and `onClick`
// closes. A tap fires pointerdown → focus → click in that order, so the flag is
// already up when focus arrives. The sidebar has a mobile drawer (`md:hidden`),
// so that is not a hypothetical viewport.
//
// THIS ONE OPENS THREE WAYS, and the three are one behaviour rather than a
// desktop mode and a touch mode: a click (which every input method produces,
// tap and Enter/Space included), and, for a fine pointer only, hovering, which
// is the cheap glance a tooltip was good for. The difference between the two is
// what happens when the pointer leaves: a hovered box follows the pointer away,
// a clicked one stays until it is dismissed, so the text can be read slowly,
// selected and copied.
//
// Hover never takes focus. Moving the mouse across a form would otherwise pull
// focus out of the field being filled, which is the one thing a passing glance
// must not do.
export function Popover({
  content,
  children,
  label,
  side = "bottom",
  align = "start",
  sideOffset = 6,
  contentClassName,
  defaultOpen = false,
}: PopoverProps) {
  const [open, setOpen] = useState(false);
  // NOTE: opened deliberately (click, Enter, tap) rather than by a pointer
  // passing over. Kept in a ref because the pointer handlers read it from inside
  // timers, where a state value would be the one captured when the timer was
  // armed.
  const pinned = useRef(false);
  // NOTE: whether the close now arriving came from the TRIGGER's own click.
  // Radix reports the trigger click, Escape and an outside click through the
  // same `onOpenChange(false)`, and only the first of those may pin: without
  // this flag, Escape on a box the pointer merely hovered open took the pin
  // branch and left it on screen, which is the opposite of what Escape means.
  const fromTrigger = useRef(false);
  const closeTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const cancelClose = useCallback(() => {
    if (closeTimer.current !== null) {
      clearTimeout(closeTimer.current);
      closeTimer.current = null;
    }
  }, []);

  useEffect(() => cancelClose, [cancelClose]);

  // NOTE: a box open (pinned too) closes when its trigger stops being shown, or it would sit in the
  // top left corner; the trigger that comes back finds it closed and unpinned (#741).
  const box = useRef<HTMLDivElement>(null);
  const trigger = useTriggerShown(
    open,
    () => {
      cancelClose();
      pinned.current = false;
      setOpen(false);
    },
    box,
  );
  const triggerNode = useRef<HTMLElement | null>(null);
  const triggerRef = useCallback(
    (node: HTMLElement | null) => {
      triggerNode.current = node;
      trigger(node);
    },
    [trigger],
  );

  // NOTE: #891. Not `useState(defaultOpen)`: on the first render the trigger is not on the page yet,
  // and `useTriggerShown` closes a box that is open with no trigger shown.
  const opensOnMount = useRef(defaultOpen);
  useEffect(() => {
    if (!opensOnMount.current) return;
    pinned.current = true;
    setOpen(true);
  }, []);

  const openOnHover = useCallback(
    (e: PointerEvent) => {
      // NOTE: coarse pointers get nothing here: a tap emits pointerenter too,
      // and opening on it would race the click that follows: the box would open
      // on enter and toggle shut on click.
      if (e.pointerType === "touch") return;
      cancelClose();
      setOpen(true);
    },
    [cancelClose],
  );

  const closeOnLeave = useCallback(
    (e: PointerEvent) => {
      if (e.pointerType === "touch" || pinned.current) return;
      cancelClose();
      closeTimer.current = setTimeout(() => setOpen(false), CLOSE_DELAY_MS);
    },
    [cancelClose],
  );

  return (
    <PopoverPrimitive.Root
      open={open}
      onOpenChange={(next) => {
        const byTrigger = fromTrigger.current;
        fromTrigger.current = false;
        if (next) {
          pinned.current = true;
          cancelClose();
          setOpen(true);
          return;
        }
        // NOTE: a close from the TRIGGER, on a box that a hover had opened, is
        // the click that pins it: otherwise the gesture that lets somebody READ
        // the text is the one that takes it away. Every other close (Escape,
        // outside click, a second click on the trigger) dismisses.
        if (byTrigger && !pinned.current) {
          pinned.current = true;
          // NOTE: the close timer a preceding `pointerleave` armed is still
          // running, and pinning does not disarm it on its own. Reachable: tab
          // to the trigger, hover it (opens), move the pointer away (arms the
          // timer), press Enter inside 140ms. The box would pin and then vanish,
          // and `pinned` would stay true on a closed box, after which the next
          // hover opens a box that `closeOnLeave` refuses to close.
          cancelClose();
          return;
        }
        pinned.current = false;
        setOpen(false);
      }}
    >
      <PopoverPrimitive.Trigger
        ref={triggerRef}
        asChild
        onPointerEnter={openOnHover}
        onPointerLeave={closeOnLeave}
        // NOTE: runs BEFORE Radix's own handler (it composes ours first), so the
        // flag is set by the time `onOpenToggle` reports the close.
        onClick={() => {
          fromTrigger.current = true;
        }}
      >
        {children}
      </PopoverPrimitive.Trigger>
      <PopoverPrimitive.Portal>
        <PopoverPrimitive.Content
          ref={box}
          side={side}
          align={align}
          sideOffset={sideOffset}
          collisionPadding={8}
          aria-label={label}
          onPointerEnter={cancelClose}
          onPointerLeave={closeOnLeave}
          // NOTE: FOCUS NEVER ENTERS THE BOX, however it was opened, and this is
          // the opposite of what a dialog usually wants. Radix hands `FocusScope`
          // a hard-coded `loop: true` even on the non-modal branch that sets
          // `trapped: false`, and `loop` alone is enough to arm the Tab handler
          // (`if (!loop && !trapped) return`). Our help is prose, so the scope
          // finds no tabbable candidate, focuses its own container, and from
          // there every Tab and Shift+Tab is `preventDefault`ed: a keyboard user
          // who opened the help with Enter could not get back to the form except
          // by guessing Escape. Read in @radix-ui/react-focus-scope's
          // handleKeyDown.
          //
          // The trigger keeps focus instead, which is the ordinary non-modal
          // disclosure: Radix still puts `aria-expanded` and `aria-controls` on
          // it, the box is named (see `label`), and Escape reaches it from
          // anywhere because DismissableLayer listens on the document.
          onOpenAutoFocus={(e) => e.preventDefault()}
          // NOTE: and it must not move focus on the way out either. Radix's
          // non-modal close focuses the trigger unless the event is defaulted
          // away, so a box that merely followed the pointer would, 140ms after
          // the pointer left, pull focus out of the field being typed into and
          // onto the `?`. Nothing to restore, either: focus never left where it
          // was.
          onCloseAutoFocus={(e) => e.preventDefault()}
          onFocusOutside={returnFocusOnTabOut(triggerNode)}
          className={cn(
            // NOTE: the width is capped by the VIEWPORT as well as by the
            // design: a fixed 24rem is most of a 375px screen once collision
            // padding is taken out, and a box wider than the screen cannot be
            // rescued by collision handling. `text-sm`, not the `text-xs` a
            // tooltip uses: this box exists to be READ, and 24rem at 14px lands
            // around 50 characters a line, inside the measure prose wants.
            "data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 border-border bg-bg-primary text-text-primary data-[state=closed]:animate-out data-[state=open]:animate-in z-(--z-tooltip) w-max max-w-[min(24rem,calc(100vw-2rem))] rounded-md border px-3.5 py-3 text-sm leading-relaxed shadow-lg",
            contentClassName,
          )}
        >
          <TabEnd />
          {renderContent(content)}
        </PopoverPrimitive.Content>
      </PopoverPrimitive.Portal>
    </PopoverPrimitive.Root>
  );
}
