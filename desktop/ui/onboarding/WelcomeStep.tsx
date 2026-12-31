import { AudioLines, Check, type LucideIcon, Mic } from "lucide-react";
import { useTranslation } from "react-i18next";
import { cn } from "@/client/lib/utils";
import { useBackend } from "@/desktop/lib/backend";
import type { Uses } from "@/desktop/lib/needs";
import { Page, type Steps } from "./Page";

export function WelcomeStep({ steps }: { steps: Steps }) {
  const { t } = useTranslation();
  const { settings, change } = useBackend();
  const { reading, dictation } = settings.onboarding;
  const toggle = (use: keyof Uses) =>
    void change((s) => ({
      ...s,
      onboarding: { ...s.onboarding, [use]: !s.onboarding[use] },
    }));
  return (
    <Page
      steps={steps}
      title={t("desktop.onboarding.welcome", "What do you want to do?")}
      isNextDisabled={!reading && !dictation}
      hint={
        reading || dictation
          ? undefined
          : t("desktop.onboarding.chooseOne", "Choose at least one option.")
      }
    >
      <div className="grid gap-3 sm:grid-cols-2">
        <Choice
          icon={AudioLines}
          label={t("desktop.onboarding.reading", "Hear text read aloud")}
          hint={t(
            "desktop.onboarding.readingHint",
            "audie reads selected text aloud in any app and highlights each word.",
          )}
          isChosen={reading}
          onClick={() => toggle("reading")}
        />
        <Choice
          icon={Mic}
          label={t("desktop.onboarding.dictation", "Dictate text")}
          hint={t(
            "desktop.onboarding.dictationHint",
            "What you say appears at the cursor in any app.",
          )}
          isChosen={dictation}
          onClick={() => toggle("dictation")}
        />
      </div>
    </Page>
  );
}

function Choice({
  icon: Icon,
  label,
  hint,
  isChosen,
  onClick,
}: {
  icon: LucideIcon;
  label: string;
  hint: string;
  isChosen: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      aria-pressed={isChosen}
      onClick={onClick}
      className={cn(
        // Until macOS 15, WebKit gives every button `align-items: flex-start`, and the rows shrink.
        "border-border bg-bg-primary hover:border-border-hover flex flex-col items-stretch gap-3 rounded-lg border p-4 text-left transition-colors",
        { "border-accent-solid hover:border-accent-solid": isChosen },
      )}
    >
      <span className="flex items-center justify-between">
        <Icon className="text-text-primary size-6" aria-hidden="true" />
        <span
          aria-hidden="true"
          className={cn(
            "border-border-hover flex size-5 items-center justify-center rounded-full border",
            {
              "border-accent-solid bg-accent-solid text-accent-foreground":
                isChosen,
            },
          )}
        >
          {isChosen && <Check className="size-3" />}
        </span>
      </span>
      <span className="flex flex-col gap-1">
        <span className="text-text-primary text-base font-medium">{label}</span>
        <span className="text-text-secondary text-sm">{hint}</span>
      </span>
    </button>
  );
}
