import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { SettingsSection } from "@/client/components/SettingsSection";
import type { Voice_Serialize as Voice } from "@/desktop/bindings.gen";
import { baseLanguage, languageName } from "@/desktop/lib/language";
import { VoiceRow } from "./VoiceRow";

// The languages of the app. A Mac has voices for dozens of others, which stay folded until asked for.
const FIRST_LANGUAGES = ["pt", "en"];

// The voice of each language. `chosen` is by language, and a missing one is the app's own choice.
export function Voices({
  voices,
  chosen,
  onChange,
}: {
  voices: Voice[];
  chosen: Record<string, string>;
  onChange: (chosen: Record<string, string>) => void;
}) {
  const { t, i18n } = useTranslation();
  const [isOpen, setIsOpen] = useState(false);
  const groups = Map.groupBy(voices, (voice) => baseLanguage(voice.language));
  if (groups.size === 0) return null;
  const isFirst = (language: string) =>
    FIRST_LANGUAGES.includes(language) || language in chosen;
  const first = [...new Set([...FIRST_LANGUAGES, ...Object.keys(chosen)])];
  const others = [...groups.keys()]
    .filter((language) => !isFirst(language))
    .sort((a, b) =>
      languageName(a, i18n.language).localeCompare(
        languageName(b, i18n.language),
        i18n.language,
      ),
    );
  return (
    <SettingsSection
      title={t("desktop.voices.title", "Voices")}
      description={t(
        "desktop.voices.hint",
        "The language of the text chooses which one reads it. Automatic is the most natural voice you have for that language.",
      )}
      footer={
        others.length > 0 && (
          <Button
            variant="ghost"
            size="sm"
            aria-expanded={isOpen}
            onClick={() => setIsOpen(!isOpen)}
          >
            {isOpen
              ? t("desktop.voices.fewer", "Show fewer languages")
              : t("desktop.voices.all", "Show other languages")}
          </Button>
        )
      }
    >
      {[...first, ...(isOpen ? others : [])].map((language) => {
        const list = groups.get(language);
        return (
          list && (
            <VoiceRow
              key={language}
              language={language}
              voices={list}
              value={chosen[language] ?? null}
              onChange={(id) => {
                const { [language]: _, ...rest } = chosen;
                onChange(id ? { ...rest, [language]: id } : rest);
              }}
            />
          )
        );
      })}
    </SettingsSection>
  );
}
