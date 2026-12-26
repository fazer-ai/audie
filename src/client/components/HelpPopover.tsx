import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "@/client/lib/utils";
import { Popover } from "./Popover";

interface HelpPopoverProps {
  // NOTE: what the user needs to DECIDE (why this exists, when it applies, what
  // it costs), as opposed to what they need to act correctly, which stays on
  // screen. The rule that sorts one from the other is in
  // docs/help-and-tooltips.md.
  content: ReactNode;
  // NOTE: what this help is ABOUT, for the accessible name. Every surface that
  // renders a `?` already knows it (a field's label, a section's title, a card's
  // caption), and without it every trigger on a page is announced identically:
  // a screen-reader user tabbing a form of twelve fields hears the same words
  // twelve times and cannot tell which one they are on.
  label?: string;
  side?: "top" | "right" | "bottom" | "left";
  align?: "start" | "center" | "end";
  // The TRIGGER's classes.
  className?: string;
  // The BOX's classes. The default is sized for prose; content that is a
  // reference table wants a denser size, which is the only reason this exists.
  contentClassName?: string;
}

// NOTE: the `?` that opens long-form help, wherever help lives: next to a form
// field's label, next to a card's caption, next to a section heading. One
// component and not a prop on each of those, because the affordance is the part
// a user learns once and then expects to find everywhere.
//
// A SPAN, NOT A BUTTON, and that is load-bearing rather than stylistic. A
// <label> is associated with the first LABELABLE element in its subtree, and
// `button` is labelable: as a button, this became the labelled control of any
// field it sat in: clicking the field's title opened the help instead of
// focusing the input, and the input lost its accessible name. Measured.
// `role="button"` plus `tabIndex` makes it interactive content (so a label
// forwards no click to it) without making it labelable, at the cost of wiring
// Enter and Space by hand, which a span does not emit as clicks. Kept uniform
// outside labels too: one behaviour beats two variants that differ in a way
// nobody can see until it breaks.
export function HelpPopover({
  content,
  label,
  side = "bottom",
  align = "start",
  className,
  contentClassName,
}: HelpPopoverProps) {
  const { t } = useTranslation();
  // NOTE: "Show help: History ceiling", and ONE name for both halves of the
  // affordance: the trigger the user activates and the box that opens. Radix
  // names the box nothing on its own, and hearing the same words on the way in
  // and on the way out is what ties the two together for somebody who cannot
  // see that one came from the other.
  //
  // COMPOSED and not interpolated, on purpose. The subject arrives already
  // translated from whoever rendered the label, and an accessible name that
  // depends on `t` interpolating breaks under the `react-i18next` stub some
  // client test files install, which `mock.module` leaks across files (see
  // docs/testing.md).
  const name = label
    ? `${t("common.showHelp", "Show help")}: ${label}`
    : t("common.showHelp", "Show help");
  return (
    <Popover
      content={content}
      label={name}
      side={side}
      align={align}
      contentClassName={contentClassName}
    >
      {/* biome-ignore lint/a11y/useSemanticElements: a real <button> is labelable and would steal the label of any field this sits in, see above. */}
      <span
        role="button"
        tabIndex={0}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            e.currentTarget.click();
          }
        }}
        aria-label={name}
        className={cn(
          // NOTE: the RING is 16px; the ELEMENT is 24px, and the two are separated
          // on purpose. The ring is the `before` circle, inset 4px; the element
          // itself is the 24px box WCAG 2.5.8 asks of a touch target, measured
          // by its own rect and not by an overhang a measurement cannot see.
          // `-m-1` hands those 4px back, so the layout still sees 16px and the
          // `gap-1.5` beside a label is untouched. The `after` box keeps the
          // previous 28px hit area (2px past the element on every side, inside
          // that same gap), so nothing that opened before stops opening.
          "text-text-muted before:border-border hover:text-text-secondary hover:before:border-border-hover focus-visible:before:outline-border-focus relative -m-1 inline-flex h-6 w-6 shrink-0 cursor-help items-center justify-center rounded-full bg-transparent p-0 text-[10px] font-medium transition-colors outline-none before:absolute before:inset-1 before:rounded-full before:border before:content-[''] after:absolute after:-inset-0.5 after:content-[''] focus-visible:before:outline-2 focus-visible:before:outline-offset-2",
          className,
        )}
      >
        ?
      </span>
    </Popover>
  );
}
