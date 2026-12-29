// Builds the packages of one system, on that system, into target/packaging/release, and checks them.
// It publishes nothing: a person does that (desktop/packaging/README.md).
//
//   bun desktop/scripts/release/build.ts [--target <triple>] [--no-sign]
import { cp, mkdir, rm } from "node:fs/promises";
import path from "node:path";
import { parseArgs } from "node:util";
import manifest from "../../../package.json";
import {
  type Arch,
  checkTools,
  finishAppImage,
  installTools,
  toolsEnv,
} from "./appimage";
import { buildEspeak } from "./espeak";
import {
  appVersion,
  espeakSourceName,
  FILES,
  fileName,
  isTarget,
  type ReleaseFile,
  type Target,
} from "./identity";
import { INTEL_MAC, prepareIntel } from "./intel";
import { notarizeImage } from "./macos";
import { hostTarget, writeNotices } from "./notices";
import { buildSpeech, compilerOf, FEATURES } from "./speech";
import { buildStorePackage } from "./store";
import { DESKTOP, main, ReleaseError, ROOT, run, WORK } from "./system";
import { verifyFile } from "./verify";

const RELEASE = path.join(WORK, "release");
const CLI = ["bun", path.join(DESKTOP, "scripts/tauri.ts")];

/** Where Tauri leaves each kind of package. The name differs from the one it is published with. */
const MADE: [string, string][] = [
  [".app.tar.gz", "macos/*.app.tar.gz"],
  [".dmg", "dmg/*.dmg"],
  [".deb", "deb/*.deb"],
  [".AppImage", "appimage/*.AppImage"],
  [".msi", "msi/*.msi"],
  [".exe", "nsis/*.exe"],
];

async function build(target: Target, signed: boolean) {
  const version = appVersion();
  if (manifest.version !== version) {
    throw new ReleaseError(
      `package.json is ${manifest.version} and desktop/app/Cargo.toml is ${version}`,
    );
  }
  if (signed && !process.env.TAURI_SIGNING_PRIVATE_KEY) {
    throw new ReleaseError(
      "no TAURI_SIGNING_PRIVATE_KEY: installed apps refuse an update without it. Use --no-sign to try a build",
    );
  }
  const arch: Arch = target.startsWith("aarch64") ? "aarch64" : "x86_64";
  const intel = target === INTEL_MAC ? await prepareIntel() : null;
  await buildEspeak(arch);
  await writeNotices(target);

  // macOS has Metal, inside the program.
  const speech = target.includes("apple") ? null : await buildSpeech(target);
  const linux = target.includes("linux");
  if (linux) await installTools(arch);
  const bundles = path.join(
    process.env.CARGO_TARGET_DIR ?? path.join(DESKTOP, "target"),
    target,
    "release/bundle",
  );
  await rm(bundles, { recursive: true, force: true });
  await run(
    [
      ...[...CLI, "build", "--ci", "--target", target],
      ...["--config", "desktop/app/tauri.release.conf.json"],
      ...(speech ? [...FEATURES, "--config", JSON.stringify(speech)] : []),
      ...(intel ? ["--config", JSON.stringify(intel.config)] : []),
      ...(signed ? [] : ["--no-sign"]),
    ],
    {
      cwd: ROOT,
      // The compiler too: the app compiles the speech engine again.
      env: {
        ...compilerOf(target),
        ...(linux ? toolsEnv(arch) : {}),
        ...intel?.env,
        // Without it the bundler leaves the window of the disk image without a layout on a runner.
        TAURI_BUNDLER_DMG_IGNORE_CI: "true",
      },
      show: true,
    },
  );
  if (linux) await checkTools(arch);

  await rm(RELEASE, { recursive: true, force: true });
  await mkdir(RELEASE, { recursive: true });
  for (const file of FILES[target] as ReleaseFile[]) {
    const to = path.join(RELEASE, fileName(file, version));
    const made = await find(bundles, file.ending);
    if (made.endsWith(".AppImage")) {
      const appDir = await onlyMatch(bundles, "appimage/*.AppDir");
      await finishAppImage(appDir, to, arch, version);
    } else {
      await cp(made, to);
    }
    if (to.endsWith(".dmg") && signed) await notarizeImage(to);
    if (file.updates && signed) await sign(to, version);
    await verifyFile(to, { signed });
  }
  if (target.includes("windows")) {
    const installer = await onlyMatch(RELEASE, "*-setup.exe");
    const processor = arch === "aarch64" ? "arm64" : "x64";
    await buildStorePackage(installer, version, processor);
  }
  const source = espeakSourceName();
  await cp(path.join(WORK, source), path.join(RELEASE, source));
}

/** Signs what goes out, once nothing changes it any more, with the version inside the signature. */
async function sign(file: string, version: string) {
  const name = path.basename(file);
  await rm(`${file}.sig`, { force: true });
  await run([...CLI, "signer", "sign", "--app-version", version, file]);
  if (!(await Bun.file(`${file}.sig`).exists())) {
    throw new ReleaseError(`${name} was not signed`);
  }
}

function find(bundles: string, ending: string): Promise<string> {
  const pattern = MADE.find(([suffix]) => ending.endsWith(suffix))?.[1];
  if (!pattern) throw new ReleaseError(`nothing makes ${ending}`);
  return onlyMatch(bundles, pattern);
}

async function onlyMatch(folder: string, pattern: string): Promise<string> {
  const found = await Array.fromAsync(
    new Bun.Glob(pattern).scan({
      cwd: folder,
      absolute: true,
      onlyFiles: false,
    }),
  );
  const [only] = found;
  if (!only || found.length > 1) {
    throw new ReleaseError(`${found.length} files are ${pattern}, not one`);
  }
  return only;
}

if (import.meta.main) {
  const { values } = parseArgs({
    options: { target: { type: "string" }, "no-sign": { type: "boolean" } },
  });
  await main(async () => {
    const target = values.target ?? (await hostTarget());
    if (!isTarget(target)) {
      throw new ReleaseError(`no release is made for ${target}`);
    }
    await build(target, !values["no-sign"]);
    console.log(path.relative(DESKTOP, RELEASE));
  });
}
