import { X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { commands } from "@/desktop/bindings.gen";
import { useBackend } from "@/desktop/lib/backend";
import { isSafeShortcut, shortcutOf } from "@/desktop/lib/keys";
import { isSetUp } from "@/desktop/lib/services";
import { Shortcut } from "./Shortcut";

// Shows a shortcut and records another one: the next keys pressed become it.
export function ShortcutField({
  keys,
  onChange,
  onClear,
}: {
  keys: string | null;
  onChange: (keys: string) => void;
  // For one the app works without.
  onClear?: () => void;
}) {
  const { t } = useTranslation();
  const { info, settings, status } = useBackend();
  // The app's other shortcuts, which this one cannot repeat.
  const others = [
    settings.reading.shortcut,
    settings.reading.pauseShortcut,
    settings.reading.screenShortcut,
    settings.dictation.shortcut,
    // It is free until there is a service.
    isSetUp(settings.assistant) ? settings.dictation.tidy.shortcut : null,
  ].filter((other) => other !== null && other !== keys);
  const [isRecording, setIsRecording] = useState(false);
  const [problem, setProblem] = useState<"plain" | "repeated" | null>(null);
  const answer = useRef({ others, onChange });
  answer.current = { others, onChange };

  useEffect(() => {
    if (!isRecording) return;
    // The shortcuts in use would act instead of reaching the window.
    void commands.shortcutsSuspend(true);
    const stop = () => setIsRecording(false);
    const press = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.code === "Escape") return stop();
      const next = shortcutOf(event, info.platform === "macos");
      if (!next) return;
      if (!isSafeShortcut(next)) return setProblem("plain");
      if (answer.current.others.includes(next)) return setProblem("repeated");
      answer.current.onChange(next);
      stop();
    };
    window.addEventListener("keydown", press, true);
    window.addEventListener("blur", stop);
    return () => {
      window.removeEventListener("keydown", press, true);
      window.removeEventListener("blur", stop);
      void commands.shortcutsSuspend(false);
    };
  }, [isRecording, info.platform]);

  const hint = {
    plain:
      info.platform === "macos"
        ? t(
            "desktop.shortcut.plain",
            "That key won't work alone. Try it with Control or Option.",
          )
        : t(
            "desktop.shortcut.plainCtrl",
            "That key won't work alone. Try it with Ctrl or Alt.",
          ),
    repeated: t(
      "desktop.shortcut.repeated",
      "audie already uses this shortcut. Choose another.",
    ),
  };
  const isRefused = keys !== null && status.refusedShortcuts.includes(keys);
  return (
    <div className="flex flex-col gap-1.5 @lg:items-end">
      <div className="flex items-center gap-3">
        {isRecording ? (
          <span role="status" className="text-text-secondary text-sm">
            {t("desktop.shortcut.recording", "Press the new keys")}
          </span>
        ) : (
          keys && <Shortcut keys={keys} />
        )}
        <Button
          variant="secondary"
          size="sm"
          onClick={() => {
            setProblem(null);
            setIsRecording(!isRecording);
          }}
        >
          {isRecording
            ? t("desktop.shortcut.cancel", "Cancel")
            : keys
              ? t("desktop.shortcut.change", "Change shortcut")
              : t("desktop.shortcut.choose", "Set shortcut")}
        </Button>
        {keys && onClear && !isRecording && (
          <Button
            variant="ghost"
            size="sm"
            aria-label={t("desktop.shortcut.clear", "Remove shortcut")}
            onClick={onClear}
          >
            <X aria-hidden="true" />
          </Button>
        )}
      </div>
      {isRecording && problem && (
        <p role="alert" className="text-error text-xs">
          {hint[problem]}
        </p>
      )}
      {!isRecording && isRefused && (
        <p role="alert" className="text-error text-xs">
          {t(
            "desktop.shortcut.refused",
            "Another app uses this shortcut. Choose another.",
          )}
        </p>
      )}
    </div>
  );
}
