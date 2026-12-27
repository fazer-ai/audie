import { describe, expect, test } from "bun:test";
import { isSafeShortcut, shortcutOf } from "@/desktop/lib/keys";

const press = (code: string, held: Partial<KeyboardEvent> = {}) => ({
  code,
  altKey: false,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  ...held,
});

describe("shortcutOf", () => {
  test("goes by the position of the key, not by what Option makes it type", () => {
    const keys = {
      ...press("KeyS", { altKey: true, shiftKey: true }),
      key: "Í",
    };
    expect(shortcutOf(keys, true)).toBe("option+shift+s");
    expect(shortcutOf(keys, false)).toBe("alt+shift+s");
  });

  test("waits while only modifiers are down", () => {
    expect(shortcutOf(press("AltLeft", { altKey: true }), true)).toBeNull();
  });
});

test("a key that types is not a shortcut on its own, nor with Shift", () => {
  expect(isSafeShortcut("s")).toBe(false);
  expect(isSafeShortcut("shift+s")).toBe(false);
  expect(isSafeShortcut("ctrl+s")).toBe(true);
  expect(isSafeShortcut("f5")).toBe(true);
});
