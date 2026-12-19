import { useEffect, useState } from "react";
import type { ReadingSurface } from "@/lib/reading/highlightStyle";

const DARK = "(prefers-color-scheme: dark)";

function current(): ReadingSurface {
  if (typeof window === "undefined" || !window.matchMedia) return "light";
  return window.matchMedia(DARK).matches ? "dark" : "light";
}

/**
 * The surface of the app's own windows, which follow the system theme
 * (App.css): the lit text of a reading takes its palette from it.
 */
export function useReadingSurface(): ReadingSurface {
  const [surface, setSurface] = useState<ReadingSurface>(current);
  useEffect(() => {
    if (!window.matchMedia) return;
    const query = window.matchMedia(DARK);
    const onChange = () => setSurface(query.matches ? "dark" : "light");
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, []);
  return surface;
}
