import { useEffect, useRef, useState } from "react";

const PAUSE = 600;

// What is in a text field, saved when the person stops typing or leaves it.
export function useDraft(saved: string, save: (text: string) => void) {
  const [draft, setDraft] = useState(saved);
  const pending = useRef<{ text: string; timer: Timer } | null>(null);
  const latest = useRef(save);
  latest.current = save;

  const flush = useRef(() => {
    if (!pending.current) return;
    const { text, timer } = pending.current;
    clearTimeout(timer);
    pending.current = null;
    latest.current(text);
  }).current;

  useEffect(() => {
    // Not over what is still being typed.
    if (!pending.current) setDraft(saved);
  }, [saved]);
  // Going to another section saves too.
  useEffect(() => flush, [flush]);

  return {
    value: draft,
    onChange: (event: { target: { value: string } }) => {
      const text = event.target.value;
      setDraft(text);
      if (pending.current) clearTimeout(pending.current.timer);
      pending.current = { text, timer: setTimeout(flush, PAUSE) };
    },
    onBlur: flush,
  };
}
