import { Cpu } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { commands } from "@/desktop/bindings.gen";
import { Brand } from "@/desktop/components/Brand";
import { LanguageMenu } from "@/desktop/components/LanguageMenu";
import { useAction } from "@/desktop/lib/useAction";

// The version for Intel on a Mac with an Apple chip. Alone in the window, before anything is
// downloaded for a version that is about to be replaced.
export function IntelOnApple({ onKeep }: { onKeep: () => void }) {
  const { t } = useTranslation();
  const { run } = useAction();
  const keep = async () => {
    await commands.intelKeep();
    onKeep();
  };
  return (
    <div className="bg-bg-secondary flex h-dvh flex-col">
      <header className="flex items-center justify-between px-6 pt-5">
        <Brand />
        <LanguageMenu />
      </header>
      <main className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto flex min-h-full max-w-md flex-col items-center justify-center gap-6 px-6 py-4 text-center">
          <Cpu className="text-text-primary size-10" aria-hidden="true" />
          <div className="flex flex-col gap-2">
            <h1 className="text-text-primary text-2xl font-semibold text-balance">
              {t("desktop.intelOnApple.title", "Wrong version for this Mac")}
            </h1>
            <p className="text-text-secondary text-sm text-balance">
              {t(
                "desktop.intelOnApple.why",
                "Your Mac has Apple silicon. Dictation won't work on it with the Intel version.",
              )}
            </p>
          </div>
          <div className="flex flex-col items-center gap-2">
            <Button
              size="lg"
              onClick={() => void run(() => commands.intelChange())}
            >
              {t("desktop.intelOnApple.change", "Download correct version")}
            </Button>
            <Button variant="ghost" onClick={() => void run(keep)}>
              {t("desktop.intelOnApple.keep", "Keep this version")}
            </Button>
          </div>
          <p className="text-text-muted text-sm text-balance">
            {t(
              "desktop.intelOnApple.how",
              "Opening the file will quit audie. Replace the current version in Applications.",
            )}
          </p>
        </div>
      </main>
    </div>
  );
}
