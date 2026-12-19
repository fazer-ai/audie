/**
 * Shortcut errors the app explains in its own words. The backend refuses a
 * shortcut another action already uses with a marker (SHORTCUT_IN_USE_ERROR
 * in src-tauri/src/shortcut/mod.rs). Any other error is shown as it comes.
 */
export const SHORTCUT_IN_USE = "shortcut-in-use";

export interface ShortcutErrorMessage {
  key: string;
  params: Record<string, string>;
}

const messageOf = (error: unknown): string =>
  error instanceof Error ? error.message : String(error);

export const shortcutError = (error: unknown): ShortcutErrorMessage =>
  messageOf(error) === SHORTCUT_IN_USE
    ? { key: "settings.general.shortcut.errors.inUse", params: {} }
    : {
        key: "settings.general.shortcut.errors.set",
        params: { error: String(error) },
      };
