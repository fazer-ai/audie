import { Pencil, Plus, Trash2 } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { Input } from "@/client/components/Input";
import { Select } from "@/client/components/Select";
import { SettingsRow } from "@/client/components/SettingsSection";
import { Textarea } from "@/client/components/Textarea";
import { commands, type Preset, type Prompt } from "@/desktop/bindings.gen";
import type { Settings } from "@/desktop/lib/backend";
import { presetName } from "@/desktop/lib/prompts";
import { useDraft } from "@/desktop/lib/useDraft";

const ROWS = 6;

export type Tidy = Settings["dictation"]["tidy"];

// What the AI does with a dictation: one of the app's prompts, or one the person wrote.
export function Prompts({
  tidy,
  onChange,
}: {
  tidy: Tidy;
  onChange: (edit: (tidy: Tidy) => Tidy) => void;
}) {
  const { t } = useTranslation();
  const id = useId();
  const [presets, setPresets] = useState<Preset[]>([]);
  // The one just made, which is ready to be written.
  const [added, setAdded] = useState<string | null>(null);
  useEffect(
    () =>
      void commands
        .assistantTexts()
        .then(({ dictation }) => setPresets(dictation)),
    [],
  );
  const own = tidy.prompts.find((prompt) => prompt.id === tidy.prompt);
  // One that was deleted gives way to the first, as in Rust.
  const preset = presets.find(({ id }) => id === tidy.prompt) ?? presets[0];
  const add = (name: string, instructions: string) => {
    const prompt: Prompt = { id: crypto.randomUUID(), name, instructions };
    setAdded(prompt.id);
    onChange((tidy) => ({
      ...tidy,
      prompt: prompt.id,
      prompts: [...tidy.prompts, prompt],
    }));
  };
  const edit = (next: Partial<Prompt>) =>
    onChange((tidy) => ({
      ...tidy,
      prompts: tidy.prompts.map((prompt) =>
        prompt.id === own?.id ? { ...prompt, ...next } : prompt,
      ),
    }));
  const choose = (prompt: string) => onChange((tidy) => ({ ...tidy, prompt }));
  const untitled = t("desktop.prompts.untitled", "My prompt");
  return (
    <SettingsRow
      stacked
      label={
        <label htmlFor={id}>{t("desktop.prompts.label", "What to do")}</label>
      }
    >
      <div className="flex flex-col gap-3">
        <div className="flex gap-2">
          <Select
            id={id}
            value={own?.id ?? preset?.id ?? ""}
            onChange={(event) => choose(event.target.value)}
          >
            <optgroup label={t("desktop.prompts.ofTheApp", "From audie")}>
              {presets.map(({ id }) => (
                <option key={id} value={id}>
                  {presetName(id, t)}
                </option>
              ))}
            </optgroup>
            {tidy.prompts.length > 0 && (
              <optgroup label={t("desktop.prompts.mine", "Mine")}>
                {tidy.prompts.map(({ id, name }) => (
                  <option key={id} value={id}>
                    {name || untitled}
                  </option>
                ))}
              </optgroup>
            )}
          </Select>
          <Button variant="secondary" onClick={() => add(untitled, "")}>
            <Plus aria-hidden="true" />
            {t("desktop.prompts.new", "New")}
          </Button>
        </div>
        {own ? (
          <OwnPrompt
            key={own.id}
            prompt={own}
            isNew={own.id === added}
            onChange={edit}
            onRemove={() =>
              onChange((tidy) => ({
                ...tidy,
                prompt: presets[0]?.id ?? "clean",
                prompts: tidy.prompts.filter(({ id }) => id !== own.id),
              }))
            }
          />
        ) : (
          preset && (
            <div className="flex flex-col items-start gap-2">
              <Textarea
                readOnly
                rows={ROWS}
                aria-label={t("desktop.prompts.instructions", "Instructions")}
                value={preset.instructions}
                className="text-text-secondary font-mono text-xs"
              />
              <Button
                variant="ghost"
                size="sm"
                onClick={() =>
                  add(
                    t("desktop.prompts.copyOf", "{{name}} (mine)", {
                      name: presetName(preset.id, t),
                    }),
                    preset.instructions,
                  )
                }
              >
                <Pencil aria-hidden="true" />
                {t("desktop.prompts.customize", "Customize")}
              </Button>
            </div>
          )
        )}
      </div>
    </SettingsRow>
  );
}

// Below the instructions, so that they stay where they were when a prompt of the app is customized.
function OwnPrompt({
  prompt,
  isNew,
  onChange,
  onRemove,
}: {
  prompt: Prompt;
  isNew: boolean;
  onChange: (next: Partial<Prompt>) => void;
  onRemove: () => void;
}) {
  const { t } = useTranslation();
  const name = useDraft(prompt.name, (name) => onChange({ name }));
  const instructions = useDraft(prompt.instructions, (instructions) =>
    onChange({ instructions }),
  );
  const field = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    if (isNew) field.current?.focus({ preventScroll: true });
  }, [isNew]);
  return (
    <div className="flex flex-col gap-2">
      <Textarea
        ref={field}
        rows={ROWS}
        aria-label={t("desktop.prompts.instructions", "Instructions")}
        placeholder={t(
          "desktop.prompts.placeholder",
          "Say what the AI should do with the text you dictated.",
        )}
        className="font-mono text-xs"
        {...instructions}
      />
      <div className="flex items-center gap-2">
        <Input
          aria-label={t("desktop.prompts.name", "Name of the prompt")}
          containerClassName="min-w-0 flex-1"
          {...name}
        />
        <Button variant="ghost" onClick={onRemove}>
          <Trash2 aria-hidden="true" />
          {t("desktop.prompts.remove", "Delete this prompt")}
        </Button>
      </div>
    </div>
  );
}
