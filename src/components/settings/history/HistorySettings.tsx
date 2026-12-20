import React, { useState, useEffect, useCallback, useRef } from "react";
import { useTranslation } from "react-i18next";
import { AudioPlayer, type AudioPlayerHandle } from "../../ui/AudioPlayer";
import { Button } from "../../ui/Button";
import { Copy, Star, Check, Trash2, FolderOpen } from "lucide-react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { readFile } from "@tauri-apps/plugin-fs";
import { commands, type HistoryEntry, type HistoryTimeline } from "@/bindings";
import { formatDateTime } from "@/utils/dateFormat";
import { useOsType } from "@/hooks/useOsType";
import { useSettings } from "@/hooks/useSettings";
import { useReadingSurface } from "@/hooks/useReadingSurface";
import {
  highlightColorOf,
  highlightStyleOf,
} from "@/lib/reading/highlightStyle";
import { HighlightedText } from "@/components/reading/HighlightedText";
import { sameReading, type ActiveReading } from "@/lib/reading/timeline";
import {
  historyReadingAt,
  prepareHistoryTimeline,
  secondsAtOffset,
} from "./historyHighlight";

/**
 * What the history commands answer when the history database could not be
 * opened at startup (HISTORY_UNAVAILABLE in src-tauri/src/commands/
 * history.rs). Reading aloud still works without it.
 */
export const HISTORY_UNAVAILABLE = "history-unavailable";

interface OpenHistoryButtonProps {
  onClick: () => void;
  label: string;
}

const OpenHistoryButton: React.FC<OpenHistoryButtonProps> = ({
  onClick,
  label,
}) => (
  <Button
    onClick={onClick}
    variant="secondary"
    size="sm"
    className="flex items-center gap-2"
    title={label}
  >
    <FolderOpen className="w-4 h-4" />
    <span>{label}</span>
  </Button>
);

export const HistorySettings: React.FC = () => {
  const { t } = useTranslation();
  const osType = useOsType();
  const [historyEntries, setHistoryEntries] = useState<HistoryEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [unavailable, setUnavailable] = useState(false);

  // Loads can answer out of order (one per update event): only the newest
  // one applies.
  const loads = useRef(0);
  const loadHistoryEntries = useCallback(async () => {
    const load = ++loads.current;
    try {
      const result = await commands.getHistoryEntries();
      if (load !== loads.current) {
        return;
      }
      if (result.status === "ok") {
        setHistoryEntries(result.data);
        setUnavailable(false);
      } else {
        console.error("Failed to load history entries:", result.error);
        setUnavailable(result.error === HISTORY_UNAVAILABLE);
      }
    } catch (error) {
      console.error("Failed to load history entries:", error);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    // The update events are heard before the entries are read: an update
    // in between would be lost.
    const setupListener = async () => {
      const unlisten = await listen("history-updated", () => {
        loadHistoryEntries();
      });
      loadHistoryEntries();
      return unlisten;
    };

    const unlistenPromise = setupListener();

    return () => {
      unlistenPromise.then((unlisten) => {
        if (unlisten) {
          unlisten();
        }
      });
    };
  }, [loadHistoryEntries]);

  const toggleSaved = async (id: number) => {
    try {
      await commands.toggleHistoryEntrySaved(id);
      // No need to reload here - the event listener will handle it
    } catch (error) {
      console.error("Failed to toggle saved status:", error);
    }
  };

  const copyToClipboard = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
    } catch (error) {
      console.error("Failed to copy to clipboard:", error);
    }
  };

  const getAudioUrl = useCallback(
    async (fileName: string) => {
      try {
        const result = await commands.getAudioFilePath(fileName);
        if (result.status === "ok") {
          if (osType === "linux") {
            const fileData = await readFile(result.data);
            const blob = new Blob([fileData], { type: "audio/wav" });

            return URL.createObjectURL(blob);
          }

          return convertFileSrc(result.data, "asset");
        }
        return null;
      } catch (error) {
        console.error("Failed to get audio file path:", error);
        return null;
      }
    },
    [osType],
  );

  const deleteAudioEntry = async (id: number) => {
    try {
      await commands.deleteHistoryEntry(id);
    } catch (error) {
      console.error("Failed to delete audio entry:", error);
      throw error;
    }
  };

  const openHistoryFolder = async () => {
    try {
      await commands.openHistoryFolder();
    } catch (error) {
      console.error("Failed to open history folder:", error);
    }
  };

  if (loading) {
    return (
      <div className="max-w-3xl w-full mx-auto space-y-6">
        <div className="space-y-2">
          <div className="px-4 flex items-center justify-between">
            <div>
              <h2 className="text-xs font-medium text-mid-gray uppercase tracking-wide">
                {t("settings.history.title")}
              </h2>
            </div>
            <OpenHistoryButton
              onClick={openHistoryFolder}
              label={t("settings.history.openFolder")}
            />
          </div>
          <div className="bg-background border border-mid-gray/20 rounded-lg overflow-visible">
            <div className="px-4 py-3 text-center text-text/60">
              {t("settings.history.loading")}
            </div>
          </div>
        </div>
      </div>
    );
  }

  if (historyEntries.length === 0) {
    return (
      <div className="max-w-3xl w-full mx-auto space-y-6">
        <div className="space-y-2">
          <div className="px-4 flex items-center justify-between">
            <div>
              <h2 className="text-xs font-medium text-mid-gray uppercase tracking-wide">
                {t("settings.history.title")}
              </h2>
            </div>
            {!unavailable && (
              <OpenHistoryButton
                onClick={openHistoryFolder}
                label={t("settings.history.openFolder")}
              />
            )}
          </div>
          <div className="bg-background border border-mid-gray/20 rounded-lg overflow-visible">
            <div className="px-4 py-3 text-center text-text/60">
              {unavailable
                ? t("settings.history.unavailable")
                : t("settings.history.empty")}
            </div>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="max-w-3xl w-full mx-auto space-y-6">
      <div className="space-y-2">
        <div className="px-4 flex items-center justify-between">
          <div>
            <h2 className="text-xs font-medium text-mid-gray uppercase tracking-wide">
              {t("settings.history.title")}
            </h2>
          </div>
          <OpenHistoryButton
            onClick={openHistoryFolder}
            label={t("settings.history.openFolder")}
          />
        </div>
        <div className="bg-background border border-mid-gray/20 rounded-lg overflow-visible">
          <div className="divide-y divide-mid-gray/20">
            {historyEntries.map((entry) => (
              <HistoryEntryComponent
                key={entry.id}
                entry={entry}
                onToggleSaved={() => toggleSaved(entry.id)}
                onCopyText={() => copyToClipboard(entry.transcription_text)}
                getAudioUrl={getAudioUrl}
                deleteAudio={deleteAudioEntry}
              />
            ))}
          </div>
        </div>
      </div>
    </div>
  );
};

