import { expect, test } from "bun:test";
import manifest from "../../../package.json";
import app from "../../app/tauri.conf.json";
import linux from "../../app/tauri.linux.conf.json";
import release from "../../app/tauri.release.conf.json";
import { appVersion, BINARY, updater } from "./identity";
import { keyId } from "./minisign";

// Each value here is in audie 0.4.1, on the machines of the people who have it. Changing one leaves
// them with two apps, without their permissions, or without updates.
test("the app is the one that audie 0.4.1 updates into", () => {
  expect(release.identifier).toBe("ai.fazer.reader");
  expect(release.productName).toBe("fazer.ai audie");
  expect(app.mainBinaryName).toBe("fazer-ai-audie");
  expect(BINARY).toBe(app.mainBinaryName);
  expect(release.bundle.windows.wix.upgradeCode).toBe(
    "ce9d1f34-e002-5ce7-a0c6-d5597f75438a",
  );
  expect(updater().feed).toBe(
    "https://github.com/fazer-ai/audie/releases/latest/download/latest.json",
  );
  expect(keyId(updater().publicKey)).toBe("EAAD73EC5CF53D66");
  expect(release.bundle.createUpdaterArtifacts).toBe(true);
});

// The registry key of the Windows installers has the publisher in it. Without one, it is the "fazer"
// of the identifier, and 0.4.1 had none.
test("only Ubuntu is told a publisher", () => {
  expect(app.bundle).not.toHaveProperty("publisher");
  expect(release.bundle).not.toHaveProperty("publisher");
  expect(linux.bundle.publisher).toBe("fazer.ai <suporte@fazer.ai>");
});

test("the version comes from Cargo.toml alone", () => {
  expect(appVersion()).toMatch(/^\d+\.\d+\.\d+$/);
  expect(app).not.toHaveProperty("version");
  expect(release).not.toHaveProperty("version");
});

// The build stops when they differ, long after the pull request.
test("package.json has the same version", () => {
  expect(manifest.version).toBe(appVersion());
});

// Changed by hand with the other two. When it is left behind, every build with `--locked` stops.
test("Cargo.lock has the same version", async () => {
  const lock = Bun.TOML.parse(
    await Bun.file(new URL("../../Cargo.lock", import.meta.url)).text(),
  ) as { package: { name: string; version: string }[] };
  const versions = lock.package.filter((entry) => entry.name === "audie-app");
  expect(versions.map((entry) => entry.version)).toEqual([appVersion()]);
});
