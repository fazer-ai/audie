import { describe, expect, test } from "bun:test";
import { libraries, libraryNames, ownersOf } from "./appimage";
import { missingPackages } from "./linux";
import { foreignLibraries, neededMacos } from "./macos";
import { checkLibraries, runtimeOf } from "./speech";
import { checkSize } from "./verify";

describe("a program for macOS", () => {
  const commands =
    "      cmd LC_BUILD_VERSION\n    minos 13.4\n      sdk 27.0\n";

  test("needs the macOS it was built for", () => {
    expect(neededMacos(commands, "_malloc\n")).toBe("13.4");
    expect(() => neededMacos("", "")).toThrow();
  });

  test("needs a newer one for what it takes from libc++", () => {
    const symbols = "_malloc\n__ZNSt3__13pmr20get_default_resourceEv\n";
    expect(neededMacos(commands, symbols)).toBe("14.0");
  });

  test("loads only what every Mac or the app has", () => {
    const listed = [
      "app:",
      "\t/usr/lib/libSystem.B.dylib (compatibility version 1.0.0)",
      "\t/System/Library/Frameworks/AppKit.framework/AppKit (compatibility)",
      "\t/opt/homebrew/opt/pcaudiolib/lib/libpcaudio.0.dylib (compatibility)",
      "\t@rpath/libonnxruntime.1.23.2.dylib (compatibility version 0.0.0)",
    ].join("\n");
    const homebrew = "/opt/homebrew/opt/pcaudiolib/lib/libpcaudio.0.dylib";
    const runtime = "libonnxruntime.1.23.2.dylib";
    expect(foreignLibraries(listed, [runtime])).toEqual([homebrew]);
    expect(foreignLibraries(listed, ["another.dylib"])).toEqual([
      homebrew,
      `@rpath/${runtime}`,
    ]);
  });
});

test("the Ubuntu package asks for every library its program loads", () => {
  const depends = "libgtk-3-0t64 (>= 3.24), libasound2t64 | liboss4, libc6";
  expect(missingPackages(["libc6", "libasound2t64"], depends)).toEqual([]);
  expect(missingPackages(["libc6", "libxdo3"], depends)).toEqual(["libxdo3"]);
});

describe("the libraries of the AppImage", () => {
  test("are told from the files of the app", () => {
    const files = [
      "AppRun",
      "usr/bin/fazer-ai-audie",
      "usr/lib/libgtk-3.so.0",
      "usr/lib/gdk-pixbuf-2.0/2.10.0/loaders/libsvg.so",
      "usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache",
      "usr/lib/webkit2gtk-4.1/WebKitWebProcess",
      "usr/lib/fazer.ai audie/espeak-ng/espeak-ng",
      "usr/lib/gstreamer-1.0/libgsttauriasset.so",
    ];
    expect(libraryNames(files)).toEqual([
      "WebKitWebProcess",
      "libgtk-3.so.0",
      "libsvg.so",
    ]);
  });

  test("are found in the packages that own them", () => {
    const output = [
      "diversion by x from: /usr/lib/a.so",
      "libgtk-3-0t64:arm64: /usr/lib/libgtk-3.so.0",
      "libgtk-3-0t64:arm64, other: /usr/lib/b.so",
    ].join("\n");
    expect(ownersOf(output)).toEqual(["libgtk-3-0t64:arm64", "other"]);
  });

  test("are listed with where their source is", () => {
    const one = { name: "libz", version: "1", source: "zlib=1.0" };
    const text = libraries([one], "https://example.com/sources.tar");
    expect(text).toContain("libz 1 (source zlib=1.0)");
    expect(text).toContain("https://example.com/sources.tar");
  });
});

test("a package that lost the app, or grew too much, does not go out", () => {
  expect(() => checkSize("x", 32_000_000, 60)).not.toThrow();
  expect(() => checkSize("x", 2_000_000, 60)).toThrow("2.0 MB");
  expect(() => checkSize("x", 61_000_000, 60)).toThrow("61.0 MB");
});

test("the speech engine comes with a processor to run on", () => {
  const linux = [
    ...["libtranscribe.so.0.6", "libggml.so.1", "libggml-base.so.1"],
    ...["libggml-cpu.so", "libggml-vulkan.so"],
  ];
  const windows = [
    ...["transcribe.dll", "ggml.dll", "ggml-base.dll"],
    ...["ggml-cpu-haswell.dll", "ggml-vulkan.dll", "fazer-ai-audie.exe"],
  ];
  expect(() => checkLibraries(linux)).not.toThrow();
  expect(() => checkLibraries(windows)).not.toThrow();
  const without = linux.filter((name) => name !== "libggml-cpu.so");
  expect(() => checkLibraries(without)).toThrow("ggml-cpu");
});

test("a program says which files of the Visual C++ runtime it needs", () => {
  const program = Buffer.from(
    "\0KERNEL32.dll\0MSVCP140.dll\0VCRUNTIME140_1.dll\0MSVCP140.dll\0",
  );
  expect(runtimeOf(program)).toEqual(["msvcp140.dll", "vcruntime140_1.dll"]);
});
