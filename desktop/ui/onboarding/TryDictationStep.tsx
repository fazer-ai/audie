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
      title={t("desktop.onboarding.tryDictation", "Dictate a sentence")}
      description={t(
        "desktop.onboarding.tryDictationHint",
        "The text goes where the cursor is, in any app. Try it here first.",
      )}
      hint={
        text
          ? undefined
          : t("desktop.onboarding.tryOptional", "You can also try it later")
      }
    >
      <Instructions
        isDone={text !== ""}
        success={t(
          "desktop.onboarding.dictationWorked",
          "That's it. It works the same way in the other apps.",
        )}
        steps={[
          {
            key: "start",
            content: (
              <>
                {isHeld
                  ? t("desktop.onboarding.hold", "Hold")
                  : t("desktop.onboarding.press", "Press")}
                <Shortcut keys={dictation.shortcut} />
                {t("desktop.onboarding.speak", "and read this aloud")}
              </>
            ),
          },
          {
            key: "end",
            content: isHeld
              ? t("desktop.onboarding.letGo", "Let go")
              : t("desktop.onboarding.pressAgain", "Press it again"),
          },
        ]}
      />
      <blockquote className="border-accent-solid text-text-primary border-l-2 pl-4 text-base leading-relaxed text-balance">
        {t(
          "desktop.onboarding.sentence",
          "I'll stop by tomorrow at nine, and I'll bring the coffee.",
        )}
      </blockquote>
      <textarea
        // biome-ignore lint/a11y/noAutofocus: the text is typed where the cursor is, and this is the only field
        autoFocus
        rows={2}
        value={text}
        onChange={(event) => setText(event.target.value)}
        aria-label={t("desktop.onboarding.field", "Where the text appears")}
        placeholder={t(
          "desktop.onboarding.placeholder",
          "Your words appear here",
        )}
        className={cn(TEXT_BOX, "placeholder:text-text-muted resize-none")}
      />
      <SettingsSection title={t("desktop.onboarding.adjust", "Make it yours")}>
        {model && (
          <ModelRow
            model={model}
            title={t("desktop.onboarding.speechModel", "Speech model")}
          />
        )}
        <SettingsRow label={t("desktop.onboarding.shortcut", "Your shortcut")}>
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
