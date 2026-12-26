import { Play } from "lucide-react";
import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { Select } from "@/client/components/Select";
import { SettingsRow } from "@/client/components/SettingsSection";
import {
  commands,
  type Voice_Serialize as Voice,
} from "@/desktop/bindings.gen";
import { languageName } from "@/desktop/lib/language";
import { useAction } from "@/desktop/lib/useAction";

// The voice that reads one language, with a button to hear it.
export function VoiceRow({
  label,
  language,
  voices,
  value,
  onChange,
}: {
  // The name of the language when missing.
  label?: string;
  language: string;
  voices: Voice[];
  value: string | null;
  onChange: (id: string | null) => void;
}) {
  const { t, i18n } = useTranslation();
  const { run, isRunning } = useAction();
  const id = useId();
  const system = t("desktop.voices.system", "Voices of the system");
  const groups = Map.groupBy(voices, (voice) => voice.source ?? system);
  const chosen = voices.some((voice) => voice.id === value) ? value : null;
  const automatic = voices.find((voice) => voice.automatic);
  const heard = chosen ?? automatic?.id;
  return (
    <SettingsRow
      label={
        <label htmlFor={id}>
          {label ?? languageName(language, i18n.language)}
        </label>
      }
    >
      <div className="flex items-center gap-2">
        <div className="min-w-0 flex-1 @lg:w-56">
          <Select
            id={id}
            value={chosen ?? ""}
            onChange={(event) => onChange(event.target.value || null)}
          >
            <option value="">
              {automatic
                ? t("desktop.voices.autoVoice", "Automatic: {{voice}}", {
                    voice: [automatic.name, automatic.source]
                      .filter(Boolean)
                      .join(", "),
                  })
                : t("desktop.voices.auto", "Automatic")}
            </option>
            {[...groups].map(([source, list]) => (
              <optgroup key={source} label={source}>
                {list.map((voice) => (
                  <option key={voice.id} value={voice.id}>
                    {voice.name}
                  </option>
                ))}
              </optgroup>
            ))}
          </Select>
        </div>
        <Button
          variant="secondary"
          aria-label={t("desktop.voices.preview", "Hear this voice")}
          loading={isRunning}
          disabled={!heard}
          onClick={() => heard && void run(() => commands.voicePreview(heard))}
        >
          <Play aria-hidden="true" />
        </Button>
      </div>
    </SettingsRow>
  );
}