interface HistoryEntryProps {
  entry: HistoryEntry;
  onToggleSaved: () => void;
  onCopyText: () => void;
  getAudioUrl: (fileName: string) => Promise<string | null>;
  deleteAudio: (id: number) => Promise<void>;
}

/**
 * Colors of the lit text on the settings surface, light or dark (the
 * defaults of HighlightedText.css fit the overlay's dark surface). An
 * underlined word keeps the theme's text color. The word's own colors come
 * from the chosen style and color on the theme's surface.
 */
const HISTORY_HIGHLIGHT_STYLE = {
  "--reading-word-color": "var(--color-text)",
  "--reading-before-opacity": "0.6",
} as React.CSSProperties;

/**
 * The saved timeline of a history entry, or null while it loads and when
 * the entry has none.
 */
function useHistoryTimeline(fileName: string): HistoryTimeline | null {
  const [timeline, setTimeline] = useState<HistoryTimeline | null>(null);
  useEffect(() => {
    let current = true;
    setTimeline(null);
    commands
      .getHistoryTimeline(fileName)
      .then((loaded) => {
        if (current)
          setTimeline(loaded ? prepareHistoryTimeline(loaded) : null);
      })
      .catch((error) => {
        console.error("Failed to load the history timeline:", error);
      });
    return () => {
      current = false;
    };
  }, [fileName]);
  return timeline;
}

/** Whether the person has text selected, so a click ended a selection. */
function hasTextSelection(): boolean {
  const selection = window.getSelection();
  return !!selection && !selection.isCollapsed;
}

