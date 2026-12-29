# Packaging and releases

How the app becomes the packages people install, and how an installed app moves to a new version. The scripts are in `desktop/scripts/release`, each with its usage in its first lines.

## What a release has

| System | To install | To update itself |
| --- | --- | --- |
| macOS 13.4 or newer, Apple Silicon | `fazer.ai.audie_<version>_aarch64.dmg` | `fazer.ai.audie_aarch64.app.tar.gz` |
| macOS 13.4 or newer, Intel | `fazer.ai.audie_<version>_x64.dmg` | `fazer.ai.audie_x86_64.app.tar.gz` |
| Windows 10 or newer | `_x64-setup.exe`, `_arm64-setup.exe`, and an `.msi` of each for companies | the same `-setup.exe` |
| Ubuntu 24.04 or newer | `_amd64.deb`, `_arm64.deb` | none: the `.deb` is updated by installing the next one |
| Other Linux | `_amd64.AppImage`, `_aarch64.AppImage` | the same `.AppImage` |

Beside them go a `.sig` for each file of the last column, `latest.json`, the source of eSpeak NG and the source of the libraries of each AppImage (`.AppImage-sources.tar`). The names are in `desktop/scripts/release/identity.ts`, and `verify.ts` refuses a file with another one.

## Building

`bun desktop/scripts/release/build.ts --no-sign` makes and checks every package of the system it runs on, in `desktop/target/packaging/release`. It builds eSpeak NG, gathers the licenses, runs Tauri with `desktop/app/tauri.release.conf.json`, gives each file its public name, and opens each one to check it. Without `--no-sign` it needs the key of the updates in `TAURI_SIGNING_PRIVATE_KEY`, and stops right away when it is not there.

On macOS, Finder draws the window of the `.dmg` while the image is made, so the build opens it for a moment. `macos/dmg-background.tiff` holds the picture in both densities. To change it, edit the `.svg`, export it as 660x400 and as 1320x800, and join the two with `tiffutil -cathidpicheck`. `macos/en.lproj` and `macos/pt.lproj` have the text of the microphone question.

`bun desktop/scripts/tauri.ts build` alone makes the development app, with another name and identifier, which installs beside the real one.

What each system needs, besides Bun and rustup:

- Ubuntu 24.04: the packages in `linux/packages.txt`, and `deb-src` on in the sources of apt.
- macOS: the Xcode tools and CMake.
- Windows: the Visual Studio build tools with C++, CMake, the Vulkan SDK and 7-Zip.

Build the Linux packages on the oldest Ubuntu we support. A `.deb` made on a newer one asks for libraries the older does not have.

## What cannot change

audie 0.4.1 is on people's machines, and it updates into this app only while these stay as they are. `identity.test.ts` fails when one changes.

| What | Value | If it changes |
| --- | --- | --- |
| Identifier | `ai.fazer.reader` | The app looks for its data somewhere else, and macOS asks for every permission again |
| Product name | `fazer.ai audie` | Windows and macOS install a second app |
| Program | `fazer-ai-audie` | The `.deb` becomes another package, and system shortcuts that call it stop |
| Upgrade code of the `.msi` | `ce9d1f34-e002-5ce7-a0c6-d5597f75438a` | Windows installs a second app |
| Publisher | none, except on Linux | The registry key of the Windows installers changes, and they install a second app |
| Key of the updates | id `EAAD73EC5CF53D66` | The installed app refuses the update |
| Apple team | `383PAYQ97S` | macOS asks for every permission again |
| Feed | `github.com/fazer-ai/audie`, `latest.json` of the last release | The installed app finds nothing |

The version is in `desktop/app/Cargo.toml` and in `package.json`, and the build stops when they differ.

`windows/rename-from-reader.nsh` removes what an older version left under the name it had before, `fazer.ai reader`, and the `.deb` replaces `fazer-ai-reader` for the same reason.

## eSpeak NG

eSpeak NG turns words into phonemes for the voices that need it. It is GPL-3.0, so it is a program of its own in the folder `espeak-ng` of the resources, which the app runs and never links. `espeak.ts` builds it from the commit in `espeak-ng/source.json`, with no sound output, and keeps only the data of the languages we use. The folder has its licenses and a `SOURCE.txt` that says where its source is: a file of the same release, which therefore has to be published with it.

After building, the script asks it for a sentence in each language and compares the answer with the one in `source.json`. When a new commit answers something else, listen to the voices before changing the expected answer.

## Other licenses

The folder `licenses` of the resources has our license, `NOTICE`, and `THIRD-PARTY.txt` with every crate and npm package of that build. Some components come without their text, so `notices/texts.json` says where each text is and its digest.

