import { Pause, Play } from "lucide-react";
import {
  type CSSProperties,
  type MouseEvent,
  memo,
  useEffect,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { useTheme } from "@/client/contexts/ThemeContext";
import {
  commands,
  type HistoryTrack,
  type HistoryWord,
} from "@/desktop/bindings.gen";
import { useBackend } from "@/desktop/lib/backend";
import { useAction } from "@/desktop/lib/useAction";
import { usePlayback } from "@/desktop/lib/usePlayback";
import palette from "../../crates/inplace/src/palette.json";
import { Range } from "./Range";

// What an arrow key skips. The slider itself moves by the millisecond, to go with the sound.
const SKIP_MS: Record<string, number> = { ArrowLeft: -5000, ArrowRight: 5000 };

// An entry of the history being heard again: its controls, and its text with the spoken word marked.
export function Replay({
  id,
  showsText = true,
}: {
  id: string;
  showsText?: boolean;
}) {
  const { t } = useTranslation();
  const { run } = useAction();
  const track = useTrack(id);
  const now = usePlayback(id);
  // Where the thumb is while it is dragged.
  const [draft, setDraft] = useState<number | null>(null);
  if (!track) return null;
  const at = draft ?? now?.at ?? 0;
  const isPlaying = now?.playing ?? false;
  const play = (from: number) => void run(() => commands.historyPlay(id, from));
  const commit = () => {
    if (draft === null) return;
    setDraft(null);
    play(draft);
  };
  const toggle = () => {
    if (now) void run(() => commands.historyPause(isPlaying));
    else play(0);
  };
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center gap-3">
        <Button
          variant="secondary"
          size="sm"
          aria-label={
            isPlaying
              ? t("desktop.history.pause", "Pause")
              : t("desktop.history.play", "Listen")
          }
          onClick={toggle}
        >
          {isPlaying ? (
            <Pause aria-hidden="true" />
          ) : (
            <Play aria-hidden="true" />
          )}
        </Button>
        <Range
          aria-label={t("desktop.history.position", "Audio position")}
          aria-valuetext={clock(at)}
          min={0}
          max={track.duration}
          value={at}
          onChange={(event) => setDraft(Number(event.target.value))}
          onKeyDown={(event) => {
            const skip = SKIP_MS[event.key];
            if (skip === undefined) return;
            event.preventDefault();
            setDraft(Math.min(Math.max(at + skip, 0), track.duration));
          }}
          onPointerUp={commit}
          onKeyUp={commit}
          onBlur={commit}
        />
        <span className="text-text-muted shrink-0 text-xs tabular-nums">
          {t("desktop.history.time", "{{at}} of {{duration}}", {
            at: clock(at),
            duration: clock(track.duration),
          })}
        </span>
      </div>
      {showsText && (
        <Spoken track={track} at={now ? at : null} onChoose={play} />
      )}
    </div>
  );
}

function useTrack(id: string) {
  const { run } = useAction();
  const [track, setTrack] = useState<HistoryTrack | null>(null);
  useEffect(() => {
    let isOpen = true;
    setTrack(null);
    void run(async () => {
      const found = await commands.historyTrack(id);
      if (isOpen) setTrack(found);
    });
    return () => {
      isOpen = false;
    };
  }, [id, run]);
  return track;
}

function Spoken({
  track,
  at,
  onChoose,
}: {
  track: HistoryTrack;
  // Null when nothing plays.
  at: number | null;
  onChoose: (at: number) => void;
}) {
  const { t } = useTranslation();
  const { resolvedTheme } = useTheme();
  const { style, color } = useBackend().settings.reading.highlight;
  const box = useRef<HTMLDivElement>(null);
  const index =
    at === null ? -1 : track.words.findLastIndex((word) => word.at <= at);
  // By hand: a long text has thousands of words, and only two change.
  useEffect(() => {
    const word = box.current?.querySelector<HTMLElement>(
      `[data-word="${index}"]`,
    );
    if (!word || !box.current) return;
    word.dataset.spoken = "";
    keepInView(word, box.current);
    return () => {
      delete word.dataset.spoken;
    };
  }, [index]);
  const choose = (event: MouseEvent<HTMLElement>) => {
    // The click that ends a selection chooses nothing.
    if (window.getSelection()?.isCollapsed === false) return;
    const word = (event.target as HTMLElement).dataset.word;
    const chosen = word === undefined ? undefined : track.words[Number(word)];
    if (chosen) onChoose(chosen.at);
  };
  const mark = palette[color][resolvedTheme];
  return (
    <>
      {/* biome-ignore lint/a11y/noStaticElementInteractions: the slider does the same from the keyboard */}
      {/* biome-ignore lint/a11y/useKeyWithClickEvents: the slider does the same from the keyboard */}
      <div
        ref={box}
        onClick={choose}
        style={
          {
            "--mark": `color-mix(in srgb, ${mark.fill} ${mark.fillAlpha * 100}%, transparent)`,
            "--line": mark.underline,
          } as CSSProperties
        }
        data-style={style}
        className="text-text-primary relative max-h-72 overflow-y-auto text-sm leading-relaxed wrap-anywhere whitespace-pre-line data-[style=marker]:[&_[data-spoken]]:bg-(--mark) data-[style=underline]:[&_[data-spoken]]:shadow-[inset_0_-2px_var(--line)]"
      >
        <Words text={track.text} words={track.words} />
      </div>
      {track.words.length > 0 && (
        <p className="text-text-muted text-xs">
          {t(
            "desktop.history.chooseWord",
            "Click a word to listen from there.",
          )}
        </p>
      )}
    </>
  );
}

const Words = memo(function Words({
  text,
  words,
}: {
  text: string;
  words: HistoryWord[];
}) {
  return (
    <>
      {words.map((word, index) => (
        <span key={word.start}>
          {text.slice(words[index - 1]?.end ?? 0, word.start)}
          <span
            data-word={index}
            className="hover:bg-bg-hover cursor-pointer rounded-xs"
          >
            {text.slice(word.start, word.end)}
          </span>
        </span>
      ))}
      {text.slice(words.at(-1)?.end ?? 0)}
    </>
  );
});

function keepInView(word: HTMLElement, box: HTMLElement) {
  const isAbove = word.offsetTop < box.scrollTop;
  const isBelow =
    word.offsetTop + word.offsetHeight > box.scrollTop + box.clientHeight;
  // A line of what comes before stays on top.
  if (isAbove || isBelow) box.scrollTop = word.offsetTop - word.offsetHeight;
}

function clock(ms: number) {
  const seconds = Math.floor(ms / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}
