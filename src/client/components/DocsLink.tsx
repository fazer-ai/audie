import { BookOpen } from "lucide-react";
import { type RefObject, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { type DocsGuide, docsUrl } from "@/client/lib/docs";
import { cn } from "@/client/lib/utils";
import { Tooltip } from "./Tooltip";

// NOTE: the class of the title's row a compact DocsLink measures: the row is a size container, and
// below 28rem of it the link shows its icon alone. The row's own width, never the window's: beside
// the sections' column and an open sidebar a laptop gives the title less room than a phone.
export const DOCS_LINK_ROW = "@container/title";

// NOTE: #798, the link from a screen to its guide on the docs site, in the interface's language and
// in a new tab (docs/help-and-tooltips.md, "Links to the guides"). It sits on the header's line, at
// the title's right or before a dialog's close, and never competes with the screen's action, so it
// is text with a book icon, not a button. `compact` is for that line, inside a row with
// DOCS_LINK_ROW: where the row is narrow the text becomes the icon's accessible name and its
// tooltip, so the title never wraps or runs under the link, and its padding keeps the tap target
// while the negative margin takes it back out of the line. The icon alone carries the text as its
// `aria-label`. `iconOnly` is the icon alone at every
// width, for a header that is phone-narrow everywhere. With no docs site
// (DOCS_SITE null, the template's default) it renders nothing.
export function DocsLink({
  guide,
  children,
  className,
  compact = false,
  iconOnly = false,
}: {
  guide: DocsGuide;
  children: string;
  className?: string;
  compact?: boolean;
  iconOnly?: boolean;
}) {
  const { i18n } = useTranslation();
  const label = useRef<HTMLSpanElement>(null);
  const href = docsUrl(guide, i18n.language);
  // NOTE: the watch starts when the link appears, so a guide that goes from unpublished to published
  // on the same instance (a section switch that reuses it) still reads whether its text is hidden.
  const labelHidden = useLabelHidden(label, compact && !iconOnly && !!href);
  if (!href) return null;
  const small = compact || iconOnly;
  const link = (
    <a
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      data-docs-link=""
      // NOTE: the icon alone is named by the same text the wide link shows (s6/s7 of #798's holdout).
      aria-label={iconOnly || labelHidden ? children : undefined}
      className={cn(
        "text-accent inline-flex items-center gap-1.5 text-sm hover:underline",
        small && "shrink-0 whitespace-nowrap",
        compact &&
          "@max-md/title:-m-1 @max-md/title:rounded-lg @max-md/title:p-1",
        iconOnly && "-m-1 rounded-lg p-1",
        className,
      )}
    >
      <BookOpen
        className={cn(
          "h-3.5 w-3.5 shrink-0",
          compact && "@max-md/title:h-5 @max-md/title:w-5",
          iconOnly && "h-4 w-4",
        )}
        aria-hidden="true"
      />
      {!iconOnly && (
        <span ref={label} className={cn(compact && "@max-md/title:sr-only")}>
          {children}
        </span>
      )}
    </a>
  );
  if (!small) return link;
  // NOTE: #850. The compact link stays inside the tooltip at every width, which only turns on while
  // the text is hidden: wrapping it only then mounted another <a> and dropped a keyboard focus.
  return (
    <Tooltip content={children} disabled={!iconOnly && !labelHidden}>
      {link}
    </Tooltip>
  );
}

// NOTE: whether the container query hid the label, read from the label's computed style whenever
// the row it lives in changes width, so the tooltip comes and goes with the text. The label is the
// same element across the change (#850); the watch still starts over on every change of `hidden`.
function useLabelHidden(
  label: RefObject<HTMLSpanElement | null>,
  watch: boolean,
): boolean {
  const [hidden, setHidden] = useState(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `hidden` remounts the label the watch reads
  useLayoutEffect(() => {
    const el = label.current;
    if (!watch || !el || typeof ResizeObserver === "undefined") return;
    const row = el.closest("a")?.parentElement ?? el;
    const read = () => setHidden(getComputedStyle(el).position === "absolute");
    read();
    const observer = new ResizeObserver(read);
    observer.observe(row);
    return () => observer.disconnect();
  }, [label, watch, hidden]);
  return hidden;
}
