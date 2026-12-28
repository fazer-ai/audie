// What has to be true of the macOS app before it is published.
import { existsSync, lstatSync, readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { ReleaseError, run } from "./system";

const MACHO = ["cffaedfe", "cafebabe"];

/** What the libc++ of the system only has from some macOS on. A static library built for a newer one
 * leaves no other trace, and the app then does not open on the older: it happened to audie 0.2.0. */
const NEWER_LIBCXX: [RegExp, string][] = [
  [/__ZNSt3__18to_charsEPcS0_[def]/, "13.3"],
  [/__ZNSt3__122__libcpp_verbose_abort/, "13.3"],
  [/__ZNSt3__13pmr/, "14.0"],
];

export async function checkMacApp(app: string) {
  const minimum = await plistValue(app, "LSMinimumSystemVersion");
  const problems: string[] = [];
  const inside = readdirSync(path.join(app, "Contents"), { recursive: true })
    .map(String)
    .flatMap((file) => /^Frameworks\/([^/]+)$/.exec(file)?.[1] ?? []);
  for (const file of programsIn(path.join(app, "Contents"))) {
    const name = path.relative(app, file);
    const [commands, libraries, symbols] = await Promise.all([
      run(["otool", "-l", file]),
      run(["otool", "-L", file]),
      run(["nm", "-u", file]),
    ]);
    const needed = neededMacos(commands, symbols);
    if (Bun.semver.order(full(needed), full(minimum)) > 0) {
      problems.push(`${name} needs macOS ${needed}, the app says ${minimum}`);
    }
    for (const library of foreignLibraries(libraries, inside)) {
      problems.push(`${name} loads ${library}, which no other Mac has`);
    }
  }
  if (problems.length > 0) throw new ReleaseError(problems.join("\n"));
}

/** Finder keeps the places of the icons and the picture behind them in these two. The bundler skips
 * both without a word when it thinks it is on a runner, and the window opens with loose icons. */
export function checkImageLayout(mounted: string) {
  for (const file of [".DS_Store", ".background/dmg-background.tiff"]) {
    if (!existsSync(path.join(mounted, file))) {
      throw new ReleaseError(`the disk image has no ${file}`);
    }
  }
}

/** macOS asks for the microphone in its own language, with the text of these folders. */
export async function checkMacLanguages(app: string) {
  const key = "NSMicrophoneUsageDescription";
  const texts = await Promise.all(
    ["en", "pt"].map((language) => {
      const file = `Contents/Resources/${language}.lproj/InfoPlist.strings`;
      return run(["plutil", "-extract", key, "raw", path.join(app, file)]);
    }),
  );
  if (new Set(texts).size !== texts.length) {
    throw new ReleaseError("the microphone question has one language");
  }
}

/** The signature closes the whole app, the program of eSpeak NG included. */
export async function checkMacSignature(app: string) {
  await run(["codesign", "--verify", "--deep", "--strict", app]);
}

/** Tauri has Apple approve the app, but not the disk image it then puts it in, and the browser marks
 * the image. Uses the same key, from the variables Tauri reads. */
export async function notarizeImage(image: string) {
  const key = ["APPLE_API_KEY_PATH", "APPLE_API_KEY", "APPLE_API_ISSUER"];
  const [file, id, issuer] = key.map((name) => {
    const value = process.env[name];
    if (!value) throw new ReleaseError(`no ${name} to notarize with`);
    return value;
  }) as [string, string, string];
  await run([
    ...["xcrun", "notarytool", "submit", image, "--wait", "--timeout", "4h"],
    ...["--key", file, "--key-id", id, "--issuer", issuer],
  ]);
  // Fails when Apple did not approve it.
  await run(["xcrun", "stapler", "staple", image]);
}

/** Signed by us, and with the ticket of Apple inside, so it opens without a network too. */
export async function checkNotarized(app: string, team: string) {
  await run([
    ...["codesign", "--verify", "--strict"],
    `-R=anchor apple generic and certificate leaf[subject.OU] = "${team}"`,
    app,
  ]);
  await run(["xcrun", "stapler", "validate", app]);
  await run(["spctl", "--assess", "--type", "execute", app]);
}

export async function plistValue(app: string, key: string): Promise<string> {
  const plist = path.join(app, "Contents/Info.plist");
  return (await run(["plutil", "-extract", key, "raw", plist])).trim();
}

/** The oldest macOS a program opens on, from its load commands and the symbols it asks for. */
export function neededMacos(commands: string, symbols: string): string {
  const own = [...commands.matchAll(/^\s*minos (\S+)/gm)].map(
    ([, version = ""]) => version,
  );
  if (own.length === 0) throw new ReleaseError("a program names no macOS");
  const asked = NEWER_LIBCXX.filter(([symbol]) => symbol.test(symbols));
  return [...own, ...asked.map(([, version]) => version)].reduce((a, b) =>
    Bun.semver.order(full(a), full(b)) > 0 ? a : b,
  );
}

/** From `otool -L`: what is neither of the system nor one of the libraries `inside` the app. */
export function foreignLibraries(
  libraries: string,
  inside: string[],
): string[] {
  return [...libraries.matchAll(/^\t(\S+) \(/gm)]
    .map(([, library = ""]) => library)
    .filter((library) => !/^(\/usr\/lib|\/System)\//.test(library))
    .filter((library) => !inside.some((name) => library === `@rpath/${name}`));
}

/** `13.4` as the three numbers a version has here. */
function full(version: string): string {
  return [...version.split("."), "0", "0"].slice(0, 3).join(".");
}

function programsIn(folder: string): string[] {
  return readdirSync(folder)
    .map((entry) => path.join(folder, entry))
    .flatMap((file) => {
      const stat = lstatSync(file);
      if (stat.isDirectory()) return programsIn(file);
      if (!stat.isFile() || stat.size < 4) return [];
      const start = readFileSync(file).subarray(0, 4).toString("hex");
      return MACHO.includes(start) ? [file] : [];
    });
}
