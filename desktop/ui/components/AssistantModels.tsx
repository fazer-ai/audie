import { RefreshCw } from "lucide-react";
import { useCallback, useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { Input } from "@/client/components/Input";
import { Select } from "@/client/components/Select";
import { SettingsRow } from "@/client/components/SettingsSection";
import { type AppError, commands } from "@/desktop/bindings.gen";
import { errorText, toAppError } from "@/desktop/lib/errors";
import { canChat, serviceAt } from "@/desktop/lib/services";
import { useDraft } from "@/desktop/lib/useDraft";

// A longer list than this is searched, not scrolled.
const SHORT_LIST = 40;

// The model of the dictations, which is the one of everything, and another one for the readings if the
// person wants. The list is what the service answers. Before it can be asked, only the suggestions.
export function AssistantModels({
  address,
  canAsk,
  model,
  readingModel,
  onChange,
}: {
  address: string;
  canAsk: boolean;
  model: string;
  readingModel: string | null;
  onChange: (next: { model?: string; readingModel?: string | null }) => void;
}) {
  const { t } = useTranslation();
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
    if (canAsk) void load();
  }, [canAsk, load]);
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
    if (first && !model) onChange({ model: first });
  }, [first]);
  return (
    <>
      <ModelRow
        label={t("desktop.assistant.model", "Model")}
        description={
          canAsk
            ? t(
                "desktop.assistant.modelHint",
                "A small and fast one is enough, and the text comes out sooner.",
              )
            : t(
                "desktop.assistant.modelsAfterKey",
                "Save the key to see every model of your account.",
              )
        }
        none={t("desktop.assistant.chooseModel", "Choose a model")}
        value={model}
        suggested={suggested}
        others={others}
        onChange={(model) => onChange({ model })}
      >
        {error && (
          <div className="flex flex-col items-start gap-2">
            <p role="alert" className="text-error text-sm">
              {errorText(error)}
            </p>
            <Button variant="ghost" size="sm" onClick={() => void load()}>
              <RefreshCw aria-hidden="true" />
              {t("desktop.assistant.tryAgain", "Look for the models again")}
            </Button>
          </div>
        )}
      </ModelRow>
      <ModelRow
        label={t("desktop.assistant.readingModel", "Model for reading")}
        description={t(
          "desktop.assistant.readingModelHint",
          "A dictation asks for a fast one. A reading can wait for a better one.",
        )}
        none={t("desktop.assistant.sameModel", "The same")}
        value={readingModel ?? ""}
        suggested={suggested}
        others={others}
        onChange={(name) => onChange({ readingModel: name || null })}
      />
    </>
  );
}

function ModelRow({
  label,
  description,
  none,
  value,
  suggested,
  others,
  onChange,
  children,
}: {
  label: string;
  description: string;
  // What no model at all is called.
  none: string;
  value: string;
  suggested: readonly string[];
  others: string[];
  onChange: (model: string) => void;
  children?: React.ReactNode;
}) {
  const { t } = useTranslation();
  const id = useId();
  const [search, setSearch] = useState("");
  const hasList = suggested.length + others.length > 0;
  const [isTyping, setIsTyping] = useState(false);
  const field = useDraft(value, (name) => onChange(name.trim()));
  const wanted = search.trim().toLowerCase();
  const found = others.filter((name) => name.toLowerCase().includes(wanted));
  const isKnown = suggested.includes(value) || found.includes(value);
  return (
    <SettingsRow
      stacked
      label={<label htmlFor={id}>{label}</label>}
      description={description}
    >
      <div className="flex flex-col items-start gap-2">
        {hasList && !isTyping ? (
          <div className="flex w-full flex-wrap gap-2">
            {others.length > SHORT_LIST && (
              <Input
                type="search"
                value={search}
                onChange={(event) => setSearch(event.target.value)}
                placeholder={t(
                  "desktop.assistant.searchModel",
                  "Filter the {{count}} models",
                  { count: others.length },
                )}
                aria-label={t("desktop.assistant.search", "Filter: {{label}}", {
                  label,
                })}
                containerClassName="min-w-40 flex-1"
              />
            )}
            <div className="min-w-56 flex-1">
              <Select
                id={id}
                value={value}
                onChange={(event) => onChange(event.target.value)}
              >
                <option value="">{none}</option>
                {value && !isKnown && <option value={value}>{value}</option>}
                <Group
                  label={t("desktop.assistant.suggested", "Suggested")}
                  names={suggested}
                />
                <Group
                  label={t("desktop.assistant.allModels", "All the others")}
                  names={found}
                />
              </Select>
            </div>
          </div>
        ) : (
          <Input
            id={id}
            spellCheck={false}
            autoComplete="off"
            placeholder={none}
            {...field}
          />
        )}
        {children}
        {hasList && (
          <Button
            variant="ghost"
            size="sm"
            onClick={() => setIsTyping(!isTyping)}
          >
            {isTyping
              ? t("desktop.assistant.pickModel", "Pick from the list")
              : t("desktop.assistant.typeModel", "Type the name")}
          </Button>
        )}
      </div>
    </SettingsRow>
  );
}

function Group({ label, names }: { label: string; names: readonly string[] }) {
  if (names.length === 0) return null;
  return (
    <optgroup label={label}>
      {names.map((name) => (
        <option key={name} value={name}>
          {name}
        </option>
      ))}
    </optgroup>
  );
}
