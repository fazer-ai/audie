import { Check, ShieldCheck } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { SettingsRow } from "@/client/components/SettingsSection";
import { commands, type PermissionKind } from "@/desktop/bindings.gen";
import { useBackend } from "@/desktop/lib/backend";
import { isMissing } from "@/desktop/lib/needs";
import { useAction } from "@/desktop/lib/useAction";

// One thing the system has to allow: why, and the button that leads there.
export function PermissionRow({ kind }: { kind: PermissionKind }) {
  const { t } = useTranslation();
  const { run, isRunning } = useAction();
  const access = useBackend().status.permissions[kind];
  const { label, hint } = usePermissionText()[kind];
  return (
    <SettingsRow label={label} description={hint}>
      {isMissing(access) ? (
        <Button
          loading={isRunning}
          onClick={() => void run(() => commands.openPermissionSettings(kind))}
        >
          <ShieldCheck aria-hidden="true" />
          {access === "limited"
            ? t("desktop.setup.add", "Add apps")
            : t("desktop.setup.allow", "Allow")}
        </Button>
      ) : (
        <span className="text-success flex items-center gap-1.5 text-sm font-medium">
          <Check className="size-4" aria-hidden="true" />
          {t("desktop.setup.allowed", "Allowed")}
        </span>
      )}
    </SettingsRow>
  );
}

function usePermissionText(): Record<
  PermissionKind,
  { label: string; hint: string }
> {
  const { t } = useTranslation();
  const { info, status } = useBackend();
  const { permissions } = status;
  return {
    accessibility: {
      // Ubuntu asks for each thing by its own name.
      label:
        info.platform === "linux"
          ? t("desktop.setup.typing", "Typing in the other apps")
          : t("desktop.setup.accessibility", "Accessibility"),
      hint:
        info.platform === "linux"
          ? t(
              "desktop.setup.typingHint",
              "To type what you dictate. Ubuntu calls it remote interaction: turn its switch on, and then share.",
            )
          : permissions.accessibility === "limited"
            ? t(
                "desktop.setup.accessibilityLimited",
                "Allowed only in some apps. In the others, audie cannot read the selection nor type.",
              )
            : t(
                "desktop.setup.accessibilityHint",
                "To read the selected text and to type what you dictate. The settings open with each step beside them.",
              ),
    },
    microphone: {
      label: t("desktop.setup.microphone", "Microphone"),
      hint:
        info.platform === "windows" && !info.fromStore
          ? t(
              "desktop.setup.microphoneWindows",
              "To hear what you dictate. In the settings, turn on microphone access, also for desktop apps.",
            )
          : permissions.microphone === "denied"
            ? info.fromStore
              ? t(
                  "desktop.setup.microphoneStore",
                  "To hear what you dictate. It is off: turn it on for audie in the settings of Windows.",
                )
              : t(
                  "desktop.setup.microphoneDenied",
                  "To hear what you dictate. It is off: the settings open with the step beside them.",
                )
            : t("desktop.setup.microphoneHint", "To hear what you dictate."),
    },
    screen: {
      label: t("desktop.setup.screen", "Screen Recording"),
      hint: t(
        "desktop.setup.screenHint",
        "macOS asks for this permission so audie can read text on your screen. audie doesn’t record video. The image stays on your Mac and is deleted as soon as audie finds the text.",
      ),
    },
    shortcuts: {
      label: t("desktop.setup.shortcuts", "Shortcuts"),
      hint: t(
        "desktop.setup.shortcutsHint",
        "So that they work while you are in another app.",
      ),
    },
    support: {
      label: t("desktop.setup.support", "Accessibility of Ubuntu"),
      hint: t(
        "desktop.setup.supportHint",
        "To mark the word being read and to stay out of password fields. Open again the apps that are already open.",
      ),
    },
  };
}
