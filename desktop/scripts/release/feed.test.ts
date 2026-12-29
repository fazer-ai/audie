import { describe, expect, test } from "bun:test";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { SOURCES } from "./appimage";
import { type Folder, isNewer, makeFeed, problemsOf } from "./feed";
import {
  espeakSourceName,
  FILES,
  fileName,
  type ReleaseFile,
} from "./identity";

const VERSION = "1.2.3";
const { publicKey, privateKey } = generateKeyPairSync("ed25519");
const ID = Buffer.from("audietst");
const encoded = (text: string) => Buffer.from(text).toString("base64");
const PUBLIC = Buffer.concat([
  Buffer.from("Ed"),
  ID,
  publicKey.export({ format: "der", type: "spki" }).subarray(-32),
]);
const KEY = encoded(`untrusted comment: x\n${PUBLIC.toString("base64")}\n`);

function signature(data: Uint8Array, version: string): string {
  const digest = createHash("blake2b512").update(data).digest();
  const first = sign(null, digest, privateKey);
  const comment = `timestamp:1\tfile:x\tversion:${version}`;
  const covered = Buffer.concat([first, Buffer.from(comment)]);
  const second = sign(null, covered, privateKey).toString("base64");
  const line = Buffer.concat([Buffer.from("ED"), ID, first]);
  return encoded(
    `untrusted comment: x\n${line.toString("base64")}\ntrusted comment: ${comment}\n${second}\n`,
  );
}

/** A whole release, each file with its own name as content. */
function release(signedAs = VERSION): Map<string, Buffer> {
  const files = new Map([[espeakSourceName(), Buffer.from("source")]]);
  for (const file of Object.values(FILES).flat() as ReleaseFile[]) {
    const name = fileName(file, VERSION);
    const data = Buffer.from(name);
    files.set(name, data);
    if (name.endsWith(".AppImage")) files.set(`${name}${SOURCES}`, data);
    if (file.updates) {
      files.set(`${name}.sig`, Buffer.from(signature(data, signedAs)));
    }
  }
  return files;
}

const folder = (files: Map<string, Buffer>): Folder => ({
  names: [...files.keys()],
  read: async (name) => files.get(name) ?? Buffer.alloc(0),
});

const date = new Date(0);

/** What is wrong with `found`, whose latest.json was made from `made`. */
async function problems(made: Map<string, Buffer>, found = made) {
  const feed = await makeFeed(folder(made), VERSION, date);
  return problemsOf(folder(found), feed, VERSION, KEY);
}

describe("latest.json", () => {
  test("tells the installed 0.4.1 where its update is", async () => {
    const feed = await makeFeed(folder(release()), VERSION, date);
    const base = "https://github.com/fazer-ai/audie/releases/download/v1.2.3/";
    const urls = Object.entries(feed.platforms).map(([platform, { url }]) => [
      platform,
      url.replace(base, ""),
    ]);
    expect(Object.fromEntries(urls)).toEqual({
      "darwin-aarch64": "fazer.ai.audie_aarch64.app.tar.gz",
      "darwin-x86_64": "fazer.ai.audie_x86_64.app.tar.gz",
      "linux-aarch64": "fazer.ai.audie_1.2.3_aarch64.AppImage",
      "linux-x86_64": "fazer.ai.audie_1.2.3_amd64.AppImage",
      "windows-aarch64": "fazer.ai.audie_1.2.3_arm64-setup.exe",
      "windows-x86_64": "fazer.ai.audie_1.2.3_x64-setup.exe",
    });
    expect(await problems(release())).toEqual([]);
  });

  test("is not made without the signature of a platform", async () => {
    const files = release();
    files.delete("fazer.ai.audie_1.2.3_amd64.AppImage.sig");
    await expect(makeFeed(folder(files), VERSION, date)).rejects.toThrow(
      "no fazer.ai.audie_1.2.3_amd64.AppImage.sig",
    );
  });

  test("is refused when a file changed after it was signed", async () => {
    const changed = release();
    changed.set("fazer.ai.audie_1.2.3_x64-setup.exe", Buffer.from("other"));
    expect(await problems(release(), changed)).toEqual([
      "fazer.ai.audie_1.2.3_x64-setup.exe: the signature is not of this file",
    ]);
  });

  test("is refused with files signed for another version", async () => {
    const found = await problems(release("1.2.2"));
    expect(found).toHaveLength(6);
    expect(found[0]).toContain("not bound to 1.2.3");
  });

  test("is refused without the installer for Macs with Intel", async () => {
    const files = release();
    files.delete("fazer.ai.audie_1.2.3_x64.dmg");
    expect(await problems(release(), files)).toEqual([
      "fazer.ai.audie_1.2.3_x64.dmg is missing",
    ]);
  });

  test("is refused beside a package for the Microsoft Store", async () => {
    const files = release().set("fazer.ai.audie_1.2.3_x64.msix", ID);
    expect(await problems(release(), files)).toEqual([
      "fazer.ai.audie_1.2.3_x64.msix is only for the Store",
    ]);
  });

  test("is refused without the sources the licenses ask for", async () => {
    const files = release();
    files.delete(espeakSourceName());
    files.delete(`fazer.ai.audie_1.2.3_amd64.AppImage${SOURCES}`);
    expect(await problems(release(), files)).toEqual([
      "fazer.ai.audie_1.2.3_amd64.AppImage-sources.tar is missing",
      `${espeakSourceName()} is missing`,
    ]);
  });
});

test("only a version above the published one goes out", () => {
  expect(isNewer("0.5.0", "0.4.1")).toBe(true);
  expect(isNewer("0.10.0", "0.9.0")).toBe(true);
  expect(isNewer("0.4.1", "0.4.1")).toBe(false);
  expect(isNewer("0.5.0-beta.1", "0.5.0")).toBe(false);
});
