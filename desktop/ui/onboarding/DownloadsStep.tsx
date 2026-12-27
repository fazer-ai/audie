import { useTranslation } from "react-i18next";
import { SettingsSection } from "@/client/components/SettingsSection";
import {
  commands,
  type Model_Serialize as Model,
} from "@/desktop/bindings.gen";
import { ModelRow } from "@/desktop/components/ModelRow";
import { useBackend } from "@/desktop/lib/backend";
import { useLive } from "@/desktop/lib/live";
import { useAction } from "@/desktop/lib/useAction";
import { Page, type Steps } from "./Page";

export function DownloadsStep({ steps }: { steps: Steps }) {
  const { t } = useTranslation();
  const { reading, dictation } = useBackend().settings.onboarding;
  const models = useLive("models", commands.modelsList);
  const voices = useLive("voices", commands.voicesList);
  const { run } = useAction();
  if (!models || !voices) return null;
  const best = (kind: Model["kind"]) =>
    models.find((model) => model.kind === kind && model.recommended);
  const voice = reading ? best("voices") : undefined;
  const speech = dictation ? best("transcription") : undefined;
  // The voices of the system can read while the better one is not here.
  const needed = [voices.length === 0 ? voice : undefined, speech].filter(
    (model) => model?.state.kind === "available",
  );
  const start = async () => {
    for (const model of needed) {
      if (model && !(await run(() => commands.modelDownload(model.id)))) return;
    }
    steps.onNext();
  };
  return (
    <Page
      steps={{ ...steps, onNext: () => void start() }}
      title={t("desktop.onboarding.downloads", "Voice and speech model")}
      description={t(
        "desktop.onboarding.downloadsHint",
        "They run on this computer, also without the internet. You can go on to the next steps while they download.",
      )}
      next={
        needed.length > 0
          ? t("desktop.onboarding.downloadAndGo", "Download and continue")
          : undefined
      }
    >
      {(voice || speech) && (
        <SettingsSection
          title={t("desktop.onboarding.toDownload", "To download")}
          description={
            voice && voices.length > 0
              ? t(
                  "desktop.onboarding.voiceOptional",
                  "The voices of the system already work, and this one sounds more natural.",
                )
              : undefined
          }
        >
          {voice && (
            <ModelRow
              model={voice}
              title={t("desktop.onboarding.voice", "To listen")}
            />
          )}
          {speech && (
            <ModelRow
              model={speech}
              title={t("desktop.onboarding.speech", "To dictate")}
            />
          )}
        </SettingsSection>
      )}
    </Page>
  );
}
