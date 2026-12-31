import { ArrowRight, Pencil, Plus, Trash2, Volume2 } from "lucide-react";
import { type FormEvent, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { Input } from "@/client/components/Input";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import { Switch } from "@/client/components/Switch";
import { cn } from "@/client/lib/utils";
import {
  commands,
  type Pronunciation_Serialize as Pronunciation,
} from "@/desktop/bindings.gen";
import { useAction } from "@/desktop/lib/useAction";

// Words the voice should say another way: "SQL" as "síquel".
export function Dictionary({
  entries,
  onChange,
}: {
  entries: Pronunciation[];
  onChange: (entries: Pronunciation[]) => void;
}) {
  const { t } = useTranslation();
  const termId = useId();
  const replacementId = useId();
  const termField = useRef<HTMLInputElement>(null);
  const [term, setTerm] = useState("");
  const [replacement, setReplacement] = useState("");
  const [editing, setEditing] = useState<Pronunciation | null>(null);
  const { run } = useAction();
  const isComplete = term.trim() !== "" && replacement.trim() !== "";
  const change = (entry: Pronunciation, next: Partial<Pronunciation>) =>
    onChange(entries.map((e) => (e === entry ? { ...e, ...next } : e)));
  const clear = () => {
    setTerm("");
    setReplacement("");
    setEditing(null);
  };
  const save = (event: FormEvent) => {
    event.preventDefault();
    if (!isComplete) return;
    const written = { term: term.trim(), replacement: replacement.trim() };
    const isSame = (e: Pronunciation) =>
      e.term.toLowerCase() === (editing?.term ?? written.term).toLowerCase();
    const old = entries.find(isSame);
    const entry = { caseSensitive: false, enabled: true, ...old, ...written };
    onChange(
      old ? entries.map((e) => (e === old ? entry : e)) : [...entries, entry],
    );
    clear();
  };
  return (
    <SettingsSection
      title={t("desktop.dictionary.title", "Pronunciation")}
      description={t(
        "desktop.dictionary.hint",
        "If the voice gets “quay” wrong, teach it to say “key”.",
      )}
    >
      <form
        onSubmit={save}
        className="flex flex-col gap-3 px-4 py-3 @lg:flex-row @lg:items-end"
      >
        <label htmlFor={termId} className="flex-1 text-sm">
          <span className="text-text-primary mb-1 block">
            {t("desktop.dictionary.term", "Word as written")}
          </span>
          <Input
            id={termId}
            ref={termField}
            value={term}
            onChange={(event) => setTerm(event.target.value)}
          />
        </label>
        <label htmlFor={replacementId} className="flex-1 text-sm">
          <span className="text-text-primary mb-1 block">
            {t("desktop.dictionary.replacement", "How it should sound")}
          </span>
          <Input
            id={replacementId}
            value={replacement}
            onChange={(event) => setReplacement(event.target.value)}
          />
        </label>
        <div className="flex gap-2">
          <Button
            variant="ghost"
            aria-label={t("desktop.dictionary.listen", "Listen")}
            disabled={!replacement.trim()}
            onClick={() => void run(() => commands.textPreview(replacement))}
          >
            <Volume2 aria-hidden="true" />
          </Button>
          <Button type="submit" variant="secondary" disabled={!isComplete}>
            {!editing && <Plus aria-hidden="true" />}
            {editing
              ? t("desktop.dictionary.save", "Save")
              : t("desktop.words.add", "Add")}
          </Button>
          {editing && (
            <Button variant="ghost" onClick={clear}>
              {t("desktop.shortcut.cancel", "Cancel")}
            </Button>
          )}
        </div>
      </form>
      {entries.map((entry) => (
        <SettingsRow
          key={entry.term}
          label={
            <span
              className={cn("flex min-w-0 items-center gap-2 wrap-anywhere", {
                "opacity-60": !entry.enabled,
              })}
            >
              {entry.term}
              <ArrowRight
                className="text-text-muted size-3.5 shrink-0"
                aria-hidden="true"
              />
              <span className="text-text-secondary">{entry.replacement}</span>
            </span>
          }
        >
          <div className="flex items-center gap-1">
            <Button
              variant="ghost"
              size="sm"
              aria-pressed={entry.caseSensitive}
              title={t("desktop.dictionary.case", "Match case")}
              aria-label={t("desktop.dictionary.case", "Match case")}
              className={cn({
                "bg-accent-soft text-accent": entry.caseSensitive,
              })}
              onClick={() =>
                change(entry, { caseSensitive: !entry.caseSensitive })
              }
            >
              <span aria-hidden="true">{"Aa"}</span>
            </Button>
            <Button
              variant="ghost"
              size="sm"
              aria-label={t("desktop.dictionary.listen", "Listen")}
              onClick={() =>
                void run(() => commands.textPreview(entry.replacement))
              }
            >
              <Volume2 aria-hidden="true" />
            </Button>
            <Button
              variant="ghost"
              size="sm"
              aria-label={t("desktop.dictionary.edit", "Edit {{word}}", {
                word: entry.term,
              })}
              onClick={() => {
                setTerm(entry.term);
                setReplacement(entry.replacement);
                setEditing(entry);
                termField.current?.focus();
              }}
            >
              <Pencil aria-hidden="true" />
            </Button>
            <Button
              variant="ghost"
              size="sm"
              aria-label={t("desktop.words.remove", "Remove {{word}}", {
                word: entry.term,
              })}
              onClick={() => onChange(entries.filter((e) => e !== entry))}
            >
              <Trash2 aria-hidden="true" />
            </Button>
            <Switch
              aria-label={t(
                "desktop.dictionary.use",
                "Enable pronunciation for {{word}}",
                {
                  word: entry.term,
                },
              )}
              checked={entry.enabled}
              onCheckedChange={(enabled) => change(entry, { enabled })}
            />
          </div>
        </SettingsRow>
      ))}
    </SettingsSection>
  );
}
