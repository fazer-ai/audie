// The libraries of the speech engine on Windows and Linux. They travel beside the app, one for each
// kind of processor, so it opens on a computer without Vulkan and uses the graphics card of the others.
import { copyFile, readdir, rm } from "node:fs/promises";
import path from "node:path";
import { DESKTOP, ReleaseError, run, WORK } from "./system";

const LIBRARIES = path.join(WORK, "speech");
export const FEATURES = ["--features", "vulkan"];

/** Builds them, and gives what Tauri needs to know to bring them. Windows looks for libraries beside
 * the program, and on Linux the program has the way to the folder (desktop/app/build.rs). */
export async function buildSpeech(target: string) {
  await rm(LIBRARIES, { recursive: true, force: true });
  // Before the app, whose build asks for every file it brings.
  await run(
    [
      ...["cargo", "build", "--release", "--locked", "--target", target],
      ...["-p", "audie-stt-ggml", ...FEATURES],
    ],
    {
      cwd: DESKTOP,
      env: { AUDIE_SPEECH_LIBRARIES: LIBRARIES, ...compilerOf(target) },
      show: true,
    },
  );
  if (target.includes("windows")) await addRuntime(target);
  const libraries = await readdir(LIBRARIES).catch(() => []);
  checkLibraries(libraries);
  const folder = target.includes("windows") ? "./" : "speech/";
  return {
    bundle: {
      resources: Object.fromEntries(
        libraries.map((name) => [
          `../target/packaging/speech/${name}`,
          `${folder}${name}`,
        ]),
      ),
    },
  };
}

/** The engine refuses the compiler of Visual Studio on ARM, and takes clang, which Visual Studio's own
 * generator does not run. */
export function compilerOf(target: string): Record<string, string> {
  if (target !== "aarch64-pc-windows-msvc") return {};
  return {
    CC_aarch64_pc_windows_msvc: "clang-cl",
    CXX_aarch64_pc_windows_msvc: "clang-cl",
    CMAKE_GENERATOR_aarch64_pc_windows_msvc: "Ninja",
  };
}

/** What the app and the engine need of Visual C++. A new Windows does not have it, and there the app
 * would not even open. Microsoft lets these files travel beside a program. */
const RUNTIME = [
  ...["msvcp140.dll", "msvcp140_1.dll"],
  ...["vcruntime140.dll", "vcruntime140_1.dll"],
];

async function addRuntime(target: string) {
  const installer = path.join(
    process.env["ProgramFiles(x86)"] ?? "C:/Program Files (x86)",
    "Microsoft Visual Studio/Installer/vswhere.exe",
  );
  const studio = await run([
    ...[installer, "-latest", "-products", "*", "-property"],
    "installationPath",
  ]);
  const arch = target.startsWith("aarch64") ? "arm64" : "x64";
  const folders = await Array.fromAsync(
    new Bun.Glob(`*/${arch}/Microsoft.VC*.CRT`).scan({
      cwd: path.join(studio.trim(), "VC/Redist/MSVC"),
      absolute: true,
      onlyFiles: false,
    }),
  );
  const folder = folders
    .sort((a, b) => a.localeCompare(b, "en", { numeric: true }))
    .at(-1);
  if (!folder) throw new ReleaseError(`no Visual C++ runtime for ${arch}`);
  for (const name of RUNTIME) {
    await copyFile(path.join(folder, name), path.join(LIBRARIES, name));
  }
}

/** Every file of the Visual C++ runtime that a program asks for is in the package. */
export async function checkRuntime(opened: string) {
  const files = await Array.fromAsync(
    new Bun.Glob("**/*.{exe,dll}").scan({ cwd: opened, absolute: true }),
  );
  const inside = new Set(
    files.map((file) => path.basename(file).toLowerCase()),
  );
  for (const file of files) {
    const missing = runtimeOf(await Bun.file(file).bytes()).filter(
      (name) => !inside.has(name),
    );
    if (missing.length > 0) {
      throw new ReleaseError(
        `${path.basename(file)} needs ${missing.join(", ")}, not in the package`,
      );
    }
  }
}

/** The names of its files written in a program, which is how the program asks for them. */
export function runtimeOf(program: Uint8Array): string[] {
  const text = Buffer.from(program).toString("latin1");
  const names =
    text.match(/(?:msvcp|vcruntime|vcomp|concrt)\d+\w*\.dll/gi) ?? [];
  return [...new Set(names.map((name) => name.toLowerCase()))].sort();
}

/** The engine looks for the processors in its own folder, and with none it hears nothing. */
export async function checkSpeech(opened: string) {
  const engines = await Array.fromAsync(
    new Bun.Glob("**/{libtranscribe.so*,transcribe.dll}").scan(opened),
  );
  const [engine] = engines;
  if (!engine || engines.length > 1) {
    throw new ReleaseError(
      `the package has ${engines.length} speech engines, not one`,
    );
  }
  checkLibraries(await readdir(path.join(opened, path.dirname(engine))));
}

export function checkLibraries(names: string[]) {
  const has = (library: string) =>
    names.some((name) => name.replace(/^lib/, "").startsWith(library));
  const missing = [
    "transcribe.",
    "ggml.",
    "ggml-base.",
    "ggml-cpu",
    "ggml-vulkan.",
  ].filter((library) => !has(library));
  if (missing.length > 0) {
    throw new ReleaseError(`the speech engine has no ${missing.join(", ")}`);
  }
}
