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
import {
  type Asking,
  AssistantModels,
} from "@/desktop/components/AssistantModels";
import { SelectRow } from "@/desktop/components/SelectRow";
import { ServicePicker } from "@/desktop/components/ServicePicker";
import { type Settings, useBackend } from "@/desktop/lib/backend";
import { errorText } from "@/desktop/lib/errors";
import {
  isOnThisComputer,
  isSetUp,
  SERVICES,
  serviceAt,
} from "@/desktop/lib/services";
import { useAction } from "@/desktop/lib/useAction";
import { useDraft } from "@/desktop/lib/useDraft";

const KEY_DOTS = "•".repeat(24);
const WAITS = [5, 10, 15, 30, 60, 120];

// The AI is optional, and does nothing until a service is connected here.
export function AssistantService() {
  const { t } = useTranslation();
  const { settings, change } = useBackend();
  const { assistant } = settings;
  const [isOther, setIsOther] = useState(
    assistant.address !== "" && !serviceAt(assistant.address),
  );
  const [key, setKey] = useState<AssistantKey | null>(null);
  const [saves, setSaves] = useState(0);
  const edit = (next: Partial<Settings["assistant"]>) =>
    change((s) => ({ ...s, assistant: { ...s.assistant, ...next } }));
  // biome-ignore lint/correctness/useExhaustiveDependencies: each address has a key of its own
  const lookForKey = useCallback(async () => {
    setKey(await commands.assistantKey());
  }, [assistant.address]);
  useEffect(() => void lookForKey(), [lookForKey]);
  // Looks again even when the address was not saved, and the key is still the one of before.
  const editAddress = async (next: Partial<Settings["assistant"]>) => {
    await edit(next);
    await lookForKey();
  };

  const service = isOther
    ? "other"
    : (serviceAt(assistant.address)?.id ?? null);
  const serviceId = useId();
  const isLocal = isOnThisComputer(assistant.address);
  const asking: Asking =
    key === null
      ? "wait"
      : key.kind === "saved" || isLocal
        ? "yes"
        : service === "other"
          ? "typeOnly"
          : "afterKey";
  const waits = WAITS.includes(assistant.wait)
    ? WAITS
    : [...WAITS, assistant.wait].sort((a, b) => a - b);
  return (
    <SettingsSection
      title={t("desktop.advanced.ai", "AI")}
      description={t(
        "desktop.assistant.serviceHint",
        "Optional. Connect a service to improve text before it is read or typed.",
      )}
    >
      <SettingsRow
        stacked
        labelId={serviceId}
        label={t("desktop.assistant.which", "Which service do you use?")}
        description={
          service &&
          (isLocal
            ? t("desktop.assistant.local", "Your text stays on this computer.")
            : t(
                "desktop.assistant.remote",
                "The service gets only your text, never your voice.",
              ))
        }
      >
        <ServicePicker
          aria-labelledby={serviceId}
          value={service}
          onChange={(next) => {
            setIsOther(next === "other");
            const address =
              SERVICES.find(({ id }) => id === next)?.address ?? "";
            if (address !== assistant.address) setKey(null);
            void editAddress({ address, model: "", readingModel: null });
          }}
        />
      </SettingsRow>
      {isOther && (
        <AddressRow
          address={assistant.address}
          onChange={(address) => {
            if (address !== assistant.address) setKey(null);
            void editAddress({ address });
          }}
        />
      )}
      {assistant.address !== "" && (
        <KeyRow
          key={assistant.address}
          state={key}
          isOptional={isLocal}
          onSaved={async () => {
            await lookForKey();
            setSaves((saves) => saves + 1);
          }}
        />
      )}
      {assistant.address !== "" && (
        <AssistantModels
          // Another address or another key, another list.
          key={`${assistant.address} ${key?.kind} ${saves}`}
          asking={asking}
          address={assistant.address}
          model={assistant.model}
          readingModel={assistant.readingModel}
          onChange={(next) => void edit(next)}
        />
      )}
      {isSetUp(assistant) && (
        <>
          <SelectRow
            label={t("desktop.assistant.wait", "Maximum wait time")}
            help={t(
              "desktop.assistant.waitHelp",
              "If AI takes longer than this, audie reads or types the original text. Nothing is lost.",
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
            label={t("desktop.assistant.effort", "How much AI thinks")}
            help={t(
              "desktop.assistant.effortHelp",
              "Some models think before answering. More thinking can improve the text, but it takes longer and may cost more. We recommend Automatic, which asks for little reasoning.",
            )}
            value={assistant.effort}
            options={[
              {
                value: "automatic",
                label: t("desktop.assistant.effortAutomatic", "Automatic"),
              },
              {
                value: "none",
                label: t("desktop.assistant.effortNone", "No thinking"),
              },
              {
                value: "low",
                label: t("desktop.assistant.effortLow", "A little"),
              },
              {
                value: "medium",
                label: t("desktop.assistant.effortMedium", "Medium"),
              },
              {
                value: "high",
                label: t("desktop.assistant.effortHigh", "A lot"),
              },
            ]}
            onChange={(effort) => void edit({ effort })}
          />
        </>
      )}
    </SettingsSection>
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
        <label htmlFor={id}>
          {t("desktop.assistant.address", "Service address")}
        </label>
      }
      description={t(
        "desktop.assistant.addressHint",
        "Look for the OpenAI address ending in /v1 in the service's instructions.",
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
  // A saved key stays in use while the new one is typed.
  const [isChanging, setIsChanging] = useState(false);
  const { run, isRunning } = useAction();
  const save = async (key: string) => {
    if (await run(() => commands.assistantSetKey(key))) {
      setDraft("");
      setIsChanging(false);
    }
    await onSaved();
  };
  const label = isOptional
    ? t("desktop.assistant.keyOptional", "Key (if required)")
    : t("desktop.assistant.key", "Service key");
  if (state?.kind === "saved" && !isChanging) {
    return (
      <SettingsRow
        stacked
        label={<label htmlFor={id}>{label}</label>}
        description={t(
          "desktop.assistant.keySaved",
          "Key saved in this computer's password vault.",
        )}
      >
        <div className="flex gap-2">
          {/* The page gets only the end of the key back, to tell which one it is. */}
          <Input
            id={id}
            readOnly
            autoComplete="off"
            value={`${KEY_DOTS}${state.end ?? ""}`}
            containerClassName="min-w-0 flex-1"
          />
          <Button
            variant="secondary"
            disabled={isRunning}
            onClick={() => setIsChanging(true)}
          >
            {t("desktop.assistant.keyChange", "Change key")}
          </Button>
          <Button
            variant="ghost"
            disabled={isRunning}
            onClick={() => void save("")}
          >
            {t("desktop.assistant.keyRemove", "Delete key")}
          </Button>
        </div>
      </SettingsRow>
    );
  }
  return (
    <SettingsRow
      stacked
      label={<label htmlFor={id}>{label}</label>}
      description={
        state?.kind === "unavailable"
          ? errorText({ code: "keychain_failed", params: {} })
          : t(
              "desktop.assistant.keyHint",
              "Create your key on the service's website under “API key”.",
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
          // Where the person was about to type.
          autoFocus={isChanging}
          disabled={state === null}
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          containerClassName="min-w-0 flex-1"
        />
        <Button type="submit" disabled={isRunning || !draft.trim()}>
          {t("desktop.assistant.keySave", "Save key")}
        </Button>
        {isChanging && (
          <Button
            variant="ghost"
            onClick={() => {
              setDraft("");
              setIsChanging(false);
            }}
          >
            {t("desktop.shortcut.cancel", "Cancel")}
          </Button>
        )}
      </form>
    </SettingsRow>
  );
}
