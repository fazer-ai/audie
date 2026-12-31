import { LoaderCircle, Sparkles, Square, Volume2 } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { SettingsRow } from "@/client/components/SettingsSection";
import { Textarea } from "@/client/components/Textarea";
import {
  type AppError,
  type AssistantUse,
  commands,
} from "@/desktop/bindings.gen";
import { errorText, toAppError } from "@/desktop/lib/errors";
import { useAction } from "@/desktop/lib/useAction";

// A text before and after the AI. Nothing is typed, and it is read aloud only when the person asks.
export function AssistantTry({
  use,
  title,
  sample,
}: {
  use: AssistantUse;
  title: string;
  sample: string;
}) {
  const { t, i18n } = useTranslation();
  const beforeId = useId();
  const afterId = useId();
  const [text, setText] = useState(sample);
  const [isAsking, setIsAsking] = useState(false);
  const [answer, setAnswer] = useState<
    { text: string; seconds: number } | { error: AppError } | null
  >(null);
  const ask = async () => {
    setIsAsking(true);
    setAnswer(null);
    const start = performance.now();
    try {
      const answered = await commands.assistantTry(use, text);
      const seconds = (performance.now() - start) / 1000;
      setAnswer({ text: answered, seconds });
    } catch (thrown) {
      setAnswer({ error: toAppError(thrown) });
    } finally {
      setIsAsking(false);
    }
  };
  return (
    <SettingsRow stacked label={title}>
      <div className="flex flex-col items-start gap-3">
        <div className="grid w-full gap-3 @lg:grid-cols-2">
          <div className="flex min-w-0 flex-col gap-1">
            <label htmlFor={beforeId} className="text-text-secondary text-sm">
              {t("desktop.assistant.testInput", "Your text")}
            </label>
            <Textarea
              id={beforeId}
              className="block h-40 resize-none"
              value={text}
              onChange={(event) => setText(event.target.value)}
            />
          </div>
          <div className="flex min-w-0 flex-col gap-1">
            <div className="text-text-secondary flex justify-between gap-2 text-sm">
              <span id={afterId}>
                {t("desktop.assistant.testOutput", "Result")}
              </span>
              {answer && "seconds" in answer && (
                <span className="text-text-muted tabular-nums">
                  {`${answer.seconds.toLocaleString(i18n.language, {
                    maximumFractionDigits: 1,
                  })} s`}
                </span>
              )}
            </div>
            <section
              aria-labelledby={afterId}
              aria-live="polite"
              // biome-ignore lint/a11y/noNoninteractiveTabindex: the keyboard scrolls a long answer
              tabIndex={0}
              className="bg-accent-soft text-text-primary focus-visible:ring-accent-solid h-40 overflow-y-auto rounded-md px-3 py-2 text-sm wrap-anywhere whitespace-pre-wrap focus-visible:ring-2 focus-visible:outline-none"
            >
              {isAsking && (
                <LoaderCircle
                  aria-hidden="true"
                  className="text-text-muted size-4 animate-spin"
                />
              )}
              {!isAsking && !answer && (
                <span className="text-text-muted">
                  {t(
                    "desktop.assistant.testEmpty",
                    "The result will appear here.",
                  )}
                </span>
              )}
              {answer && "text" in answer && answer.text}
              {answer && "error" in answer && (
                <span className="text-error">{errorText(answer.error)}</span>
              )}
            </section>
          </div>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button
            variant="secondary"
            size="sm"
            disabled={isAsking || !text.trim()}
            onClick={() => void ask()}
          >
            <Sparkles aria-hidden="true" />
            {isAsking
              ? t("desktop.assistant.testRunning", "Waiting for response")
              : t("desktop.assistant.testRun", "Test")}
          </Button>
          {use === "reading" && answer && "text" in answer && (
            <Listen text={answer.text} />
          )}
        </div>
      </div>
    </SettingsRow>
  );
}

// Reads a text aloud, and stops when asked to or when there is no button left to ask with.
function Listen({ text }: { text: string }) {
  const { t } = useTranslation();
  const { run, isRunning } = useAction();
  const [isSpeaking, setIsSpeaking] = useState(false);
  useEffect(() => () => void commands.previewStop(), []);
  const listen = async () => {
    // The voice can take some seconds to make the first sound.
    await run(async () => {
      await commands.textPreview(text);
      setIsSpeaking(true);
      await commands.previewEnd();
    });
    setIsSpeaking(false);
  };
  if (isSpeaking) {
    return (
      <Button
        variant="secondary"
        size="sm"
        onClick={() => void commands.previewStop()}
      >
        <Square aria-hidden="true" className="fill-current" />
        {t("desktop.tray.stop", "Stop reading")}
      </Button>
    );
  }
  return (
    <Button
      variant="secondary"
      size="sm"
      disabled={isRunning}
      onClick={() => void listen()}
    >
      <Volume2 aria-hidden="true" />
      {isRunning
        ? t("desktop.bar.preparing", "Loading voice")
        : t("desktop.before.testListen", "Listen")}
    </Button>
  );
}
