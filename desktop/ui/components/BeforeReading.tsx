import { RotateCcw } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import { Textarea } from "@/client/components/Textarea";
import { type AssistantTexts, commands } from "@/desktop/bindings.gen";
import { type Settings, useBackend } from "@/desktop/lib/backend";
import { isSetUp } from "@/desktop/lib/services";
import { useDraft } from "@/desktop/lib/useDraft";
import { AssistantMissing } from "./AssistantMissing";
import { AssistantTry } from "./AssistantTry";
import { SwitchRow } from "./SwitchRow";

// What happens to a text between the selection and the voice.
export function BeforeReading() {
  const { t } = useTranslation();
  const { settings, change } = useBackend();
  const { spellOut, rewrite } = settings.reading;
  const edit = (next: Partial<Settings["reading"]>) =>
    change((s) => ({ ...s, reading: { ...s.reading, ...next } }));
  // Over what is saved by then: leaving the field and the click that leaves it both save.
  const editRewrite = (next: Partial<typeof rewrite>) =>
    change((s) => ({
      ...s,
      reading: { ...s.reading, rewrite: { ...s.reading.rewrite, ...next } },
    }));
  return (
    <SettingsSection
      title={t("desktop.before.title", "Before reading")}
      description={t(
        "desktop.before.hint",
        "What changes in the text before the voice says it. The text on the screen stays as it is.",
      )}
    >
      <SwitchRow
        label={t("desktop.before.spellOut", "Say numbers and symbols in full")}
        description={t(
          "desktop.before.spellOutHint",
          "R$ 20, 10/05, 3 km and the like are said the way a person says them. It runs on this computer.",
        )}
        checked={spellOut}
        onChange={(spellOut) => edit({ spellOut })}
      />
      <SwitchRow
        label={t("desktop.before.rewrite", "Prepare the text with AI")}
        description={t(
          "desktop.before.rewriteHint",
          "For abbreviations, tables, code and links. Each part of the text goes to your AI service, and the reading takes a little longer to start.",
        )}
        checked={rewrite.enabled}
        onChange={(enabled) => editRewrite({ enabled })}
      />
      {rewrite.enabled && <AssistantMissing />}
      {rewrite.enabled && (
        <Instructions
          saved={rewrite.instructions}
          onChange={(instructions) => void editRewrite({ instructions })}
        />
      )}
      {rewrite.enabled && isSetUp(settings.assistant) && (
        <AssistantTry
          use="reading"
          sample={t(
            "desktop.before.sample",
            "The mtg w/ the dev team is on 10/05 @ 3pm, approx. 45 min.",
          )}
        />
      )}
    </SettingsSection>
  );
}

function Instructions({
  saved,
  onChange,
}: {
  saved: string | null;
  onChange: (instructions: string | null) => void;
}) {
  const { t } = useTranslation();
  const id = useId();
  const [texts, setTexts] = useState<AssistantTexts | null>(null);
  useEffect(() => void commands.assistantTexts().then(setTexts), []);
  const own = texts?.reading ?? "";
  const field = useDraft(saved ?? own, (text) =>
    // The one of the app is not kept, so that a new version can bring a better one.
    onChange(text.trim() === "" || text.trim() === own ? null : text),
  );
  return (
    <SettingsRow
      stacked
      label={
        <label htmlFor={id}>
          {t("desktop.before.instructions", "What to ask the AI")}
        </label>
      }
    >
      <div className="flex flex-col items-start gap-2">
        <Textarea id={id} rows={8} className="font-mono text-xs" {...field} />
        {saved !== null && (
          <Button variant="ghost" size="sm" onClick={() => onChange(null)}>
            <RotateCcw aria-hidden="true" />
            {t("desktop.before.restore", "Go back to the original")}
          </Button>
        )}
      </div>
    </SettingsRow>
  );
}
