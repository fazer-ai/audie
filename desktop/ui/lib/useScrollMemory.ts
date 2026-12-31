import { type RefObject, useLayoutEffect, useRef } from "react";

const GIVE_UP_AFTER = 1500;
const ABOVE_PART = 24;

// Going back to a page puts it where it was. A new one opens at its top, or at the element with the id
// `part`. `page` is a number of its own for each visit.
export function useScrollMemory(
  page: number,
  scroller: RefObject<HTMLElement | null>,
  part?: string,
) {
  const places = useRef(new Map<number, number>());
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element) return;
    const place = places.current.get(page);
    const isAtPart = place === undefined && part !== undefined;
    const target = () => {
      const found = isAtPart ? document.getElementById(part) : null;
      if (!found) return place ?? 0;
      const top = found.getBoundingClientRect().top + element.scrollTop;
      return top - element.getBoundingClientRect().top - ABOVE_PART;
    };
    // What the page shows arrives after it opens, and only then is it tall enough.
    const settle = () => {
      const top = target();
      element.scrollTop = top;
      // What is above a part can still grow and push it down.
      if (!isAtPart && Math.abs(element.scrollTop - top) <= 1) stop();
    };
    const growing = new ResizeObserver(settle);
    const timer = setTimeout(() => stop(), GIVE_UP_AFTER);
    const stop = () => {
      growing.disconnect();
      clearTimeout(timer);
    };
    if (element.firstElementChild) growing.observe(element.firstElementChild);
    settle();
    // The person comes first.
    element.addEventListener("wheel", stop, { passive: true });
    element.addEventListener("pointerdown", stop);
    const remember = () => places.current.set(page, element.scrollTop);
    element.addEventListener("scroll", remember, { passive: true });
    return () => {
      stop();
      element.removeEventListener("wheel", stop);
      element.removeEventListener("pointerdown", stop);
      element.removeEventListener("scroll", remember);
    };
  }, [page, scroller, part]);
}