The AppImage carries WebKitGTK and other libraries of Ubuntu, most of them LGPL. `appimage.ts` writes which ones they are inside it, and packs their source. The tools that assemble it are pinned in `linux/appimage/tools.json`, and the build stops when a new version of Tauri uses another.

## The speech engine

On macOS the engine (ggml) is inside the program and uses Metal, or only the processor on Intel, where the shaders never finish compiling with some graphics cards. On Windows and Linux it is a set of libraries that travel with the app, which `speech.ts` builds: one for Vulkan and one or more for the CPU. The app picks when it starts, so it opens without Vulkan and on x86 processors from before AVX2.

On Linux they are in the folder `speech` of the resources, and the program looks for them there (`desktop/app/build.rs`). On Windows they are beside the program, with the files of the Visual C++ runtime that they and the app need, since a new Windows does not have them.

`cargo build` without the feature `vulkan` puts the engine inside the program, for the processor of the machine that builds. That is only for development.

## Macs with Intel

The voices run on ONNX Runtime, which comes compiled inside the crate `ort` for every system but this one: Microsoft no longer builds it for Intel Macs. The last version it built, 1.23.2, is in its NuGet package `Microsoft.ML.OnnxRuntime`. `intel.ts` downloads it, refuses a file with another digest than the one in `onnxruntime-intel.json`, and puts the library in `Contents/Frameworks` of the app. The app asks only for the API of 1.17, so the same code runs on both versions.

- **The version does not move there.** The other systems follow the crate, and Intel stays on 1.23.2, with its own notices in `notices/texts.json`. When the code needs a newer API, or a model needs a newer version, this version of the app ends.
- **The machine goes away.** The workflow builds it on `macos-15-intel`, the last one with Intel that GitHub offers, until around August 2027.
- **The processor.** The engine of the dictation is built with AVX2, FMA and BMI2, which every Mac that opens macOS 13 has. On another one the dictation says that the processor is too old.

## Microsoft Store

`build.ts` on Windows also makes `fazer.ai.audie_<version>_x64.msix`, or `_arm64.msix`, in `desktop/target/packaging/store`. `store.ts` opens the normal installer, takes out what only the installer uses, and adds the manifest and the icons of `windows/store`, so both have the same program. The package is not signed: the Store does that.

- **It never goes to the public release.** The workflow keeps it in an artifact of its own, `microsoft-store-*`, and `feed.ts` refuses a folder that has one.
- **The version** is the one of the app with one more in the first number: 0.6.1 is `1.6.1.0` there. The Store takes no version that starts with zero, and only one above the last. The app still shows 0.6.1.
- **The name and the publisher** are in `windows/store/identity.json`. The ones there now are provisional, for trying the package. The real ones are in the Partner Center, in the product identity of the app, and it refuses a package with others. They cannot change after that: Windows sees another name or publisher as another app.
- **The workflow tries it** with `try-store.ps1`: signs a copy with a certificate that lives as long as the machine, installs it, opens it, and runs the certification kit of Microsoft on x64, the only one of these machines that has it. The public release does not wait for it. A failure of a required test leaves the job red: do not send that package. The report is in `microsoft-store-report-*`.

To send it, download the two artifacts and put both files in the same submission. The Partner Center asks why the app needs `runFullTrust`: it is a desktop app that reads the selected text of other apps and types in them.

## Cutting a release

A person does it, from the first step to the last.

1. Change the version in `desktop/app/Cargo.toml`, `desktop/Cargo.lock` (the entry of `audie-app`) and `package.json`, and merge.
2. Start the workflow `Release` on `main` with `sign` on. It stops if the version is not above the published one.
3. The workflow ends in the draft release `v<version>`, with every file. It only gets there when every system was built, every file was checked and `latest.json` matches the signatures.
4. Install it on a machine that has the previous version, and see it open with its settings and permissions.
5. Write the notes and publish the draft. The repository has to be public: installed apps download with no account. From then on every one of them finds it, so this is the step to be sure of.

There is no going back to an older version: installed apps only move up. To undo a release, publish the older code with a higher version.

## Runners and secrets

Every system builds on the machines of GitHub, which are new for each job. Windows x64 and ARM64 each build on their own, and each installs what it made and opens it.

| Secret | For |
| --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Updates, on every system |
| `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD` | The "Developer ID Application" certificate, a `.p12` in base64 |
| `APPLE_API_KEY`, `APPLE_API_ISSUER`, `APPLE_API_KEY_P8` | Notarization: the id of the key, its issuer, and the content of the `.p8` |

## What is missing

- **Signature of the Windows installers.** The updates are signed with our key, but Windows shows an unknown publisher on the first install. Tauri signs them when `bundle.windows.signCommand` is set.
