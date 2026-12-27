const MODIFIER_CODES = new Set([
  "AltLeft",
  "AltRight",
  "ControlLeft",
  "ControlRight",
  "MetaLeft",
  "MetaRight",
  "ShiftLeft",
  "ShiftRight",
]);

type KeyPress = Pick<
  KeyboardEvent,
  "altKey" | "code" | "ctrlKey" | "metaKey" | "shiftKey"
>;

// The shortcut of a key press, in the words Rust reads ("option+shift+s"), or null while only
// modifiers are down. By the position of the key: with Option down, `key` is what it types ("ß").
export function shortcutOf(press: KeyPress, isMac: boolean): string | null {
  if (MODIFIER_CODES.has(press.code)) return null;
  const key = press.code.replace(/^(Key|Digit)(?=.$)/, "").toLowerCase();
  const modifiers = [
    press.ctrlKey && "ctrl",
    press.altKey && (isMac ? "option" : "alt"),
    press.shiftKey && "shift",
    press.metaKey && (isMac ? "cmd" : "super"),
  ].filter((name) => name !== false);
  return [...modifiers, key].join("+");
}

// A plain letter as a global shortcut would stop working in every other app, and so would Shift
// with it, which is how a capital is typed.
export function isSafeShortcut(shortcut: string): boolean {
  const parts = shortcut.split("+");
  const key = parts.at(-1) ?? "";
  if (/^f\d{1,2}$/.test(key)) return true;
  return parts.slice(0, -1).some((modifier) => modifier !== "shift");
}
