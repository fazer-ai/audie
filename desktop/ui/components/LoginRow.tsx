import { type ReactNode, useCallback, useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { SettingsRow } from "@/client/components/SettingsSection";
import { Switch } from "@/client/components/Switch";
import { commands } from "@/desktop/bindings.gen";
import { useBackend } from "@/desktop/lib/backend";
import { useAction } from "@/desktop/lib/useAction";

export function LoginRow({ description }: { description: ReactNode }) {
  const { t } = useTranslation();
  const { settings, change } = useBackend();
  const { run } = useAction();
  const id = useId();
  const [isBlocked, setIsBlocked] = useState(false);
  const look = useCallback(
    () => commands.loginBlocked().then(setIsBlocked),
    [],
  );
  useEffect(() => {
    void look();
    // Coming back from the settings of Windows.
    window.addEventListener("focus", look);
    return () => window.removeEventListener("focus", look);
  }, [look]);
  return (
    <SettingsRow
      labelId={id}
      label={t("desktop.general.launchAtLogin", "Open at login")}
      description={
        isBlocked
          ? t(
              "desktop.general.launchAtLoginBlocked",
              "It is turned off in the settings of Windows. Only there can you turn it on again.",
            )
          : description
      }
    >
      {isBlocked ? (
        <Button
          variant="secondary"
          onClick={() => void run(() => commands.pageOpen("startup"))}
        >
          {t("desktop.general.launchAtLoginSettings", "Open settings")}
        </Button>
      ) : (
        <Switch
          aria-labelledby={id}
          checked={settings.launchAtLogin}
          onCheckedChange={(launchAtLogin) =>
            void change((s) => ({ ...s, launchAtLogin })).then(look)
          }
        />
      )}
    </SettingsRow>
  );
}
