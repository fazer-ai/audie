// Who the app is to the machines that already have it: what an update keeps, and where it comes from.
import { readFileSync } from "node:fs";
import path from "node:path";
import source from "../../packaging/espeak-ng/source.json";
import { DESKTOP, ReleaseError } from "./system";

/** Public, because the installed apps download from it with no account. */
const PUBLIC_REPO = "https://github.com/fazer-ai/audie";
export const BINARY = "fazer-ai-audie";
/** Who signs the macOS app. macOS asks for every permission again when it changes. */
export const APPLE_TEAM = "383PAYQ97S";

/** The version of the app, which Cargo.toml of `desktop/app` holds for every installer. */
export function appVersion(): string {
  const manifest = readFileSync(path.join(DESKTOP, "app/Cargo.toml"), "utf8");
  const { package: app } = Bun.TOML.parse(manifest) as {
    package: { version: string };
  };
  return app.version;
}

export function releaseUrl(version: string): string {
  return `${PUBLIC_REPO}/releases/download/v${version}`;
}

/** The source of eSpeak NG as it goes out with each release. */
export function espeakSourceName(): string {
  return `espeak-ng-${source.version}-${source.commit.slice(0, 12)}-source.tar.gz`;
}

type TauriConfig = {
  plugins: { updater: { endpoints: string[]; pubkey: string } };
};

/** Where the installed apps look for a new version, and the key they trust. */
export function updater() {
  const file = path.join(DESKTOP, "app/tauri.conf.json");
  const config = JSON.parse(readFileSync(file, "utf8")) as TauriConfig;
  const { endpoints, pubkey } = config.plugins.updater;
  const [feed] = endpoints;
  if (!feed) throw new ReleaseError("tauri.conf.json names no feed");
  return { feed, publicKey: pubkey };
}

/** Every file of a release, by the target that makes it, named as the download page and the feed
 * expect. GitHub does not take the space of the product name. `limit`, in MB, is well above what the
 * file has today: over it, something that should not be there got in. */
export const FILES = {
  "aarch64-apple-darwin": [
    { ending: "_aarch64.dmg", limit: 60 },
    { ending: "_aarch64.app.tar.gz", limit: 60, updates: "darwin-aarch64" },
  ],
  "x86_64-apple-darwin": [
    { ending: "_x64.dmg", limit: 60 },
    { ending: "_x86_64.app.tar.gz", limit: 60, updates: "darwin-x86_64" },
  ],
  "aarch64-unknown-linux-gnu": [
    { ending: "_arm64.deb", limit: 60 },
    { ending: "_aarch64.AppImage", limit: 180, updates: "linux-aarch64" },
  ],
  "x86_64-unknown-linux-gnu": [
    { ending: "_amd64.deb", limit: 60 },
    { ending: "_amd64.AppImage", limit: 180, updates: "linux-x86_64" },
  ],
  "aarch64-pc-windows-msvc": [
    { ending: "_arm64_en-US.msi", limit: 60 },
    { ending: "_arm64-setup.exe", limit: 60, updates: "windows-aarch64" },
  ],
  "x86_64-pc-windows-msvc": [
    { ending: "_x64_en-US.msi", limit: 60 },
    { ending: "_x64-setup.exe", limit: 60, updates: "windows-x86_64" },
  ],
} satisfies Record<string, ReleaseFile[]>;

export type ReleaseFile = {
  ending: string;
  limit: number;
  /** The platform that updates itself with this file. The updater of 0.4.1 asks for the system and
   * the processor only, so each pair has one. */
  updates?: string;
};
export type Target = keyof typeof FILES;

export function isTarget(target: string): target is Target {
  return target in FILES;
}

/** The app archive goes out without the version, which is how 0.4.1 named it. */
export function fileName({ ending }: ReleaseFile, version: string): string {
  const name = "fazer.ai.audie";
  return ending.endsWith(".app.tar.gz")
    ? `${name}${ending}`
    : `${name}_${version}${ending}`;
}
