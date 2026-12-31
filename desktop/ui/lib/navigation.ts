import { createContext, useContext, useEffect, useState } from "react";

export type SectionKey =
  | "reading"
  | "dictation"
  | "advanced"
  | "history"
  | "general"
  | "about"
  | "feedback";

// The part of a screen about the AI, which the AI screen leads to.
export const AI_PART = "ai";

// Goes to another section of the settings, and to a part of it by its id.
export type GoTo = (section: SectionKey, part?: string) => void;

export const NavigationContext = createContext<GoTo>(() => {});

export const useNavigate = () => useContext(NavigationContext);

interface Visit {
  // Each visit is a page of its own, even of the same section.
  id: number;
  section: SectionKey;
  part?: string;
}

// Where the person has been, as in a browser: going somewhere new drops what was ahead.
export function useVisits(first: SectionKey) {
  const [{ visits, at }, setState] = useState<{ visits: Visit[]; at: number }>({
    visits: [{ id: 0, section: first }],
    at: 0,
  });
  const move = (by: number) =>
    setState((state) =>
      state.visits[state.at + by] ? { ...state, at: state.at + by } : state,
    );
  const goTo: GoTo = (section, part) =>
    setState((state) => {
      const current = state.visits[state.at];
      if (!current || current.section === section) return state;
      const past = state.visits.slice(0, state.at + 1);
      const id = Math.max(...state.visits.map((visit) => visit.id)) + 1;
      return { visits: [...past, { id, section, part }], at: past.length };
    });
  return {
    current: visits[at] ?? ({ id: 0, section: first } as Visit),
    canGoBack: at > 0,
    canGoForward: at < visits.length - 1,
    move,
    goTo,
  };
}

const MOUSE_BACK = 3;
const MOUSE_FORWARD = 4;

// The keys and the mouse buttons that go back and forward in the browsers of each system.
export function useNavigationKeys(isMac: boolean, move: (by: number) => void) {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const { metaKey, altKey, ctrlKey, shiftKey, code } = event;
      if (ctrlKey || shiftKey) return;
      const [back, forward] = isMac
        ? ["BracketLeft", "BracketRight"]
        : ["ArrowLeft", "ArrowRight"];
      const isHeld = isMac ? metaKey && !altKey : altKey && !metaKey;
      if (!isHeld || (code !== back && code !== forward)) return;
      event.preventDefault();
      move(code === back ? -1 : 1);
    };
    const onMouseUp = (event: MouseEvent) => {
      if (event.button !== MOUSE_BACK && event.button !== MOUSE_FORWARD) return;
      event.preventDefault();
      move(event.button === MOUSE_BACK ? -1 : 1);
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("mouseup", onMouseUp);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("mouseup", onMouseUp);
    };
  });
}
