import { useState } from "react";
import type { FeedbackKind } from "@/desktop/bindings.gen";

interface Draft {
  kind: FeedbackKind;
  message: string;
  email: string;
}

const EMPTY: Draft = { kind: "problem", message: "", email: "" };

// Outside of the screen, so that a look at another section does not lose what was written.
let kept = EMPTY;

export const setFeedbackKind = (kind: FeedbackKind) => {
  kept = { ...kept, kind };
};

export function useFeedbackDraft() {
  const [draft, setDraft] = useState(kept);
  const edit = (change: Partial<Draft>) => {
    kept = { ...kept, ...change };
    setDraft(kept);
  };
  // The address stays, for the next one.
  return { draft, edit, clear: () => edit({ message: "" }) };
}
