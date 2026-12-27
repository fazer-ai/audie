import { useTranslation } from "react-i18next";
import { useBackend } from "@/desktop/lib/backend";

const MAC_SYMBOLS: Record<string, string> = {
  alt: "⌥",
  cmd: "⌘",
  command: "⌘",
  control: "⌃",
  ctrl: "⌃",
  option: "⌥",
  shift: "⇧",
  super: "⌘",
};

const ARROWS: Record<string, string> = {
  down: "↓",
  left: "←",
  right: "→",
  up: "↑",
};

function keyLabel(key: string, isMac: boolean): string {
  const name = key.toLowerCase();
  const symbol = ARROWS[name] ?? (isMac ? MAC_SYMBOLS[name] : undefined);
  return symbol ?? key.charAt(0).toUpperCase() + key.slice(1);
}

// A shortcut the way the system writes it.
export function Shortcut({ keys }: { keys: string }) {
  const { t } = useTranslation();
  const isMac = useBackend().info.platform === "macos";
  return (
    <span className="flex items-center gap-1">
      {keys.split("+").map((key) => (
        <kbd
          key={key}
          className="border-border-hover bg-bg-tertiary text-text-primary inline-flex h-6 min-w-6 items-center justify-center rounded-sm border px-1.5 font-sans text-xs"
        >
          {key.toLowerCase() === "space"
            ? t("desktop.shortcut.space", "Space")
            : keyLabel(key, isMac)}
        </kbd>
      ))}
    </span>
  );
}