const HistoryEntryComponent: React.FC<HistoryEntryProps> = ({
  entry,
  onToggleSaved,
  onCopyText,
  getAudioUrl,
  deleteAudio,
}) => {
  const { t, i18n } = useTranslation();
  const [showCopied, setShowCopied] = useState(false);
  const { getSetting } = useSettings();
  const wordHighlight = getSetting("word_highlight") ?? true;
  const highlightStyle = highlightStyleOf(getSetting("word_highlight_style"));
  const highlightColor = highlightColorOf(getSetting("word_highlight_color"));
  const surface = useReadingSurface();
  const timeline = useHistoryTimeline(entry.file_name);
  const player = useRef<AudioPlayerHandle>(null);
  const [reading, setReading] = useState<ActiveReading | null>(null);
  const seconds = useRef(0);

  // The highlight follows the audio element's currentTime. The state only
  // changes when what is lit changes, not on every frame.
  const light = useCallback(
    (at: number) => {
      const next = timeline
        ? historyReadingAt(timeline, at, wordHighlight)
        : null;
      setReading((previous) => (sameReading(previous, next) ? previous : next));
    },
    [timeline, wordHighlight],
  );

  const handleTimeChange = useCallback(
    (at: number) => {
      seconds.current = at;
      light(at);
    },
    [light],
  );

  // A timeline that loads, or the word setting that changes, relights the
  // current position.
  useEffect(() => {
    light(seconds.current);
  }, [light]);

  // Without word timings (the text was rewritten, or could not be mapped)
  // a click only reaches the start of its sentence, so no word-level hint.
  const hasWords = timeline?.chunks.some((c) => c.words.length > 0) ?? false;

  const handleWordClick = useCallback(
    (offset: number) => {
      if (!timeline || hasTextSelection()) return;
      const at = secondsAtOffset(timeline, offset);
      if (at !== null) player.current?.seek(at);
    },
    [timeline],
  );

  const handleLoadAudio = useCallback(
    () => getAudioUrl(entry.file_name),
    [getAudioUrl, entry.file_name],
  );

  const handleCopyText = () => {
    onCopyText();
    setShowCopied(true);
    setTimeout(() => setShowCopied(false), 2000);
  };

  const handleDeleteEntry = async () => {
    try {
      await deleteAudio(entry.id);
    } catch (error) {
      console.error("Failed to delete entry:", error);
      alert(t("settings.history.deleteError"));
    }
  };

  const formattedDate = formatDateTime(String(entry.timestamp), i18n.language);

  return (
    <div className="px-4 py-2 pb-5 flex flex-col gap-3">
      <div className="flex justify-between items-center">
        <p className="text-sm font-medium">{formattedDate}</p>
        <div className="flex items-center gap-1">
          <button
            onClick={handleCopyText}
            className="text-text/50 hover:text-logo-primary  hover:border-logo-primary transition-colors cursor-pointer"
            title={t("settings.history.copyToClipboard")}
          >
            {showCopied ? (
              <Check width={16} height={16} />
            ) : (
              <Copy width={16} height={16} />
            )}
          </button>
          <button
            onClick={onToggleSaved}
            className={`p-2 rounded-md transition-colors cursor-pointer ${
              entry.saved
                ? "text-logo-primary hover:text-logo-primary/80"
                : "text-text/50 hover:text-logo-primary"
            }`}
            title={
              entry.saved
                ? t("settings.history.unsave")
                : t("settings.history.save")
            }
          >
            <Star
              width={16}
              height={16}
              fill={entry.saved ? "currentColor" : "none"}
            />
          </button>
          <button
            onClick={handleDeleteEntry}
            className="text-text/50 hover:text-logo-primary transition-colors cursor-pointer"
            title={t("settings.history.delete")}
          >
            <Trash2 width={16} height={16} />
          </button>
        </div>
      </div>
      {timeline ? (
        <div className="flex flex-col gap-1 pb-2">
          <p
            className="text-text/90 text-sm select-text cursor-pointer whitespace-pre-wrap"
            style={HISTORY_HIGHLIGHT_STYLE}
            data-testid="history-highlighted-text"
          >
            <HighlightedText
              text={timeline.display_text}
              sentence={reading?.sentence ?? null}
              word={reading?.word ?? null}
              wordHighlight={wordHighlight}
              highlightStyle={highlightStyle}
              highlightColor={highlightColor}
              surface={surface}
              onOffsetClick={handleWordClick}
            />
          </p>
          {hasWords && (
            <p className="text-xs text-text/50">
              {t("settings.history.clickToSeek")}
            </p>
          )}
        </div>
      ) : (
        <p className="italic text-text/90 text-sm pb-2 select-text cursor-text">
          {entry.transcription_text}
        </p>
      )}
      <AudioPlayer
        ref={player}
        onLoadRequest={handleLoadAudio}
        onTimeChange={handleTimeChange}
        className="w-full"
      />
    </div>
  );
};
