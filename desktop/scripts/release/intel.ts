// What the version for Macs with an Intel processor needs that the others do not. The crate that runs the
// voices has no ONNX Runtime for them, so it comes from Microsoft's NuGet package, as a library that
// travels inside the app (desktop/packaging/README.md).
import { copyFile, mkdir, rm } from "node:fs/promises";
import path from "node:path";
import pinned from "../../packaging/onnxruntime-intel.json";
import { download, ReleaseError, run, WORK } from "./system";

export const INTEL_MAC = "x86_64-apple-darwin";
const FOLDER = path.join(WORK, "onnxruntime");

/** The engine of the dictation takes the instructions of its machine as they are told here. Every Mac that
 * opens macOS 13 has these, and the app says so where they are missing (stt-ggml, `is_processor_enough`). */
const PROCESSOR = ["AVX2", "FMA", "BMI2"].map((name) => `-DGGML_${name}=ON`);

/** Leaves the library ready, and gives what cargo and Tauri need to know about it. */
export async function prepareIntel() {
  await rm(FOLDER, { recursive: true, force: true });
  await mkdir(FOLDER, { recursive: true });
  const archive = path.join(WORK, "downloads", pinned.sha256);
  await download(pinned.url, pinned.sha256, archive);
  await run(["unzip", "-q", "-j", archive, pinned.member, "-d", FOLDER]);
  // One name for the linker, and the other is how the program asks for it.
  const library = path.join(FOLDER, pinned.name);
  await copyFile(path.join(FOLDER, "libonnxruntime.dylib"), library);
  const asked = (await run(["otool", "-D", library])).trim().split("\n").at(-1);
  if (asked !== `@rpath/${pinned.name}`) {
    throw new ReleaseError(`the ONNX Runtime for Intel is asked by ${asked}`);
  }
  return {
    config: { bundle: { macOS: { frameworks: [library] } } },
    env: {
      ORT_LIB_PATH: FOLDER,
      ORT_PREFER_DYNAMIC_LINK: "1",
      TRANSCRIBE_CMAKE_ARGS: PROCESSOR.join(" "),
    },
  };
}
