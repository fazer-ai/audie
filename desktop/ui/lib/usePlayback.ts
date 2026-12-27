import { useEffect, useState } from "react";
import { commands, events, type HistoryPlayback } from "@/desktop/bindings.gen";

// Short enough for the mark not to be late on a word.
const LOOK_MS = 60;

// Where the entry `id` is, asked again while it plays. Null when it is not the one that plays.
export function usePlayback(id: string): HistoryPlayback | null {
  const [now, setNow] = useState<HistoryPlayback | null>(null);
  useEffect(() => {
    let latest = 0;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const look = async () => {
      clearTimeout(timer);
      const mine = ++latest;
      const next = await commands.historyPlayback();
      if (mine !== latest) return;
      setNow(next?.id === id ? next : null);
      if (next?.playing) timer = setTimeout(look, LOOK_MS);
    };
    const listening = events.changed.listen(({ payload }) => {
      if (payload.topic === "playback") void look();
    });
    void listening.then(look);
    return () => {
      latest = -1;
      clearTimeout(timer);
      void listening.then((stop) => stop());
    };
  }, [id]);
  return now;
}
