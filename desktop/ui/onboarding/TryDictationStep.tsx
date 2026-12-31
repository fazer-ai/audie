import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import { cn } from "@/client/lib/utils";
import { commands } from "@/desktop/bindings.gen";
import { DeviceSelect } from "@/desktop/components/DeviceSelect";
import { ModelRow } from "@/desktop/components/ModelRow";
import { Shortcut } from "@/desktop/components/Shortcut";
import { ShortcutField } from "@/desktop/components/ShortcutField";
import { useBackend } from "@/desktop/lib/backend";
import { useLive } from "@/desktop/lib/live";
import { missingModel } from "@/desktop/lib/models";
import { Page, type Steps } from "./Page";
import { Instructions, TEXT_BOX } from "./TryStep";

export function TryDictationStep({ steps }: { steps: Steps }) {
  const { t } = useTranslation();
  const { info, settings, change } = useBackend();
  const { dictation } = settings;
  const models = useLive("models", commands.modelsList) ?? [];
  const devices = useLive("devices", commands.devicesList);
  const [text, setText] = useState("");
  const model = missingModel(models, "transcription");
  const isHeld = info.canHoldShortcut && dictation.activation !== "toggle";
  return (
    <Page
      steps={steps}
      title={t("desktop.onboarding.tryDictation", "Try dictating")}
    >
      <Instructions
        isDone={text !== ""}
        success={t(
          "desktop.onboarding.dictationWorked",
          "It worked. Do the same in any app.",
        )}
        steps={[
          {
            key: "start",
            content: (
              <>
                {isHeld
                  ? t("desktop.onboarding.hold", "Hold down")
                  : t("desktop.onboarding.press", "Press")}
                <Shortcut keys={dictation.shortcut} />
                {t(
                  "desktop.onboarding.speak",
                  "and read the sentence below aloud.",
                )}
              </>
            ),
          },
          {
            key: "end",
            content: isHeld
              ? t(
                  "desktop.onboarding.letGo",
                  "Release the keys when you're done.",
                )
              : t(
                  "desktop.onboarding.pressAgain",
                  "Press again when you're done.",
                ),
          },
        ]}
      />
      <blockquote className="border-accent-solid text-text-primary border-l-2 pl-4 text-base leading-relaxed text-balance">
        {t(
          "desktop.onboarding.sentence",
          "I'm stopping by the store. Do you need anything?",
        )}
      </blockquote>
      <textarea
        // biome-ignore lint/a11y/noAutofocus: the text is typed where the cursor is, and this is the only field
        autoFocus
        rows={2}
        value={text}
        onChange={(event) => setText(event.target.value)}
        aria-label={t("desktop.onboarding.field", "Dictated text")}
        placeholder={t(
          "desktop.onboarding.placeholder",
          "What you say appears here.",
        )}
        className={cn(TEXT_BOX, "placeholder:text-text-muted resize-none")}
      />
      <SettingsSection
        title={t("desktop.onboarding.adjust", "You can change this later")}
      >
        {model && (
          <ModelRow
            model={model}
            title={t("desktop.onboarding.speechModel", "Speech recognition")}
          />
        )}
        <SettingsRow label={t("desktop.onboarding.shortcut", "Shortcut")}>
          <ShortcutField
            keys={dictation.shortcut}
            onChange={(shortcut) =>
              void change((s) => ({
                ...s,
                dictation: { ...s.dictation, shortcut },
              }))
            }
          />
        </SettingsRow>
        {devices && (
          <DeviceSelect
            label={t("desktop.dictation.microphone", "Microphone")}
            devices={devices.inputs}
            value={dictation.microphone}
            onChange={(microphone) =>
              void change((s) => ({
                ...s,
                dictation: { ...s.dictation, microphone },
              }))
            }
          />
        )}
      </SettingsSection>
    </Page>
  );
}
