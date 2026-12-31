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
          ? t("desktop.setup.typing", "Typing in other apps")
          : t("desktop.setup.accessibility", "Accessibility"),
      hint:
        info.platform === "linux"
          ? t(
              "desktop.setup.typingHint",
              "In Ubuntu, turn on “Remote interaction” and click Share.",
            )
          : permissions.accessibility === "limited"
            ? t(
                "desktop.setup.accessibilityLimited",
                "audie can only read and type in apps you've allowed.",
              )
            : t(
                "desktop.setup.accessibilityHint",
                "Lets audie read selected text and type what you dictate.",
              ),
    },
    microphone: {
      label: t("desktop.setup.microphone", "Microphone"),
      hint:
        info.platform === "windows" && !info.fromStore
          ? t(
              "desktop.setup.microphoneWindows",
              "In Windows settings, turn on microphone access for your device and desktop apps.",
            )
          : permissions.microphone === "denied"
            ? info.fromStore
              ? t(
                  "desktop.setup.microphoneStore",
                  "Microphone access is off. Allow audie to use it in Windows settings.",
                )
              : t(
                  "desktop.setup.microphoneDenied",
                  "Microphone access is off. Click the button and follow the steps.",
                )
            : t(
                "desktop.setup.microphoneHint",
                "Lets audie hear what you dictate.",
              ),
    },
    screen: {
      label: t("desktop.setup.screen", "Screen Recording"),
      hint: t(
        "desktop.setup.screenHint",
        "Lets audie read text in images. The image stays on your Mac.",
      ),
    },
    shortcuts: {
      label: t("desktop.setup.shortcuts", "Shortcuts"),
      hint: t(
        "desktop.setup.shortcutsHint",
        "Lets you use shortcuts in other apps.",
      ),
    },
    support: {
      label: t("desktop.setup.support", "Ubuntu accessibility"),
      hint: t(
        "desktop.setup.supportHint",
        "Highlights words and skips password fields. Reopen any apps already open.",
      ),
    },
  };
}
