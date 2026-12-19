import { listen } from "@tauri-apps/api/event";
import React, {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { Pause, Play } from "lucide-react";
import { SpeakingIcon } from "../components/icons";
import "./SpeakingOverlay.css";
import {
  commands,
  events,
  type ReadingSegment,
  type WordHighlightColor,
  type WordHighlightStyle,
} from "@/bindings";
import { HighlightedText } from "@/components/reading/HighlightedText";
import i18n, { syncLanguageFromSettings } from "@/i18n";
import { ReadingClock } from "@/lib/reading/clock";
import {
  DEFAULT_HIGHLIGHT_COLOR,
  DEFAULT_HIGHLIGHT_STYLE,
  highlightColorOf,
  highlightStyleOf,
} from "@/lib/reading/highlightStyle";
import {
  ReadingTimeline,
  sameReading,
  type ActiveReading,
} from "@/lib/reading/timeline";
import { getLanguageDirection } from "@/lib/utils/rtl";

type OverlayState = "processing" | "speaking";

interface OverlayPayload {
  state: OverlayState;
  text?: string;
  animate?: boolean;
}

/** Lines of text the overlay shows at once. */
const VISIBLE_LINES = 3;

/** What the overlay lights: a segment's text and the reading in it. */
interface ReadingView {
  segment: ReadingSegment;
  active: ActiveReading | null;
}

const SpeakingOverlay: React.FC = () => {
  const { t } = useTranslation();
  const [isVisible, setIsVisible] = useState(false);
  const [state, setState] = useState<OverlayState>("processing");
  const [speakingPaused, setSpeakingPaused] = useState(false);
  const [isTogglingPause, setIsTogglingPause] = useState(false);
  const [showCloseButton, setShowCloseButton] = useState<boolean>(true);
  // The look of the lit word, from the settings, changed live.
  const [highlightStyle, setHighlightStyle] = useState<WordHighlightStyle>(
    DEFAULT_HIGHLIGHT_STYLE,
  );
  const [highlightColor, setHighlightColor] = useState<WordHighlightColor>(
    DEFAULT_HIGHLIGHT_COLOR,
  );
  const [spokenText, setSpokenText] = useState<string>("");
  // The read will go on with the text selected meanwhile.
  const [continuing, setContinuing] = useState(false);
  // The read's timeline, from the typed reading events. Until a segment
  // arrives (a backend without them), the overlay shows `overlay-text`.
  const timelineRef = useRef(new ReadingTimeline());
  const clockRef = useRef(new ReadingClock());
  const [reading, setReading] = useState<ReadingView | null>(null);
  // The read whose highlight is drawn over the source app (macOS): the
  // overlay then shows only its controls, not the text.
  const [inPlaceRead, setInPlaceRead] = useState<number | null>(null);
  // Suppresses size transitions when the overlay reappears after being
  // hidden, so it snaps to the correct size instantly instead of animating
  // from the previous state's dimensions.
  const [noTransition, setNoTransition] = useState(true);
  const [animate, setAnimate] = useState(true);
  const wasVisibleRef = useRef(false);
  const overlayRef = useRef<HTMLDivElement>(null);
  const direction = getLanguageDirection(i18n.language);

  // Observe the overlay element's rendered height and tell the backend to
  // resize the native window to match. This keeps the window tightly fitted
  // to the CSS content (which uses height: auto) so the bottom edge stays
  // anchored correctly regardless of text length.
  const lastReportedHeightRef = useRef(0);
  useEffect(() => {
    const el = overlayRef.current;
    if (!el) return;

    const ro = new ResizeObserver((entries) => {
      for (const entry of entries) {
        const height =
          entry.borderBoxSize?.[0]?.blockSize ?? entry.contentRect.height;
        // Skip zero-height (unmounted) and sub-pixel noise to avoid
        // redundant IPC calls during CSS transitions.
        if (
          height > 0 &&
          Math.abs(height - lastReportedHeightRef.current) >= 1
        ) {
          lastReportedHeightRef.current = height;
          commands.resizeOverlay(height);
        }
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Recomputes what is lit from the clock, and renders only on a change.
  const refreshReading = useCallback(() => {
    const timeline = timelineRef.current;
    if (!timeline.hasSegment) {
      setReading(null);
      return;
    }
    const position = clockRef.current.position(performance.now());
    const segment = timeline.currentSegment(position);
    if (!segment) {
      setReading(null);
      return;
    }
    const found = timeline.activeAt(position);
    const active = found && found.segment === segment.segment ? found : null;
    setReading((previous) =>
      previous &&
      previous.segment === segment &&
      sameReading(previous.active, active)
        ? previous
        : { segment, active },
    );
  }, []);

  const resetReading = useCallback(() => {
    timelineRef.current.reset();
    clockRef.current.reset();
    setReading(null);
  }, []);

  useEffect(() => {
    const setupEventListeners = async () => {
      const unlistenShow = await listen("show-overlay", async (event) => {
        await syncLanguageFromSettings();
        const settings = await commands.getAppSettings();
        if (settings && settings.status === "ok") {
          setShowCloseButton(settings.data.show_close_button ?? true);
          setHighlightStyle(
            highlightStyleOf(settings.data.word_highlight_style),
          );
          setHighlightColor(
            highlightColorOf(settings.data.word_highlight_color),
          );
        }

        const payload = event.payload as OverlayPayload;
        setAnimate(payload.animate ?? true);

        if (payload.state === "speaking") {
          if (payload.text) {
            setSpokenText(payload.text);
          }
        } else {
          // A new read starts. Its segment may already be here, so only a
          // read that ended is dropped.
          if (timelineRef.current.hasEnded) resetReading();
          setSpokenText("");
          setSpeakingPaused(false);
          setIsTogglingPause(false);
          setContinuing(false);
          setInPlaceRead(null);
        }

        setState(payload.state);

        if (!wasVisibleRef.current) {
          setNoTransition(true);
          setIsVisible(true);
          wasVisibleRef.current = true;
          requestAnimationFrame(() => {
            requestAnimationFrame(() => {
              setNoTransition(false);
            });
          });
        } else {
          setIsVisible(true);
        }
      });

      const unlistenHide = await listen("hide-overlay", () => {
        setIsVisible(false);
        setContinuing(false);
        wasVisibleRef.current = false;
        setInPlaceRead(null);
        resetReading();
      });

      const unlistenInPlace = await events.inPlaceHighlight.listen((event) => {
        const { read_id, active } = event.payload;
        setInPlaceRead((current) =>
          active ? read_id : current === read_id ? null : current,
        );
      });

      const unlistenSegment = await events.readingSegment.listen((event) => {
        const timeline = timelineRef.current;
        if (event.payload.read_id !== timeline.read) clockRef.current.reset();
        timeline.addSegment(event.payload);
        refreshReading();
      });

      const unlistenChunk = await events.readingChunk.listen((event) => {
        if (timelineRef.current.addChunk(event.payload)) refreshReading();
      });

      const unlistenProgress = await events.readingProgress.listen((event) => {
        if (event.payload.read_id !== timelineRef.current.read) return;
        clockRef.current.tick(event.payload, performance.now());
        refreshReading();
      });

      const unlistenEnded = await events.readingEnded.listen((event) => {
        timelineRef.current.end(event.payload.read_id);
      });

      // A change in Settings restyles a read in progress.
      const unlistenSettings = await listen<{
        setting: string;
        value: unknown;
      }>("settings-changed", (event) => {
        const { setting, value } = event.payload ?? {};
        if (setting === "word_highlight_style") {
          setHighlightStyle(highlightStyleOf(value));
        } else if (setting === "word_highlight_color") {
          setHighlightColor(highlightColorOf(value));
        }
      });

      const unlistenText = await listen<string>("overlay-text", (event) => {
        setSpokenText(event.payload);
      });

      const unlistenContinuation = await listen<boolean>(
        "tts-continuation",
        (event) => {
          setContinuing(event.payload);
        },
      );

      const unlistenPauseState = await listen<boolean>(
        "tts-pause-state",
        (event) => {
          setSpeakingPaused(event.payload);
        },
      );

      return () => {
        unlistenShow();
        unlistenHide();
        unlistenInPlace();
        unlistenText();
        unlistenSettings();
        unlistenSegment();
        unlistenChunk();
        unlistenProgress();
        unlistenEnded();
        unlistenContinuation();
        unlistenPauseState();
      };
    };

    let cleanup: (() => void) | undefined;
    let disposed = false;
    setupEventListeners().then((unlisten) => {
      if (disposed) unlisten();
      else cleanup = unlisten;
    });
    return () => {
      disposed = true;
      cleanup?.();
    };
  }, [refreshReading, resetReading]);

  // Follows the clock between ticks, only while the overlay is on screen.
  const isSpeaking = state === "speaking";
  // Only the controls while the highlight is drawn in place. The text comes
  // back as soon as the backend falls back to it.
  const compact =
    isSpeaking &&
    inPlaceRead !== null &&
    (reading === null || reading.segment.read_id === inPlaceRead);
  const following = isVisible && isSpeaking && reading !== null && !compact;
  useEffect(() => {
    if (!following) return;
    let frame = 0;
    const step = () => {
      if (document.visibilityState === "visible") refreshReading();
      frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [following, refreshReading]);

  // Keeps the line being read as the second of the three visible lines.
  // The anchor is the timed word, lit or not (word highlighting off still
  // follows it). Between two words of the same sentence it stays on the
  // last one, so a long sentence does not scroll back to its start at every
  // pause. With no timed word, it is the sentence.
  const scrollRef = useRef<HTMLDivElement>(null);
  const [scrollLines, setScrollLines] = useState(0);
  const lastWordRef = useRef<{
    segment: string;
    sentence: number;
    word: number;
  } | null>(null);
  const anchorRef = useRef<number | null>(null);
  const segmentKey = reading
    ? `${reading.segment.read_id}:${reading.segment.segment}`
    : null;

  const measureScroll = useCallback(() => {
    const scroll = scrollRef.current;
    if (!scroll) return;
    const lineHeight = parseFloat(getComputedStyle(scroll).lineHeight) || 19;
    const totalLines = Math.round(scroll.scrollHeight / lineHeight);
    const maxLines = Math.max(0, totalLines - VISIBLE_LINES);
    const anchor = anchorRef.current;
    const top = anchor === null ? null : offsetTop(scroll, anchor);
    const line =
      top === null ? 0 : Math.floor((top + lineHeight / 2) / lineHeight);
    setScrollLines(Math.min(Math.max(line - 1, 0), maxLines));
  }, []);

  useLayoutEffect(() => {
    const active = reading?.active ?? null;
    const sentence = active?.sentence ?? null;
    const follow = active?.follow ?? null;
    const last = lastWordRef.current;
    let anchor: number | null = sentence?.start ?? null;
    if (follow !== null) {
      anchor = follow;
      if (sentence && segmentKey) {
        lastWordRef.current = {
          segment: segmentKey,
          sentence: sentence.start,
          word: follow,
        };
      }
    } else if (
      sentence &&
      last &&
      last.segment === segmentKey &&
      last.sentence === sentence.start
    ) {
      anchor = last.word;
    }
    anchorRef.current = anchor;
    measureScroll();
  }, [reading, segmentKey, measureScroll]);

  // The text reflows while the overlay widens from the processing state, or
  // when the window changes size: measure again then.
  const hasReading = reading !== null;
  useEffect(() => {
    const scroll = scrollRef.current;
    if (!scroll) return;
    let width = scroll.clientWidth;
    const ro = new ResizeObserver(() => {
      if (scroll.clientWidth !== width) {
        width = scroll.clientWidth;
        measureScroll();
      }
    });
    ro.observe(scroll);
    return () => ro.disconnect();
  }, [hasReading, measureScroll]);

  const togglePause = async () => {
    if (isTogglingPause) {
      return;
    }
    setIsTogglingPause(true);
    try {
      const result = await commands.toggleTtsPause();
      if (result.status === "ok") {
        setSpeakingPaused(result.data);
      }
    } finally {
      setIsTogglingPause(false);
    }
  };

  // Both content layers are always rendered. The outer div's CSS class
  // (processing-state / speaking-state) drives the size transition.
  // Each content layer cross-fades via its own opacity transition — the
  // processing content fades out while the box expands, and the speaking
  // content fades in once the box has reached its full width.

  return (
    <div
      ref={overlayRef}
      dir={direction}
      className={`speaking-overlay ${state}-state ${compact ? "in-place" : ""} ${isVisible ? "fade-in" : ""} ${speakingPaused ? "paused" : ""} ${noTransition || !animate ? "no-transition" : ""}`}
    >
      {showCloseButton && (
        <button
          type="button"
          className="mac-close-button"
          onClick={() => commands.cancelOperation()}
          title={t("overlay.close")}
          aria-label="Close"
        />
      )}

      <div
        className={`overlay-layer processing-layer ${!isSpeaking ? "active" : ""}`}
      >
        <div className="overlay-left">
          <SpeakingIcon width={24} height={24} />
        </div>
        <div className="overlay-middle">
          <div className="status-text">
            {t("overlay.processing", { defaultValue: "Processing..." })}
          </div>
        </div>
      </div>

      <div
        className={`overlay-layer speaking-layer ${isSpeaking ? "active" : ""}`}
      >
        <div className="speaking-content">
          <div className="speaking-text-section">
            {reading ? (
              <div className="reading-lines">
                <div
                  ref={scrollRef}
                  className="reading-scroll"
                  style={{
                    transform: `translateY(calc(${-scrollLines} * var(--reading-line-height)))`,
                  }}
                >
                  <HighlightedText
                    key={segmentKey ?? undefined}
                    text={reading.segment.display_text}
                    sentence={reading.active?.sentence ?? null}
                    word={reading.active?.word ?? null}
                    wordHighlight={reading.segment.word_highlight}
                    highlightStyle={highlightStyle}
                    highlightColor={highlightColor}
                    surface="dark"
                  />
                </div>
              </div>
            ) : (
              <span className="speaking-text">{spokenText}</span>
            )}
            {continuing && (
              <span className="continuing-label">
                {t("overlay.continuing")}
              </span>
            )}
          </div>
          <div className="speaking-controls">
            <div className="waveform-bars">
              <div className="waveform-bar" />
              <div className="waveform-bar" />
              <div className="waveform-bar" />
              <div className="waveform-bar" />
              <div className="waveform-bar" />
            </div>
            <button
              type="button"
              className="speaking-toggle-button"
              onClick={togglePause}
              disabled={isTogglingPause}
              title={speakingPaused ? "Resume" : "Pause"}
              aria-label={speakingPaused ? "Resume playback" : "Pause playback"}
            >
              {speakingPaused ? (
                <Play size={16} fill="currentColor" />
              ) : (
                <Pause size={16} fill="currentColor" />
              )}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};

/**
 * Top of the character at `offset` (UTF-16) in the lit text inside
 * `container`, relative to the container, or null when it is not there.
 */
function offsetTop(container: HTMLElement, offset: number): number | null {
  const runs = container.querySelectorAll<HTMLElement>("[data-start]");
  let run: HTMLElement | null = null;
  for (const candidate of runs) {
    if (Number(candidate.dataset.start) <= offset) run = candidate;
    else break;
  }
  const text = run?.firstChild;
  if (!run || !text || text.nodeType !== Node.TEXT_NODE) return null;
  const within = Math.min(
    offset - Number(run.dataset.start),
    text.textContent?.length ?? 0,
  );
  const range = document.createRange();
  range.setStart(text, within);
  range.setEnd(text, Math.min(within + 1, text.textContent?.length ?? 0));
  const rect = range.getClientRects()[0] ?? run.getClientRects()[0];
  if (!rect) return null;
  return rect.top - container.getBoundingClientRect().top;
}

export default SpeakingOverlay;
