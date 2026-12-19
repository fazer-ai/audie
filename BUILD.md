# Build Instructions

This guide covers how to set up the development environment and build fazer.ai reader from source.

## Prerequisites

### All Platforms

- [Rust](https://rustup.rs/) (latest stable)
- [Bun](https://bun.sh/) package manager
- [Tauri Prerequisites](https://tauri.app/start/prerequisites/)

### Platform-Specific Requirements

#### macOS

- Xcode Command Line Tools: `xcode-select --install`

#### Windows

- Microsoft C++ Build Tools or Visual Studio 2019/2022 with C++ development tools

#### Linux

```bash
# Ubuntu/Debian
sudo apt update
sudo apt install build-essential libasound2-dev pkg-config libssl-dev libvulkan-dev \
  vulkan-tools libgtk-3-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev \
  librsvg2-dev libgtk-layer-shell0 libgtk-layer-shell-dev patchelf cmake

# Fedora/RHEL
sudo dnf groupinstall "Development Tools"
sudo dnf install alsa-lib-devel pkgconf openssl-devel vulkan-devel \
  gtk3-devel webkit2gtk4.1-devel libappindicator-gtk3-devel librsvg2-devel \
  gtk-layer-shell gtk-layer-shell-devel cmake

# Arch Linux
sudo pacman -S base-devel alsa-lib pkgconf openssl vulkan-devel \
  gtk3 webkit2gtk-4.1 libappindicator-gtk3 librsvg gtk-layer-shell cmake
```

## Setup and Development

```bash
# Clone the repository
git clone https://github.com/fazer-ai/reader.git
cd reader

# Install frontend dependencies
bun install

# Run in development mode
bun run tauri dev

# On macOS, if you hit a CMake error:
CMAKE_POLICY_VERSION_MINIMUM=3.5 bun run tauri dev

# Build a release binary
bun run tauri build
```

`tauri build` also runs `bun run notices`, which writes `src-tauri/resources/THIRD-PARTY-NOTICES.txt` with the licenses of the Rust crates, the ONNX Runtime build and the npm packages that ship for the target, so a local installer carries them too. A local build bundles only the eSpeak NG data (tracked in the repository, provenance in `licenses/espeak-ng-data/`). The `espeak-ng` program, its license texts and its source provenance are added by the CI bundle steps.

### The dev app runs apart from an installed release

`bun run tauri dev` goes through `scripts/tauri.ts`, which adds `--config src-tauri/tauri.dev.conf.json` to `tauri dev` and to nothing else. That overlay gives the dev app the identifier `ai.fazer.reader.dev` and the product name `fazer.ai reader dev`, so it has its own app data and logs (`~/Library/Application Support/ai.fazer.reader.dev` and `~/Library/Logs/ai.fazer.reader.dev` on macOS), its own keychain service, and its own single-instance socket. It never reads, migrates or deletes the models, settings, history or secrets of an installed release on the same machine. The dev app also defaults to other shortcuts (Ctrl+Option+Space to read on macOS, Ctrl+Alt+Space elsewhere, and Ctrl+Option+P or Ctrl+Alt+P as the play/pause key once you turn play/pause on in its settings), never checks for updates, never adds or removes a login item, says "(dev)" in the window title, the tray tooltip and the tray menu, and on Linux runs under the process name `reader-dev`, so the release's `pkill -USR2 -n fazer-ai-reader` never reaches it (use `pkill -USR2 -n reader-dev` to signal the dev app). Saved bindings are kept as they are. All of this follows the identifier, not the build profile: `tauri dev --release` is still the dev app, and `tauri build` (with or without `--debug`) keeps `ai.fazer.reader` and the release shortcuts, which `tests/unit/devIdentity.test.ts` and `src-tauri/src/app_identity.rs` check.

No model download is required for development. On first launch, fazer.ai reader prompts the user to download the TTS model (~115 MB) automatically.

## Linting and Formatting

```bash
bun run lint          # ESLint
bun run lint:fix      # ESLint with auto-fix
bun run format        # Prettier + cargo fmt
bun run format:check  # Check formatting without changes
```

Run these before submitting a pull request.
