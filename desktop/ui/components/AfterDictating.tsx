import { useTranslation } from "react-i18next";
import { SettingsSection } from "@/client/components/SettingsSection";
import type { Fillers } from "@/desktop/bindings.gen";
import { type Settings, useBackend } from "@/desktop/lib/backend";
import { SelectRow } from "./SelectRow";
import { WordsField } from "./WordsField";

// What happens to a dictation between the voice and the app it is typed in.
export function AfterDictating() {
  const { t } = useTranslation();
  const { settings, change } = useBackend();
  const { dictation } = settings;
  const edit = (next: Partial<Settings["dictation"]>) =>
    change((s) => ({ ...s, dictation: { ...s.dictation, ...next } }));
  return (
    <SettingsSection title={t("desktop.after.title", "Automatic corrections")}>
      <SelectRow<Fillers>
        label={t("desktop.after.fillers", "Speech fillers")}
        description={t(
          "desktop.after.fillersHint",
          "“I, um, I'll be there at eight” becomes “I'll be there at eight”.",
        )}
        value={dictation.fillers}
        onChange={(fillers) => void edit({ fillers })}
        options={[
          {
            value: "keep",
            label: t("desktop.after.fillersKeep", "Keep everything"),
          },
          {
            value: "sounds",
            label: t(
              "desktop.after.fillersSounds",
              "Remove “um” and repetitions",
            ),
          },
          {
            value: "soundsAndWords",
            label: t(
              "desktop.after.fillersWords",
              "Also remove “né” and “tipo”",
            ),
          },
        ]}
      />
      <WordsField
        words={dictation.words}
        onChange={(words) => edit({ words })}
      />
    </SettingsSection>
  );
}
