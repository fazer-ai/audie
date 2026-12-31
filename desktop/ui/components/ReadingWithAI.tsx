import { RotateCcw } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import { type AssistantTexts, commands } from "@/desktop/bindings.gen";
import { GrowingTextarea } from "@/desktop/components/GrowingTextarea";
import { useBackend } from "@/desktop/lib/backend";
import { isSetUp } from "@/desktop/lib/services";
import { useDraft } from "@/desktop/lib/useDraft";
import { AssistantMissing } from "./AssistantMissing";
import { AssistantTry } from "./AssistantTry";
import { SwitchRow } from "./SwitchRow";
import { WithHelp } from "./WithHelp";

// What the AI does to a text between the selection and the voice.
export function ReadingWithAI() {
  const { t } = useTranslation();
  const { settings, change } = useBackend();
  const { rewrite } = settings.reading;
  // Over what is saved by then: leaving the field and the click that leaves it both save.
  const editRewrite = (next: Partial<typeof rewrite>) =>
    change((s) => ({
      ...s,
      reading: { ...s.reading, rewrite: { ...s.reading.rewrite, ...next } },
    }));
  return (
    <SettingsSection title={t("desktop.advanced.aiReading", "AI in Reading")}>
      <SwitchRow
        label={t("desktop.before.rewrite", "Improve before reading")}
        description={t(
          "desktop.before.rewriteHint",
          "Helps with tables, links and abbreviations, but reading takes longer to start.",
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
          title={t("desktop.before.testTitle", "Try with AI")}
          sample={t(
            "desktop.before.sample",
            "Median1Variable\n2025 2026 2027 2028 Longer\nrun\nChange in real GDP 1.6 1.8 1.9 1.8 1.8June projection 1.4 1.6 1.8 1.8Unemployment rate 4.5 4.4 4.3 4.2 4.2June projection 4.5 4.5 4.4 4.2",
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
  const { language } = useBackend().settings;
  const id = useId();
  const [texts, setTexts] = useState<AssistantTexts | null>(null);
  useEffect(
    () => void commands.assistantTexts(language).then(setTexts),
    [language],
  );
  // One of the app that was saved, in any language, is not something the person wrote.
  const isOfTheApp = (text: string) =>
    text.trim() === "" || (texts?.everyReading.includes(text.trim()) ?? false);
  const own = saved !== null && !isOfTheApp(saved) ? saved : null;
  const field = useDraft(own ?? texts?.reading ?? "", (text) =>
    // The one of the app is not kept, so that a new version can bring a better one.
    onChange(isOfTheApp(text) ? null : text),
  );
  return (
    <SettingsRow
      stacked
      label={
        <WithHelp
          label={t("desktop.before.instructions", "AI instructions")}
          help={t(
            "desktop.before.instructionsHelp",
            "This is what audie asks AI to do before reading each text. You can edit it and restore the default anytime.",
          )}
        >
          <label htmlFor={id}>
            {t("desktop.before.instructions", "AI instructions")}
          </label>
        </WithHelp>
      }
    >
      <div className="flex flex-col items-start gap-2">
        <GrowingTextarea
          id={id}
          rows={8}
          className="font-mono text-xs"
          {...field}
        />
        {own !== null && (
          <Button variant="ghost" size="sm" onClick={() => onChange(null)}>
            <RotateCcw aria-hidden="true" />
            {t("desktop.before.restore", "Restore default")}
          </Button>
        )}
      </div>
    </SettingsRow>
  );
}
