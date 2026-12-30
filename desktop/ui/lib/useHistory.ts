import { useCallback, useMemo, useState } from "react";
import {
  commands,
  type HistoryEntry_Serialize as HistoryEntry,
  type HistoryKind,
} from "@/desktop/bindings.gen";
import { useLive } from "./live";

interface Page {
  entries: HistoryEntry[];
  next: string | null;
}

// The history, newest first, a page at a time. A change asks again for the pages that were open, so the
// list stays where it was.
export function useHistory(
  search: string,
  kind: HistoryKind | null,
  favorites: boolean,
) {
  // Of one search: another one starts from its first page.
  const open = useMemo(
    () => ({ pages: 1, query: { search, kind, favorites } }),
    [search, kind, favorites],
  );
  const [older, setOlder] = useState<{ of: Page; pages: Page } | null>(null);
  const loaded = useLive(
    "history",
    useCallback(async () => {
      let page = await commands.historyList({ ...open.query, after: null });
      for (let more = open.pages - 1; more > 0 && page.next; more--) {
        page = await following(page, open.query);
      }
      return page;
    }, [open]),
  );
  // What was added to a list that has been replaced since does not count.
  const list = older && older.of === loaded ? older.pages : loaded;
  const loadMore = async () => {
    if (!list?.next || !loaded) return;
    const pages = await following(list, open.query);
    open.pages += 1;
    setOlder({ of: loaded, pages });
  };
  return {
    entries: list?.entries ?? null,
    hasMore: list !== null && list.next !== null,
    loadMore,
  };
}

async function following(
  page: Page,
  query: {
    search: string;
    kind: HistoryKind | null;
    favorites: boolean;
  },
): Promise<Page> {
  const { entries, next } = await commands.historyList({
    ...query,
    after: page.next,
  });
  return { entries: [...page.entries, ...entries], next };
}
