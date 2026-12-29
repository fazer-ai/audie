import { expect, test } from "bun:test";
import path from "node:path";
import identity from "../../packaging/windows/store/identity.json";
import { storeManifest, storeVersion } from "./store";
import { DESKTOP, ReleaseError } from "./system";

test("the version for the Store grows with the one of the app", () => {
  const versions = ["0.6.1", "0.6.10", "0.7.0", "0.10.0", "1.0.0", "2.0.0"];
  expect(versions.map(storeVersion)).toEqual([
    "1.6.1.0",
    "1.6.10.0",
    "1.7.0.0",
    "1.10.0.0",
    "2.0.0.0",
    "3.0.0.0",
  ]);
});

test("a version that Windows cannot write is refused", () => {
  expect(storeVersion("0.65535.0")).toBe("1.65535.0.0");
  for (const version of ["0.6.65536", "65535.0.0", "", "1.2", "1.2.3-rc.1"]) {
    expect(() => storeVersion(version)).toThrow(ReleaseError);
  }
});

test("the manifest has the identity, the startup task and the microphone", async () => {
  const file = path.join(DESKTOP, "packaging/windows/store/AppxManifest.xml");
  const manifest = storeManifest(await Bun.file(file).text(), "0.6.1", "arm64");
  expect(manifest).toContain(
    `<Identity Name="${identity.name}" Publisher="${identity.publisher}" Version="1.6.1.0" ProcessorArchitecture="arm64"/>`,
  );
  expect(manifest).toContain('TaskId="audieLogin" Enabled="false"');
  expect(manifest).toContain('uap10:Parameters="--hidden"');
  expect(manifest).toContain('<DeviceCapability Name="microphone"/>');
  expect(() => storeManifest("{OTHER}", "0.6.1", "x64")).toThrow(ReleaseError);
});
