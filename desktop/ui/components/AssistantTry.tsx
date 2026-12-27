import { useId, useState } from "react";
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

// A text the way the AI would leave it, without reading or typing anything.
export function AssistantTry({
  use,
  sample,
}: {
  use: AssistantUse;
  sample: string;
}) {
  const { t, i18n } = useTranslation();
  const id = useId();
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
    <SettingsRow
      stacked
      label={<label htmlFor={id}>{t("desktop.assistant.try", "Try it")}</label>}
    >
      <div className="flex flex-col gap-3">
        <Textarea
          id={id}
          rows={2}
          value={text}
          onChange={(event) => setText(event.target.value)}
        />
        <div className="flex items-center gap-3">
          <Button
            variant="secondary"
            size="sm"
            disabled={isAsking || !text.trim()}
            onClick={() => void ask()}
          >
            {isAsking
              ? t("desktop.assistant.asking", "Asking…")
              : t("desktop.assistant.seeResult", "See how it comes out")}
          </Button>
          {answer && "seconds" in answer && (
            <span className="text-text-muted text-xs">
              {`${answer.seconds.toLocaleString(i18n.language, {
                maximumFractionDigits: 1,
              })} s`}
            </span>
          )}
        </div>
        <div aria-live="polite">
          {answer && "text" in answer && (
            <p className="bg-bg-tertiary text-text-primary rounded-md px-3 py-2 text-sm whitespace-pre-wrap">
              {answer.text}
            </p>
          )}
          {answer && "error" in answer && (
            <p className="text-error text-sm">{errorText(answer.error)}</p>
          )}
        </div>
      </div>
    </SettingsRow>
  );
}
