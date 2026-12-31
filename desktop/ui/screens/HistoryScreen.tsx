import {
  AudioLines,
  Copy,
  FileAudio,
  HistoryIcon,
  Layers,
  Mic,
  Play,
  Search,
  Star,
  Trash2,
  X,
} from "lucide-react";
import {
  type ReactNode,
  useDeferredValue,
  useEffect,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { EmptyState } from "@/client/components/EmptyState";
import { Input } from "@/client/components/Input";
import { Modal, useModalController } from "@/client/components/Modal";
import { SegmentedControl } from "@/client/components/SegmentedControl";
import { useToast } from "@/client/components/Toast";
import { Tooltip } from "@/client/components/Tooltip";
import { cn } from "@/client/lib/utils";
import {
  commands,
  type HistoryEntry_Serialize as HistoryEntry,
  type HistoryKind,
} from "@/desktop/bindings.gen";
import { FilesPanel } from "@/desktop/components/FilesPanel";
import { Replay } from "@/desktop/components/Replay";
import { useAction } from "@/desktop/lib/useAction";
import { useHistory } from "@/desktop/lib/useHistory";

export function HistoryScreen() {
  const { t } = useTranslation();
  const [search, setSearch] = useState("");
  const [kind, setKind] = useState<HistoryKind | "all">("all");
  const [favorites, setFavorites] = useState(false);
  // The entry with its player open.
  const [open, setOpen] = useState<string | null>(null);
  const clearing = useModalController();
  const { run, isRunning } = useAction();
  const asked = useDeferredValue(search.trim());
  const { entries, hasMore, loadMore } = useHistory(
    asked,
    kind === "all" ? null : kind,
    favorites,
  );
  const { run: load, isRunning: isLoading } = useAction();
  // The next page comes before the end of the list is reached. The button is for who has no scrolling.
  const more = useRef<HTMLButtonElement>(null);
  const count = entries?.length;
  const next = useRef(loadMore);
  next.current = loadMore;
  // biome-ignore lint/correctness/useExhaustiveDependencies: a longer list has its button elsewhere
  useEffect(() => {
    if (!more.current || isLoading) return;
    const near = new IntersectionObserver(
      ([button]) => {
        if (button?.isIntersecting) void load(() => next.current());
      },
      { rootMargin: "400px" },
    );
    near.observe(more.current);
    return () => near.disconnect();
  }, [count, hasMore, isLoading]);
  const isFiltered = asked !== "" || kind !== "all" || favorites;
  const isGone =
    open !== null &&
    entries !== null &&
    !entries.some((entry) => entry.id === open);
  // Nothing plays without its controls on the screen.
  useEffect(() => {
    if (!isGone) return;
    setOpen(null);
    void commands.historyStop();
  }, [isGone]);
  useEffect(() => () => void commands.historyStop(), []);
  return (
    <div className="flex flex-col gap-4">
      <FilesPanel />
      <div className="flex flex-wrap items-center gap-3">
        <Input
          type="search"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
          placeholder={t("desktop.history.search", "Search text")}
          aria-label={t("desktop.history.search", "Search text")}
          containerClassName="min-w-48 flex-1"
        />
        <div className="flex min-w-0 items-center gap-3">
          <div className="min-w-0">
            {" "}
            <SegmentedControl<HistoryKind | "all">
              aria-label={t("desktop.history.kind", "Type")}
              value={kind}
              onChange={setKind}
              options={[
                {
                  value: "all",
                  label: t("desktop.history.all", "All"),
                  icon: Layers,
                },
                {
                  value: "reading",
                  label: t("desktop.history.readings", "Readings"),
                  icon: AudioLines,
                },
                {
                  value: "dictation",
                  label: t("desktop.history.dictations", "Dictations"),
                  icon: Mic,
                },
              ]}
            />
          </div>{" "}
          <Button
            variant="secondary"
            aria-pressed={favorites}
            onClick={() => setFavorites(!favorites)}
            className={cn({ "bg-bg-hover": favorites })}
          >
            <Star
              aria-hidden="true"
              className={cn({ "fill-current": favorites })}
            />
            {t("desktop.history.favorites", "Favorites")}
          </Button>
        </div>
      </div>
      {entries?.length === 0 &&
        (isFiltered ? (
          <EmptyState
            icon={Search}
            title={t("desktop.history.notFound", "No results")}
          />
        ) : (
          <EmptyState
            icon={HistoryIcon}
            title={t("desktop.history.empty", "No history yet")}
            description={t(
              "desktop.history.emptyHint",
              "Text you listen to or dictate will appear here.",
            )}
          />
        ))}
      {entries && entries.length > 0 && (
        <>
          <div className="flex items-center justify-between gap-3">
            <p className="text-text-muted text-sm">
              {t("desktop.history.newest", "Newest first")}
            </p>
            <Button variant="ghost" size="sm" onClick={() => clearing.open()}>
              <Trash2 aria-hidden="true" />
              {t("desktop.history.clear", "Delete history")}
            </Button>
          </div>
          <ul className="border-border divide-border @container divide-y rounded-lg border">
            {entries.map((entry) => (
              <Entry
                key={entry.id}
                entry={entry}
                isOpen={entry.id === open}
                onOpen={(isOpen) => setOpen(isOpen ? entry.id : null)}
              />
            ))}
          </ul>
          {hasMore && (
            <Button
              ref={more}
              variant="secondary"
              loading={isLoading}
              className="self-center"
              onClick={() => void load(loadMore)}
            >
              {t("desktop.history.more", "Show older items")}
            </Button>
          )}
        </>
      )}
      <Modal
        modal={clearing}
        size="sm"
        title={t("desktop.history.clearTitle", "Delete all history?")}
        description={t(
          "desktop.history.clearBody",
          "All text and audio will be deleted, including favorites. You can't undo this.",
        )}
        footer={({ requestClose }) => (
          <>
            <Button variant="secondary" onClick={requestClose}>
              {t("desktop.history.keep", "Keep history")}
            </Button>
            <Button
              variant="danger"
              loading={isRunning}
              onClick={async () => {
                if (await run(() => commands.historyClear())) clearing.close();
              }}
            >
              {t("desktop.history.clear", "Delete history")}
            </Button>
          </>
        )}
      />
    </div>
  );
}

function Entry({
  entry,
  isOpen,
  onOpen,
}: {
  entry: HistoryEntry;
  isOpen: boolean;
  onOpen: (isOpen: boolean) => void;
}) {
  const { t, i18n } = useTranslation();
  const { run } = useAction();
  // What the model heard, while it is shown instead of the final text.
  const [heard, setHeard] = useState<string | null>(null);
  const { showToast } = useToast();
  const [Icon, kind] = entry.file
    ? [FileAudio, t("desktop.history.file", "Transcribed file")]
    : entry.kind === "reading"
      ? [AudioLines, t("desktop.history.reading", "Reading")]
      : [Mic, t("desktop.history.dictation", "Dictation")];
  const when = new Date(entry.at);
  return (
    <li className="group flex flex-wrap items-start gap-3 px-4 py-3">
      <Icon
        className="text-text-muted mt-0.5 size-4 shrink-0"
        aria-label={kind}
      />
      <div
        className={cn("flex min-w-0 flex-1 flex-col gap-1", {
          // The player needs the whole width of a narrow window.
          "@max-md:order-last @max-md:basis-full": isOpen,
        })}
      >
        {isOpen && <Replay id={entry.id} showsText={heard === null} />}
        {heard !== null && (
          <p className="text-text-secondary max-h-72 overflow-y-auto text-sm wrap-anywhere whitespace-pre-line italic">
            {heard}
          </p>
        )}
        {!isOpen && heard === null && (
          <p className="text-text-primary line-clamp-3 text-sm wrap-anywhere whitespace-pre-line">
            {entry.text ||
              t(
                "desktop.history.noText",
                "Recording saved without a transcript.",
              )}
            {entry.truncated && "…"}
          </p>
        )}
        <div className="text-text-muted flex flex-wrap items-center gap-x-3 text-xs">
          {entry.file && (
            <span className="max-w-full truncate" title={entry.file}>
              {entry.file}
            </span>
          )}
          <time dateTime={entry.at}>
            {when.toLocaleString(i18n.language, {
              dateStyle: "medium",
              timeStyle: "short",
            })}
          </time>
          {entry.wasEdited && (
            <button
              type="button"
              className="hover:text-text-primary underline underline-offset-2"
              onClick={() =>
                void run(async () =>
                  setHeard(
                    heard === null
                      ? await commands.historyHeard(entry.id)
                      : null,
                  ),
                )
              }
            >
              {heard === null
                ? t("desktop.history.showHeard", "Show original dictation")
                : t("desktop.history.showFinal", "Show typed text")}
            </button>
          )}
        </div>
      </div>
      <div className="ml-auto flex shrink-0">
        {entry.hasAudio && (
          <IconButton
            label={
              isOpen
                ? t("desktop.history.close", "Close")
                : t("desktop.history.play", "Listen")
            }
            onClick={() =>
              void run(async () => {
                if (isOpen) await commands.historyStop();
                else await commands.historyPlay(entry.id, 0);
                onOpen(!isOpen);
              })
            }
          >
            {isOpen ? <X aria-hidden="true" /> : <Play aria-hidden="true" />}
          </IconButton>
        )}
        {entry.text && (
          <IconButton
            label={t("desktop.history.copy", "Copy")}
            onClick={() =>
              void run(async () => {
                // The list only has the beginning of a long text.
                const text = entry.truncated
                  ? await commands.historyText(entry.id)
                  : entry.text;
                await navigator.clipboard.writeText(text ?? entry.text);
                showToast(t("desktop.history.copied", "Copied"), "success");
              })
            }
          >
            <Copy aria-hidden="true" />
          </IconButton>
        )}
        <IconButton
          label={
            entry.favorite
              ? t("desktop.history.unfavorite", "Remove from favorites")
              : t("desktop.history.favorite", "Add to favorites")
          }
          onClick={() =>
            void run(() => commands.historyFavorite(entry.id, !entry.favorite))
          }
        >
          <Star
            aria-hidden="true"
            className={cn({ "fill-current": entry.favorite })}
          />
        </IconButton>
        <IconButton
          label={t("desktop.history.remove", "Delete")}
          onClick={() => void run(() => commands.historyRemove(entry.id))}
        >
          <Trash2 aria-hidden="true" />
        </IconButton>
      </div>
    </li>
  );
}

function IconButton({
  label,
  onClick,
  children,
}: {
  label: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <Tooltip content={label}>
      <Button variant="ghost" size="sm" aria-label={label} onClick={onClick}>
        {children}
      </Button>
    </Tooltip>
  );
}
