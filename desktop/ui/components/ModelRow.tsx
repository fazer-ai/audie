import { Check, Download, Trash2, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Badge } from "@/client/components/Badge";
import { Button } from "@/client/components/Button";
import { SettingsRow } from "@/client/components/SettingsSection";
import {
  commands,
  type Model_Serialize as Model,
} from "@/desktop/bindings.gen";
import { errorText } from "@/desktop/lib/errors";
import { languageName } from "@/desktop/lib/language";
import { useAction } from "@/desktop/lib/useAction";

const LANGUAGES_SHOWN = 3;

// A model that can be downloaded: what it is, how far the download is, and what can be done now.
// With a `title` the row is short, for the first steps: what the model is for, its name and its size.
export function ModelRow({ model, title }: { model: Model; title?: string }) {
  const { t, i18n } = useTranslation();
  const { run, isRunning } = useAction();
  const { id, name, state } = model;
  const size = new Intl.NumberFormat(i18n.language, {
    style: "unit",
    unit: model.sizeMb >= 1000 ? "gigabyte" : "megabyte",
    maximumFractionDigits: 1,
  }).format(model.sizeMb >= 1000 ? model.sizeMb / 1000 : model.sizeMb);
  const languages =
    model.languages.length > LANGUAGES_SHOWN
      ? t("desktop.models.languages", "{{count}} languages", {
          count: model.languages.length,
        })
      : model.languages
          .map((code) => languageName(code, i18n.language))
          .join(", ");
  return (
    <SettingsRow
      label={
        <span className="flex flex-wrap items-center gap-2">
          {title ?? name}
          {!title && model.recommended && (
            <Badge>{t("desktop.models.recommended", "Recommended")}</Badge>
          )}
        </span>
      }
      description={
        <>
          {(title ? [name, size] : [languages, size, model.license]).join(
            " · ",
          )}
          {!title && (
            <span className="text-text-muted mt-0.5 block text-xs">
              {model.credit}
            </span>
          )}
          {state.kind === "available" && state.error && (
            <span role="alert" className="text-error mt-1 block">
              {errorText(state.error)}
            </span>
          )}
        </>
      }
    >
      {state.kind === "available" && (
        <Button
          variant={model.recommended ? "primary" : "secondary"}
          loading={isRunning}
          onClick={() => void run(() => commands.modelDownload(id))}
        >
          <Download aria-hidden="true" />
          {state.error
            ? t("desktop.models.retry", "Try again")
            : t("desktop.models.download", "Download")}
        </Button>
      )}
      {(state.kind === "downloading" || state.kind === "verifying") && (
        <div className="flex items-center gap-3">
          <Progress
            label={name}
            percent={state.kind === "downloading" ? state.percent : null}
          />
          <Button
            variant="ghost"
            aria-label={t("desktop.models.cancel", "Cancel the download")}
            onClick={() => void run(() => commands.modelCancel(id))}
          >
            <X aria-hidden="true" />
          </Button>
        </div>
      )}
      {state.kind === "installed" && (
        <div className="flex items-center gap-2">
          <span className="text-success flex items-center gap-1.5 text-sm font-medium">
            <Check className="size-4" aria-hidden="true" />
            {t("desktop.models.installed", "Downloaded")}
          </span>
          {!title && (
            <Button
              variant="ghost"
              loading={isRunning}
              aria-label={t("desktop.models.removeNamed", "Remove {{name}}", {
                name,
              })}
              title={t("desktop.models.remove", "Remove")}
              onClick={() => void run(() => commands.modelRemove(id))}
            >
              <Trash2 aria-hidden="true" />
            </Button>
          )}
        </div>
      )}
    </SettingsRow>
  );
}

// `percent` is null while the bytes are being checked.
function Progress({
  label,
  percent,
}: {
  label: string;
  percent: number | null;
}) {
  const { t, i18n } = useTranslation();
  return (
    <div className="flex w-40 flex-col gap-1">
      <progress
        aria-label={label}
        className="accent-accent-solid h-1.5 w-full"
        max={100}
        value={percent ?? undefined}
      />
      <span className="text-text-muted text-xs tabular-nums">
        {percent === null
          ? t("desktop.models.verifying", "Checking the file")
          : (percent / 100).toLocaleString(i18n.language, {
              style: "percent",
            })}
      </span>
    </div>
  );
}
