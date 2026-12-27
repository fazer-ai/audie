import { useEffect, useState } from "react";
import { events, type Topic } from "@/desktop/bindings.gen";

// Something Rust owns, fetched on mount and again whenever Rust says the topic changed. Null until the
// first answer. `fetch` must be stable: one of the generated commands, or a memoized callback.
export function useLive<T>(topic: Topic, fetch: () => Promise<T>): T | null {
  const [value, setValue] = useState<T | null>(null);
  useEffect(() => {
    let latest = 0;
    // Answers can cross on the way: only the one of the last question counts.
    const load = async () => {
      const mine = ++latest;
      const next = await fetch();
      if (mine === latest) setValue(() => next);
    };
    // Listening before the first fetch, so a change in between is not lost.
    const listening = events.changed.listen(({ payload }) => {
      if (payload.topic === topic) void load();
    });
    void listening.then(load);
    return () => {
      latest = -1;
      void listening.then((stop) => stop());
    };
  }, [topic, fetch]);
  return value;
}
