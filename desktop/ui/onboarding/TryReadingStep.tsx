import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import { cn } from "@/client/lib/utils";
import { commands } from "@/desktop/bindings.gen";
import { ModelRow } from "@/desktop/components/ModelRow";
import { Shortcut } from "@/desktop/components/Shortcut";
import { ShortcutField } from "@/desktop/components/ShortcutField";
import { SpeedSlider } from "@/desktop/components/SpeedSlider";
import { VoiceRow } from "@/desktop/components/VoiceRow";
import { useBackend } from "@/desktop/lib/backend";
import { baseLanguage } from "@/desktop/lib/language";
import { useLive } from "@/desktop/lib/live";
import { missingModel } from "@/desktop/lib/models";
import { Page, type Steps } from "./Page";
import { Instructions, TEXT_BOX } from "./TryStep";

export function TryReadingStep({ steps }: { steps: Steps }) {
  const { t, i18n } = useTranslation();
  const { settings, status, change } = useBackend();
  const { reading } = settings;
  const models = useLive("models", commands.modelsList) ?? [];
  const voices = useLive("voices", commands.voicesList);
  const [isDone, setIsDone] = useState(false);
  const { activity } = status;
  const isSpeaking = activity.kind === "reading" && activity.speaking;
  useEffect(() => {
    if (isSpeaking) setIsDone(true);
  }, [isSpeaking]);
  const missing =
    voices?.length === 0 ? missingModel(models, "voices") : undefined;
  // With another voice already here, only a download that is going on or failed matters.
  const started = models.find(
    ({ kind, recommended, state }) =>
      kind === "voices" &&
      recommended &&
      (state.kind === "available"
        ? state.error !== null
        : state.kind !== "installed"),
  );
  const model = missing ?? started;
  const speedId = useId();
  // The sample is in the language of the app.
  const language = baseLanguage(i18n.language);
  const ofLanguage = (voices ?? []).filter(
    (voice) => baseLanguage(voice.language) === language,
  );
  const sample = t(
    "desktop.onboarding.sample",
    "The kitchen clock stopped at a quarter past three, and nobody noticed. Only late in the afternoon, when the coffee had gone cold, did someone ask why the day was taking so long.",
  );
  // The first reading should not wait for the voice to load, and one that arrives now is the one that
  // reads. If it cannot load, the reading says why.
  const count = voices?.length ?? 0;
  useEffect(() => {
    if (count > 0) commands.voiceWarmUp(sample).catch(() => {});
  }, [sample, count]);
  return (
    <Page
      steps={steps}
      title={t("desktop.onboarding.tryReading", "Listen to a text")}
      description={t(
        "desktop.onboarding.tryReadingHint",
        "It is the same in any app: a page, an email, a document.",
      )}
      hint={
        isDone
          ? undefined
          : t("desktop.onboarding.tryOptional", "You can also try it later")
      }
    >
      <Instructions
        isDone={isDone}
        success={t(
          "desktop.onboarding.readingWorked",
          "That's it. Press the shortcut again to stop.",
        )}
        steps={[
          {
            key: "select",
            content: t(
              "desktop.onboarding.select",
              "Click the text to select it",
            ),
          },
          {
            key: "press",
            content: (
              <>
                {t("desktop.onboarding.press", "Press")}
                <Shortcut keys={reading.shortcut} />
              </>
            ),
          },
        ]}
      />
      <p className={cn(TEXT_BOX, "cursor-text select-all")}>{sample}</p>
      <SettingsSection title={t("desktop.onboarding.adjust", "Make it yours")}>
        {model && (
          <ModelRow
            model={model}
            title={t("desktop.onboarding.voiceName", "Voice")}
          />
        )}
        {ofLanguage.length > 0 && (
          <VoiceRow
            label={t("desktop.onboarding.voiceName", "Voice")}
            language={language}
            voices={ofLanguage}
            value={reading.voices[language] ?? null}
            onChange={(id) =>
              void change((s) => {
                const { [language]: _, ...rest } = s.reading.voices;
                return {
                  ...s,
                  reading: {
                    ...s.reading,
                    voices: id ? { ...rest, [language]: id } : rest,
                  },
                };
              })
            }
          />
        )}
        <SettingsRow
          stacked
          labelId={speedId}
          label={t("desktop.reading.speed", "Speed")}
        >
          <SpeedSlider
            aria-labelledby={speedId}
            value={reading.speed}
            onChange={(speed) =>
              void change((s) => ({
                ...s,
                reading: { ...s.reading, speed },
              }))
            }
          />
        </SettingsRow>
        <SettingsRow label={t("desktop.onboarding.shortcut", "Your shortcut")}>
          <ShortcutField
            keys={reading.shortcut}
            onChange={(shortcut) =>
              void change((s) => ({
                ...s,
                reading: { ...s.reading, shortcut },
              }))
            }
          />
        </SettingsRow>
      </SettingsSection>
    </Page>
  );
}
