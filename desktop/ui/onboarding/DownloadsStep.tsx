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
  const { run } = useAction();
  if (!models) return null;
  const best = (kind: Model["kind"]) =>
    models.find((model) => model.kind === kind && model.recommended);
  const voice = reading ? best("voices") : undefined;
  const speech = dictation ? best("transcription") : undefined;
  const missing = [voice, speech].filter(
    (model) => model?.state.kind === "available",
  );
  const start = async () => {
    for (const model of missing) {
      if (model && !(await run(() => commands.modelDownload(model.id)))) return;
    }
    steps.onNext();
  };
  return (
    <Page
      steps={{ ...steps, onNext: () => void start() }}
      title={t("desktop.onboarding.downloads", "Download what you need")}
      next={
        missing.length > 0
          ? t("desktop.onboarding.downloadAndGo", "Download and continue")
          : undefined
      }
    >
      {(voice || speech) && (
        <SettingsSection
          title={t("desktop.onboarding.toDownload", "Files to download")}
        >
          {voice && (
            <ModelRow
              model={voice}
              title={t("desktop.onboarding.voice", "Voice")}
            />
          )}
          {speech && (
            <ModelRow
              model={speech}
              title={t("desktop.onboarding.speech", "Speech recognition")}
            />
          )}
        </SettingsSection>
      )}
    </Page>
  );
}
