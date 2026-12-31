import { Check, LoaderCircle, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { SettingsRow } from "@/client/components/SettingsSection";
import { type AppError, commands } from "@/desktop/bindings.gen";
import { errorText, toAppError } from "@/desktop/lib/errors";
import { canChat, serviceAt } from "@/desktop/lib/services";
import { ModelPicker } from "./ModelPicker";

// Whether the service can be asked for its models. "typeOnly" is a server with no key saved, which may
// not need one: nothing is asked, and the name can be typed.
export type Asking = "wait" | "afterKey" | "typeOnly" | "yes";

// The model of the dictations and the one of the readings, which is the same until the person wants
// another. The list is what the service answers, and its answer also says that the key works.
export function AssistantModels({
  address,
  asking,
  model,
  readingModel,
  onChange,
}: {
  address: string;
  asking: Asking;
  model: string;
  readingModel: string | null;
  onChange: (next: { model?: string; readingModel?: string | null }) => void;
}) {
  const { t } = useTranslation();
  const dictationId = useId();
  const readingId = useId();
  const [listed, setListed] = useState<string[] | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const load = useCallback(async () => {
    setError(null);
    try {
      const names = await commands.assistantModels();
      setListed(names.sort((a, b) => a.localeCompare(b)));
    } catch (thrown) {
      setError(toAppError(thrown));
    }
  }, []);
  useEffect(() => {
    if (asking === "yes") void load();
  }, [asking, load]);
  const suggestions: readonly string[] = serviceAt(address)?.suggested ?? [];
  const suggested = listed
    ? suggestions.filter((name) => listed.includes(name))
    : suggestions;
  const others = (listed ?? []).filter(
    (name) => canChat(name) && !suggested.includes(name),
  );
  // Ready to use as soon as the service answers.
  const first = listed ? suggested[0] : undefined;
  // biome-ignore lint/correctness/useExhaustiveDependencies: only when the list arrives
  useEffect(() => {
    if (!first || model) return;
    onChange({ model: first });
  }, [first]);
  const isLoading =
    asking === "wait" || (asking === "yes" && !listed && !error);
  const field = {
    suggested,
    others,
    disabled: isLoading || asking === "afterKey",
    waiting: isLoading ? (
      <>
        <LoaderCircle
          aria-hidden="true"
          className="size-4 shrink-0 animate-spin"
        />
        <span className="truncate">
          {t("desktop.assistant.loadingModels", "Finding models")}
        </span>
      </>
    ) : asking === "afterKey" ? (
      <span className="truncate">
        {t("desktop.assistant.modelsAfterKey", "Save your key first")}
      </span>
    ) : undefined,
  };
  return (
    <>
      <SettingsRow
        stacked
        labelId={dictationId}
        label={t("desktop.assistant.dictationModel", "Dictation model")}
      >
        <ModelPicker
          {...field}
          aria-labelledby={dictationId}
          none={t("desktop.assistant.chooseModel", "Choose a model")}
          value={model}
          onChange={(model) => {
            onChange({ model });
          }}
        />
        {/* It has its place before the service answers, so that nothing moves when it does. */}
        <div
          aria-live="polite"
          className="mt-2 flex min-h-5 flex-wrap content-start items-center gap-x-3 gap-y-1 text-sm"
        >
          {listed && !error && (
            <span className="text-success flex items-center gap-1.5">
              <Check aria-hidden="true" className="size-4" />
              {t("desktop.assistant.connected", "Service connected")}
            </span>
          )}
          {error && (
            <>
              <span className="text-error">{errorText(error)}</span>
              <Button variant="ghost" size="sm" onClick={() => void load()}>
                <RefreshCw aria-hidden="true" />
                {t("desktop.assistant.tryAgain", "Try again")}
              </Button>
            </>
          )}
        </div>
      </SettingsRow>
      <SettingsRow
        stacked
        labelId={readingId}
        label={t("desktop.assistant.readingModel", "Reading model")}
      >
        <ModelPicker
          {...field}
          aria-labelledby={readingId}
          none={t("desktop.assistant.sameModel", "Same model as Dictation")}
          canChooseNone
          value={readingModel ?? ""}
          onChange={(name) => onChange({ readingModel: name || null })}
        />
      </SettingsRow>
    </>
  );
}
