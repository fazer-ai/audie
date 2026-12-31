import { type RefObject, useLayoutEffect, useRef } from "react";

const GIVE_UP_AFTER = 1500;

// Going back to a page puts it where it was. A new one opens at its top. `page` is a number of its own
// for each visit.
export function useScrollMemory(
  page: number,
  scroller: RefObject<HTMLElement | null>,
) {
  const places = useRef(new Map<number, number>());
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element) return;
    const target = places.current.get(page) ?? 0;
    // What the page shows arrives after it opens, and only then is it tall enough.
    const settle = () => {
      element.scrollTop = target;
      if (Math.abs(element.scrollTop - target) <= 1) stop();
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
  }, [page, scroller]);
}
