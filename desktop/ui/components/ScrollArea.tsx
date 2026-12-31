import { type ReactNode, type RefObject, useEffect, useState } from "react";
import { cn } from "@/client/lib/utils";

// What scrolls, with its lower edge faded while there is more below. macOS hides the scroll bar until
// something moves, and a page cut between two rows looks like the end of it.
export function ScrollArea({
  scroller,
  fade = "from-bg-secondary",
  children,
}: {
  scroller: RefObject<HTMLDivElement | null>;
  // The color of what is behind.
  fade?: string;
  children: ReactNode;
}) {
  const [hasMore, setHasMore] = useState(false);
  useEffect(() => {
    const element = scroller.current;
    if (!element) return;
    const look = () => {
      const { scrollTop, clientHeight, scrollHeight } = element;
      setHasMore(scrollHeight - clientHeight - scrollTop > 8);
    };
    // The content is another element on each page, so what changes inside is watched too.
    const size = new ResizeObserver(look);
    const watch = () => {
      size.disconnect();
      size.observe(element);
      for (const child of element.children) size.observe(child);
    };
    const pages = new MutationObserver(watch);
    pages.observe(element, { childList: true });
    watch();
    element.addEventListener("scroll", look, { passive: true });
    return () => {
      size.disconnect();
      pages.disconnect();
      element.removeEventListener("scroll", look);
    };
  }, [scroller]);
  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto">
        {children}
      </div>
      <div
        aria-hidden="true"
        data-testid="more-below"
        className={cn(
          "pointer-events-none absolute inset-x-0 bottom-0 h-10 bg-linear-to-t to-transparent transition-opacity",
          fade,
          hasMore ? "opacity-100" : "opacity-0",
        )}
      />
    </div>
  );
}
