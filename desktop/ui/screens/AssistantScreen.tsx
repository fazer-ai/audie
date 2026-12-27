import { useCallback, useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { Input } from "@/client/components/Input";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import {
  type AssistantKey,
  commands,
  type Effort,
} from "@/desktop/bindings.gen";
import { AssistantModels } from "@/desktop/components/AssistantModels";
import { AssistantTry } from "@/desktop/components/AssistantTry";
import { SelectRow } from "@/desktop/components/SelectRow";
import { ServicePicker } from "@/desktop/components/ServicePicker";
import { SwitchRow } from "@/desktop/components/SwitchRow";
import { type Settings, useBackend } from "@/desktop/lib/backend";
import { errorText } from "@/desktop/lib/errors";
import { type SectionKey, useNavigate } from "@/desktop/lib/navigation";
import {
  isOnThisComputer,
  isSetUp,
  SERVICES,
  serviceAt,
} from "@/desktop/lib/services";
import { useAction } from "@/desktop/lib/useAction";
import { useDraft } from "@/desktop/lib/useDraft";

const WAITS = [5, 10, 15, 30, 60, 120];

export function AssistantScreen() {
  const { t } = useTranslation();
  const { settings, change } = useBackend();
  const { assistant, reading, dictation } = settings;
  const [isOther, setIsOther] = useState(
    assistant.address !== "" && !serviceAt(assistant.address),
  );
  const [key, setKey] = useState<AssistantKey | null>(null);
  const edit = (next: Partial<Settings["assistant"]>) =>
    change((s) => ({ ...s, assistant: { ...s.assistant, ...next } }));
  // biome-ignore lint/correctness/useExhaustiveDependencies: each address has a key of its own
  const lookForKey = useCallback(async () => {
    setKey(await commands.assistantKey());
  }, [assistant.address]);
  useEffect(() => void lookForKey(), [lookForKey]);

  const service = isOther
    ? "other"
    : (serviceAt(assistant.address)?.id ?? null);
  const serviceId = useId();
  const isLocal = isOnThisComputer(assistant.address);
  const waits = WAITS.includes(assistant.wait)
    ? WAITS
    : [...WAITS, assistant.wait].sort((a, b) => a - b);
  return (
    <>
      <SettingsSection
        title={t("desktop.assistant.service", "AI service")}
        description={t(
          "desktop.assistant.serviceHint",
          "Use your own account in a service, or a model on this computer. audie works without it.",
        )}
      >
        <SettingsRow
          stacked
          labelId={serviceId}
          label={t("desktop.assistant.which", "Service")}
          description={
            service &&
            (isLocal
              ? t(
                  "desktop.assistant.local",
                  "It runs on this computer, and no text leaves it.",
                )
              : t(
                  "desktop.assistant.remote",
                  "The texts you choose to pass through the AI go to this service, under its terms and prices.",
                ))
          }
        >
          <ServicePicker
            aria-labelledby={serviceId}
            value={service}
            onChange={(next) => {
              setIsOther(next === "other");
              const address = SERVICES.find(({ id }) => id === next)?.address;
              void edit({
                address: address ?? "",
                model: "",
                readingModel: null,
              });
            }}
          />
        </SettingsRow>
        {isOther && (
          <AddressRow
            address={assistant.address}
            onChange={(address) => void edit({ address })}
          />
        )}
        {assistant.address !== "" && (
          <KeyRow
            key={assistant.address}
            state={key}
            isOptional={isLocal}
            onSaved={lookForKey}
          />
        )}
        {assistant.address !== "" && (
          <AssistantModels
            // Another address or another key, another list.
            key={`${assistant.address} ${key}`}
            canAsk={key === "saved" || isLocal}
            address={assistant.address}
            model={assistant.model}
            readingModel={assistant.readingModel}
            onChange={(next) => void edit(next)}
          />
        )}
        {isSetUp(assistant) && (
          <AssistantTry
            use="dictation"
            sample={t(
              "desktop.tidy.sample",
              "uh so the meeting is on thursday no wait friday at ten in the morning",
            )}
          />
        )}
      </SettingsSection>
      <SettingsSection title={t("desktop.assistant.uses", "Where to use it")}>
        <SwitchRow
          label={t("desktop.assistant.inReading", "Prepare what will be read")}
          description={<Adjust section="reading" />}
          checked={reading.rewrite.enabled}
          onChange={(enabled) =>
            change((s) => ({
              ...s,
              reading: {
                ...s.reading,
                rewrite: { ...s.reading.rewrite, enabled },
              },
            }))
          }
        />
        <SwitchRow
          label={t("desktop.assistant.inDictation", "Tidy up every dictation")}
          description={<Adjust section="dictation" />}
          checked={dictation.tidy.always}
          onChange={(always) =>
            change((s) => ({
              ...s,
              dictation: {
                ...s.dictation,
                tidy: { ...s.dictation.tidy, always },
              },
            }))
          }
        />
      </SettingsSection>
      <SettingsSection title={t("desktop.assistant.advanced", "Fine tuning")}>
        <SelectRow
          label={t("desktop.assistant.wait", "Longest wait")}
          description={t(
            "desktop.assistant.waitHint",
            "After that, the text goes on without the AI.",
          )}
          value={String(assistant.wait)}
          options={waits.map((seconds) => ({
            value: String(seconds),
            label: t("desktop.assistant.seconds", "{{seconds}} seconds", {
              seconds,
            }),
          }))}
          onChange={(wait) => void edit({ wait: Number(wait) })}
        />
        <SelectRow<Effort>
          label={t("desktop.assistant.effort", "Reasoning")}
          description={t(
            "desktop.assistant.effortHint",
            "For models that think before they answer. Less is faster.",
          )}
          value={assistant.effort}
          options={[
            {
              value: "automatic",
              label: t("desktop.assistant.effortAutomatic", "Automatic"),
            },
            {
              value: "none",
              label: t("desktop.assistant.effortNone", "None"),
            },
            { value: "low", label: t("desktop.assistant.effortLow", "Low") },
            {
              value: "medium",
              label: t("desktop.assistant.effortMedium", "Medium"),
            },
            { value: "high", label: t("desktop.assistant.effortHigh", "High") },
          ]}
          onChange={(effort) => void edit({ effort })}
        />
      </SettingsSection>
    </>
  );
}

function Adjust({ section }: { section: SectionKey }) {
  const { t } = useTranslation();
  const goTo = useNavigate();
  return (
    <button
      type="button"
      onClick={() => goTo(section)}
      className="text-accent hover:underline"
    >
      {section === "reading"
        ? t("desktop.assistant.adjustReading", "Adjust it in Reading")
        : t("desktop.assistant.adjustDictation", "Adjust it in Dictation")}
    </button>
  );
}

function AddressRow({
  address,
  onChange,
}: {
  address: string;
  onChange: (address: string) => void;
}) {
  const { t } = useTranslation();
  const id = useId();
  const field = useDraft(address, onChange);
  return (
    <SettingsRow
      stacked
      label={
        <label htmlFor={id}>{t("desktop.assistant.address", "Address")}</label>
      }
      description={t(
        "desktop.assistant.addressHint",
        "Of a server that speaks the OpenAI API, up to /v1.",
      )}
    >
      <Input
        id={id}
        spellCheck={false}
        autoComplete="off"
        placeholder="https://…/v1"
        {...field}
      />
    </SettingsRow>
  );
}

function KeyRow({
  state,
  isOptional,
  onSaved,
}: {
  state: AssistantKey | null;
  isOptional: boolean;
  onSaved: () => Promise<void>;
}) {
  const { t } = useTranslation();
  const id = useId();
  const [draft, setDraft] = useState("");
  const { run, isRunning } = useAction();
  const save = async (key: string) => {
    if (await run(() => commands.assistantSetKey(key))) setDraft("");
    await onSaved();
  };
  if (state === null) return null;
  if (state === "saved") {
    return (
      <SettingsRow
        label={t("desktop.assistant.key", "Key")}
        description={t(
          "desktop.assistant.keySaved",
          "Kept in the keychain of the system.",
        )}
      >
        <Button
          variant="secondary"
          disabled={isRunning}
          onClick={() => void save("")}
        >
          {t("desktop.assistant.keyRemove", "Remove")}
        </Button>
      </SettingsRow>
    );
  }
  return (
    <SettingsRow
      stacked
      label={
        <label htmlFor={id}>
          {isOptional
            ? t("desktop.assistant.keyOptional", "Key (if it asks for one)")
            : t("desktop.assistant.key", "Key")}
        </label>
      }
      description={
        state === "unavailable"
          ? errorText({ code: "keychain_failed", params: {} })
          : t(
              "desktop.assistant.keyHint",
              "It is kept in the keychain of the system, and only goes to this service.",
            )
      }
    >
      <form
        className="flex gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          if (draft.trim()) void save(draft);
        }}
      >
        <Input
          id={id}
          type="password"
          showPasswordToggle
          secret
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          containerClassName="min-w-0 flex-1"
        />
        <Button type="submit" disabled={isRunning || !draft.trim()}>
          {t("desktop.assistant.keySave", "Save")}
        </Button>
      </form>
    </SettingsRow>
  );
}
