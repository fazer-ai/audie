import { Plus, RotateCcw, Trash2 } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { Input } from "@/client/components/Input";
import { Select } from "@/client/components/Select";
import { SettingsRow } from "@/client/components/SettingsSection";
import { commands, type Preset, type Prompt } from "@/desktop/bindings.gen";
import { GrowingTextarea } from "@/desktop/components/GrowingTextarea";
import { type Settings, useBackend } from "@/desktop/lib/backend";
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
  const { language } = useBackend().settings;
  const id = useId();
  const [presets, setPresets] = useState<Preset[]>([]);
  // The one just made, which is ready to be written.
  const [added, setAdded] = useState<string | null>(null);
  useEffect(
    () =>
      void commands
        .assistantTexts(language)
        .then(({ dictation }) => setPresets(dictation)),
    [language],
  );
  const isOfTheApp = (id: string) => presets.some((one) => one.id === id);
  const mine = tidy.prompts.filter(({ id }) => !isOfTheApp(id));
  const own = mine.find((prompt) => prompt.id === tidy.prompt);
  // One that was deleted gives way to the first, as in Rust.
  const preset = presets.find(({ id }) => id === tidy.prompt) ?? presets[0];
  // What the person made of one of the app is kept under the same id, and Rust takes it first.
  const edited = tidy.prompts.find(({ id }) => id === preset?.id);
  const editPreset = (instructions: string | null) =>
    onChange((tidy) => {
      const others = tidy.prompts.filter(({ id }) => id !== preset?.id);
      return {
        ...tidy,
        prompts:
          preset && instructions !== null
            ? [...others, { id: preset.id, name: "", instructions }]
            : others,
      };
    });
  const untitled = t("desktop.prompts.untitled", "Untitled instruction");
  const add = () => {
    const prompt: Prompt = {
      id: crypto.randomUUID(),
      name: untitled,
      instructions: "",
    };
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
            <optgroup
              label={t("desktop.prompts.ofTheApp", "Instructions from audie")}
            >
              {presets.map(({ id }) => (
                <option key={id} value={id}>
                  {presetName(id, t)}
                </option>
              ))}
            </optgroup>
            {mine.length > 0 && (
              <optgroup label={t("desktop.prompts.mine", "My instructions")}>
                {mine.map(({ id, name }) => (
                  <option key={id} value={id}>
                    {name || untitled}
                  </option>
                ))}
              </optgroup>
            )}
          </Select>
          <Button variant="secondary" onClick={add}>
            <Plus aria-hidden="true" />
            {t("desktop.prompts.new", "New instruction")}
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
            <PresetPrompt
              key={preset.id}
              preset={preset}
              edited={edited?.instructions ?? null}
              onChange={editPreset}
            />
          )
        )}
      </div>
    </SettingsRow>
  );
}

// Of the app until the person changes it. One of the app is not kept, so that a new version can bring
// a better one.
function PresetPrompt({
  preset,
  edited,
  onChange,
}: {
  preset: Preset;
  edited: string | null;
  onChange: (instructions: string | null) => void;
}) {
  const { t } = useTranslation();
  const field = useDraft(edited ?? preset.instructions, (text) =>
    onChange(
      text.trim() === "" || text.trim() === preset.instructions.trim()
        ? null
        : text,
    ),
  );
  return (
    <div className="flex flex-col items-start gap-2">
      <GrowingTextarea
        rows={ROWS}
        aria-label={t("desktop.prompts.instructions", "Instructions")}
        className="font-mono text-xs"
        {...field}
      />
      {edited !== null && (
        <Button variant="ghost" size="sm" onClick={() => onChange(null)}>
          <RotateCcw aria-hidden="true" />
          {t("desktop.before.restore", "Restore default")}
        </Button>
      )}
    </div>
  );
}

// Below the instructions, so that they stay where they were when another one is chosen.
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
      <GrowingTextarea
        ref={field}
        rows={ROWS}
        aria-label={t("desktop.prompts.instructions", "Instructions")}
        placeholder={t(
          "desktop.prompts.placeholder",
          "Example: list the tasks and keep the deadlines.",
        )}
        className="font-mono text-xs"
        {...instructions}
      />
      <div className="flex items-center gap-2">
        <Input
          aria-label={t("desktop.prompts.name", "Name")}
          containerClassName="min-w-0 flex-1"
          {...name}
        />
        <Button variant="ghost" onClick={onRemove}>
          <Trash2 aria-hidden="true" />
          {t("desktop.prompts.remove", "Delete")}
        </Button>
      </div>
    </div>
  );
}
