import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { DEV_CONFIG, tauriArgs } from "../../scripts/tauri";
import { updatesAvailable } from "../../src/lib/updates";

const root = resolve(import.meta.dir, "../..");
const json = (path: string) =>
  JSON.parse(readFileSync(join(root, path), "utf8"));

// `bun run tauri dev` runs with its own identifier, so it never shares app
// data, logs, keychain entries, the single-instance socket or the login item
// with an installed release (see BUILD.md). Release builds keep theirs.
describe("dev app identity", () => {
  const release = json("src-tauri/tauri.conf.json");
  const dev = json(DEV_CONFIG);
  // What the Tauri CLI merges for `tauri dev` (JSON merge patch): the
  // overlay only has top-level scalars, so a spread is the same merge.
  const merged = { ...release, ...dev };

  test("the release identifier and product name are unchanged", () => {
    expect(release.identifier).toBe("ai.fazer.reader");
    expect(release.productName).toBe("fazer.ai reader");
  });

  test("the dev overlay changes only the identifier and the product name", () => {
    expect(Object.keys(dev).sort()).toEqual(
      ["$schema", "identifier", "productName"].sort(),
    );
    expect(merged.identifier).toBe("ai.fazer.reader.dev");
    expect(merged.productName).not.toBe(release.productName);
  });

  test("only `tauri dev` gets the overlay", () => {
    expect(tauriArgs(["dev"])).toEqual(["dev", "--config", DEV_CONFIG]);
    expect(tauriArgs(["dev", "--release"])).toEqual([
      "dev",
      "--config",
      DEV_CONFIG,
      "--release",
    ]);
    const build = ["build", "--config", "src-tauri/tauri.macos-x64.conf.json"];
    expect(tauriArgs(build)).toEqual(build);
    expect(tauriArgs(["signer", "sign", "x"])).toEqual(["signer", "sign", "x"]);
    expect(tauriArgs([])).toEqual([]);
    // Global flags may come before the subcommand.
    expect(tauriArgs(["-v", "dev"])).toEqual([
      "-v",
      "dev",
      "--config",
      DEV_CONFIG,
    ]);
    expect(tauriArgs(["--verbose", "-vv", "dev", "--release"])).toEqual([
      "--verbose",
      "-vv",
      "dev",
      "--config",
      DEV_CONFIG,
      "--release",
    ]);
    expect(tauriArgs(["-v", "build"])).toEqual(["-v", "build"]);
    expect(tauriArgs(["--version"])).toEqual(["--version"]);
  });

  test("the package script runs the wrapper", () => {
    expect(json("package.json").scripts.tauri).toBe("bun scripts/tauri.ts");
  });

  test("the dev app never checks for updates", () => {
    expect(updatesAvailable(true)).toBe(false);
    expect(updatesAvailable(false)).toBe(true);
  });
});
