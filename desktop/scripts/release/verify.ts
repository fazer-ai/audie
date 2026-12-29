// Opens a package that is ready to go out and checks what is inside, whoever built it.
//
//   bun desktop/scripts/release/verify.ts [--signed] <file>...
import { mkdir, readdir, rm } from "node:fs/promises";
import path from "node:path";
import { parseArgs } from "node:util";
import release from "../../app/tauri.release.conf.json";
import { checkMembers, checkSingleMember } from "./archive";
import { checkEspeak, ESPEAK_LICENSES } from "./espeak";
import {
  APPLE_TEAM,
  appVersion,
  BINARY,
  espeakSourceName,
  FILES,
  fileName,
  type ReleaseFile,
  releaseUrl,
  updater,
} from "./identity";
import { checkDependencies } from "./linux";
import {
  checkImageLayout,
  checkMacApp,
  checkMacLanguages,
  checkMacSignature,
  checkNotarized,
  plistValue,
} from "./macos";
import { signedVersion, verifySignature } from "./minisign";
import { checkRuntime, checkSpeech } from "./speech";
import { main, ReleaseError, run, WORK } from "./system";

const APP = `${release.productName}.app`;
const OPENED = path.join(WORK, "opened");

export async function verifyFile(file: string, { signed = false } = {}) {
  const version = appVersion();
  const name = path.basename(file);
  const known = (Object.values(FILES).flat() as ReleaseFile[]).find(
    (one) => fileName(one, version) === name,
  );
  if (!known) throw new ReleaseError(`${name} is no file of ${version}`);
  checkSize(name, Bun.file(file).size, known.limit);
  if (signed && known.updates) await checkUpdateSignature(file, version);

  await rm(OPENED, { recursive: true, force: true });
  await mkdir(OPENED, { recursive: true });
  try {
    await open(path.resolve(file), signed);
    if (/\.(exe|msi)$/.test(file)) {
      await checkContents(OPENED);
    } else {
      await checkResources(await resourcesIn(OPENED));
      if (!/\.(dmg|gz)$/.test(file)) await checkSpeech(OPENED);
    }
  } finally {
    await rm(OPENED, { recursive: true, force: true });
  }
  console.log(`${name} is right`);
}

/** Everything the app needs on Windows, in a package that was opened. */
export async function checkContents(opened: string) {
  await checkResources(await resourcesIn(opened));
  await checkSpeech(opened);
  await checkRuntime(opened);
}

export function checkSize(name: string, bytes: number, limit: number) {
  const size = bytes / 1_000_000;
  // The app alone is above this, so less is a package that lost it.
  if (size < 10 || size > limit) {
    throw new ReleaseError(
      `${name} has ${size.toFixed(1)} MB, and between 10 and ${limit} are expected`,
    );
  }
}

async function checkUpdateSignature(file: string, version: string) {
  const signature = await Bun.file(`${file}.sig`).text();
  const data = await Bun.file(file).bytes();
  verifySignature(data, signature, updater().publicKey);
  if (signedVersion(signature) !== version) {
    throw new ReleaseError(`the signature of ${file} is not for ${version}`);
  }
}

/** Unpacks into OPENED, and checks what only this kind of package has. */
async function open(file: string, signed: boolean) {
  if (file.endsWith(".app.tar.gz")) {
    checkSingleMember(Buffer.from(await Bun.file(file).bytes()));
    const members = await run(["tar", "-tzf", file]);
    checkMembers(members.trim().split("\n"), APP);
    await run(["tar", "-xzf", file, "-C", OPENED]);
    return checkApp(path.join(OPENED, APP), signed);
  }
  if (file.endsWith(".dmg")) {
    const mounted = path.join(WORK, "mounted");
    await run([
      ...["hdiutil", "attach", "-readonly", "-nobrowse", "-noautoopen"],
      ...["-mountpoint", mounted, file],
    ]);
    try {
      checkImageLayout(mounted);
      await run(["ditto", path.join(mounted, APP), path.join(OPENED, APP)]);
    } finally {
      await run(["hdiutil", "detach", mounted]);
    }
    return checkApp(path.join(OPENED, APP), signed);
  }
  if (file.endsWith(".deb")) {
    await run(["dpkg-deb", "--extract", file, OPENED]);
    return checkDeb(file);
  }
  if (file.endsWith(".AppImage")) {
    await run([file, "--appimage-extract"], { cwd: OPENED });
    const [library] = await Array.fromAsync(
      new Bun.Glob("**/libwayland-client.so*").scan(OPENED),
    );
    if (library) throw new ReleaseError(`the AppImage has ${library}`);
    return;
  }
  // The Windows runners come with 7-Zip, which opens the NSIS installer.
  if (file.endsWith(".exe")) {
    await run(["7z", "x", "-y", `-o${OPENED}`, file]);
    return;
  }
  await run(["msiexec", "/a", file, "/qn", `TARGETDIR=${OPENED}`]);
}

async function checkApp(app: string, signed: boolean) {
  const identifier = await plistValue(app, "CFBundleIdentifier");
  const program = await plistValue(app, "CFBundleExecutable");
  if (identifier !== release.identifier || program !== BINARY) {
    throw new ReleaseError(`the app is ${identifier}, and runs ${program}`);
  }
  await checkMacApp(app);
  await checkMacLanguages(app);
  if (!signed) return;
  await checkMacSignature(app);
  await checkNotarized(app, APPLE_TEAM);
}

async function checkDeb(file: string) {
  const name = await run(["dpkg-deb", "--field", file, "Package"]);
  if (name.trim() !== BINARY) {
    throw new ReleaseError(`the package is ${name.trim()}, not ${BINARY}`);
  }
  await checkDependencies(file, [path.join(OPENED, "usr/bin", BINARY)]);
}

/** The folder with the resources of the app, which every kind of package puts somewhere else. */
async function resourcesIn(folder: string): Promise<string> {
  const [found] = await Array.fromAsync(
    new Bun.Glob("**/espeak-ng/SOURCE.txt").scan({
      cwd: folder,
      absolute: true,
    }),
  );
  if (!found) throw new ReleaseError("the package has no eSpeak NG");
  return path.dirname(path.dirname(found));
}

/** eSpeak NG works, with its license and the address of the source, and so do the other licenses. */
async function checkResources(resources: string) {
  const espeak = path.join(resources, "espeak-ng");
  const offer = await Bun.file(path.join(espeak, "SOURCE.txt")).text();
  const source = `${releaseUrl(appVersion())}/${espeakSourceName()}`;
  if (!offer.includes(source)) {
    throw new ReleaseError(`SOURCE.txt of eSpeak NG does not offer ${source}`);
  }
  const inside = new Set([
    ...(await readdir(espeak)),
    ...(await readdir(path.join(resources, "licenses")).catch(() => [])),
  ]);
  const needed = [...ESPEAK_LICENSES, "LICENSE", "NOTICE", "THIRD-PARTY.txt"];
  const missing = needed.filter((name) => !inside.has(name));
  if (missing.length > 0) {
    throw new ReleaseError(`the package has no ${missing.join(", ")}`);
  }
  await checkEspeak(espeak);
}

if (import.meta.main) {
  const { values, positionals } = parseArgs({
    options: { signed: { type: "boolean" } },
    allowPositionals: true,
  });
  await main(async () => {
    for (const file of positionals) await verifyFile(file, values);
  });
}
