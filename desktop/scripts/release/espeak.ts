// Builds eSpeak NG as the program that ships beside the app, in target/packaging/espeak-ng, which
// tauri.release.conf.json puts in the package. The app only ever runs it: it is GPL-3.0 and nothing
// here may link to it (desktop/packaging/README.md).
//
//   bun desktop/scripts/release/espeak.ts [--arch arm64|x86_64]
import { cp, mkdir, rm } from "node:fs/promises";
import path from "node:path";
import { parseArgs } from "node:util";
import source from "../../packaging/espeak-ng/source.json";
import { appVersion, espeakSourceName, releaseUrl } from "./identity";
import { DESKTOP, download, main, ReleaseError, run, WORK } from "./system";

const ESPEAK = path.join(WORK, "espeak-ng");
const PROGRAM = `espeak-ng${process.platform === "win32" ? ".exe" : ""}`;
const DATA = "espeak-ng-data";
export const ESPEAK_LICENSES = [
  "COPYING",
  "COPYING.APACHE",
  "COPYING.BSD2",
  "COPYING.UCD",
];
const UPSTREAM = `https://github.com/espeak-ng/espeak-ng/archive/${source.commit}.tar.gz`;

/** Only what turns text into phonemes: no sound output, no other synthesizer, no threads. */
const OPTIONS = [
  "-DCMAKE_BUILD_TYPE=Release",
  "-DBUILD_SHARED_LIBS=OFF",
  "-DBUILD_TESTING=OFF",
  "-DUSE_LIBPCAUDIO=OFF",
  "-DUSE_LIBSONIC=OFF",
  "-DUSE_MBROLA=OFF",
  "-DUSE_KLATT=OFF",
  "-DUSE_SPEECHPLAYER=OFF",
  "-DUSE_ASYNC=OFF",
  // Without these it clones sonic from git even when told not to use it.
  "-DSONIC_LIB=unused",
  "-DSONIC_INC=unused",
];

export async function buildEspeak(arch: string = process.arch) {
  const archive = path.join(WORK, espeakSourceName());
  await download(UPSTREAM, source.sha256, archive);

  const build = path.join(WORK, "espeak-ng-build");
  await rm(build, { recursive: true, force: true });
  await mkdir(build, { recursive: true });
  await run(["tar", "-xzf", archive, "-C", build]);
  const code = path.join(build, `espeak-ng-${source.commit}`);
  const objects = path.join(build, "objects");
  const options = [...OPTIONS, ...systemOptions(arch)];
  await run(["cmake", "-S", code, "-B", objects, ...options]);
  // `data` runs the new program to compile the dictionaries, so it also builds the program.
  await run([
    ...["cmake", "--build", objects, "--config", "Release"],
    ...["--target", "data", "--parallel", "4"],
  ]);

  await rm(ESPEAK, { recursive: true, force: true });
  for (const file of filesNeeded()) {
    await cp(path.join(objects, DATA, file), path.join(ESPEAK, DATA, file));
  }
  const program = path.join(ESPEAK, PROGRAM);
  await cp(builtProgram(objects), program);
  for (const license of ESPEAK_LICENSES) {
    await cp(path.join(code, license), path.join(ESPEAK, license));
  }
  await Bun.write(path.join(ESPEAK, "SOURCE.txt"), sourceOffer(options));
  await finishProgram(program);
  await checkEspeak(ESPEAK);
  await rm(build, { recursive: true, force: true });
}

function filesNeeded(): string[] {
  const languages = source.languages.flatMap((language) => language.files);
  return [...new Set([...source.sounds, ...languages])];
}

function systemOptions(arch: string): string[] {
  const intel = arch === "x64" || arch === "x86_64";
  switch (process.platform) {
    case "darwin":
      return [
        `-DCMAKE_OSX_ARCHITECTURES=${intel ? "x86_64" : "arm64"}`,
        `-DCMAKE_OSX_DEPLOYMENT_TARGET=${process.env.MACOSX_DEPLOYMENT_TARGET ?? "13.4"}`,
      ];
    case "win32":
      return [
        ...["-A", intel ? "x64" : "ARM64"],
        // The C runtime inside the program: a new Windows may not have the shared one.
        "-DCMAKE_POLICY_DEFAULT_CMP0091=NEW",
        "-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded",
        // MSVC 14.52 refuses the `__has_include_next` of its headers, which older ones took as 0. The
        // first two are what CMake passes when it is told nothing.
        "-DCMAKE_C_FLAGS=/DWIN32 /D_WINDOWS /D__has_include_next=0",
      ];
    default:
      return [];
  }
}

/** Visual Studio puts each configuration in a folder of its own. */
function builtProgram(objects: string): string {
  const folder = process.platform === "win32" ? "src/Release" : "src";
  return path.join(objects, folder, PROGRAM);
}

/** Drops the symbols and, on macOS, signs: Tauri signs the app but no program among its resources,
 * and Apple refuses to notarize an app with one that is not signed. */
async function finishProgram(program: string) {
  if (process.platform === "win32") return;
  await run(["strip", program]);
  if (process.platform !== "darwin") return;
  const identity = process.env.APPLE_SIGNING_IDENTITY;
  await run([
    ...["codesign", "--force", "--options", "runtime"],
    identity ? "--timestamp" : "--timestamp=none",
    ...["--sign", identity ?? "-", program],
  ]);
}

/** Asks for a sentence in every language, as the app does, and compares with what audie 0.4.1 got.
 * The voices were chosen by ear over those phonemes, so another answer is another voice. */
export async function checkEspeak(folder: string) {
  for (const { voice, text, ipa } of source.languages) {
    const answer = await run(
      [
        ...[path.join(folder, PROGRAM), "-q", "--ipa", "--tie=^"],
        ...["-v", voice, "--path", DATA],
      ],
      { cwd: folder, input: `${text}\n` },
    );
    if (answer.trim() !== ipa) {
      throw new ReleaseError(
        `espeak-ng reads ${voice} as "${answer.trim()}", expected "${ipa}"`,
      );
    }
  }
}

function sourceOffer(options: string[]): string {
  return `eSpeak NG ${source.version}

This folder holds eSpeak NG, a program of its own, which fazer.ai audie runs to turn words into phonemes. It is free software under the GNU General Public License, version 3 or later (COPYING). It is not part of fazer.ai audie, whose own license does not apply to it.

Its complete source, unmodified, is published with the release of the app this copy came in:

  ${releaseUrl(appVersion())}/${espeakSourceName()}
  SHA-256 ${source.sha256}

and it is the commit ${source.commit} of https://github.com/espeak-ng/espeak-ng. To build this program from it:

  cmake -S . -B build ${options.map((option) => (option.includes(" ") ? `"${option}"` : option)).join(" ")}
  cmake --build build --config Release --target data

The folder ${DATA} is the part of build/${DATA} that the app reads, unmodified.
`;
}

if (import.meta.main) {
  const { values } = parseArgs({ options: { arch: { type: "string" } } });
  await main(async () => {
    await buildEspeak(values.arch);
    console.log(path.relative(DESKTOP, ESPEAK));
  });
}
