/**
 * Whether in-app updates are available in this build. They come from
 * fazer.ai reader's own release feed. Keep in sync with `ENABLED` in
 * `src-tauri/src/updates.rs`, whose tests check that the two match and
 * that the feed and signing key are fazer.ai reader's.
 */
export const UPDATES_ENABLED: boolean = true;

/**
 * Whether this run checks for updates. The dev app (`bun run tauri dev`)
 * never does: the release feed would offer to replace it with a release.
 * Keep in sync with `available()` in `src-tauri/src/updates.rs`.
 */
export const updatesAvailable = (dev: boolean = import.meta.env.DEV): boolean =>
  UPDATES_ENABLED && !dev;

/**
 * Where an installation that cannot update itself (a Linux `.deb` or `.rpm`,
 * see `update_install_mode` in `src-tauri/src/updates.rs`) sends the user.
 */
export const RELEASES_PAGE_URL =
  "https://github.com/fazer-ai/reader/releases/latest";
