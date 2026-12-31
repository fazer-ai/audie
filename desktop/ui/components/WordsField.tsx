import { Plus, X } from "lucide-react";
import { type FormEvent, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { Input } from "@/client/components/Input";
import { SettingsRow } from "@/client/components/SettingsSection";

// Names and terms the dictation should write in a given way.
export function WordsField({
  words,
  onChange,
}: {
  words: string[];
  onChange: (words: string[]) => void;
}) {
  const { t } = useTranslation();
  const id = useId();
  const [draft, setDraft] = useState("");
  const add = (event: FormEvent) => {
    event.preventDefault();
    const word = draft.trim();
    if (word && !words.includes(word)) onChange([...words, word]);
    setDraft("");
  };
  return (
    <SettingsRow
      stacked
      label={
        <label htmlFor={id}>
          {t("desktop.words.label", "Words to correct")}
        </label>
      }
      description={t(
        "desktop.words.hint",
        "Add names dictation gets wrong, like Sara or Jon.",
      )}
    >
      <form onSubmit={add} className="flex gap-2">
        <Input
          id={id}
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          containerClassName="min-w-0 flex-1"
        />
        <Button type="submit" variant="secondary" disabled={!draft.trim()}>
          <Plus aria-hidden="true" />
          {t("desktop.words.add", "Add")}
        </Button>
      </form>
      {words.length > 0 && (
        <ul className="mt-3 flex flex-wrap gap-1.5">
          {words.map((word) => (
            <li
              key={word}
              className="bg-bg-tertiary text-text-primary flex h-7 items-center gap-1 rounded-md pr-1 pl-2.5 text-sm"
            >
              {word}
              <button
                type="button"
                aria-label={t("desktop.words.remove", "Remove {{word}}", {
                  word,
                })}
                onClick={() =>
                  onChange(words.filter((other) => other !== word))
                }
                className="text-text-muted hover:text-text-primary rounded-sm p-0.5"
              >
                <X className="size-3.5" aria-hidden="true" />
              </button>
            </li>
          ))}
        </ul>
      )}
    </SettingsRow>
  );
}
