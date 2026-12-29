// The package for the Microsoft Store: what is inside the normal installer, in the format of the
// Store. A person sends it to the Partner Center, which signs it (desktop/packaging/README.md).
import { cp, mkdir, readdir, rm } from "node:fs/promises";
import path from "node:path";
import release from "../../app/tauri.release.conf.json";
import identity from "../../packaging/windows/store/identity.json";
import { BINARY } from "./identity";
import { DESKTOP, ReleaseError, run, WORK } from "./system";
import { checkContents } from "./verify";

const SOURCE = path.join(DESKTOP, "packaging/windows/store");
const LAYOUT = path.join(WORK, "store-layout");
/** Not the folder of the release: what is there goes to the public page. */
const STORE = path.join(WORK, "store");
const PROGRAM = `${BINARY}.exe`;

type Processor = "x64" | "arm64";

/** The Store takes no version that starts with zero, and keeps the last number for itself. Adding
 * one to the first number keeps the order between any two versions. */
export function storeVersion(version: string): string {
  const parts = /^(\d+)\.(\d+)\.(\d+)$/.exec(version)?.slice(1).map(Number);
  const [major, minor, patch] = parts ?? [];
  if (major === undefined || minor === undefined || patch === undefined) {
    throw new ReleaseError(`${version} is no version of the app`);
  }
  if (Math.max(major + 1, minor, patch) > 65_535) {
    throw new ReleaseError(`${version} does not fit in a version of Windows`);
  }
  return `${major + 1}.${minor}.${patch}.0`;
}

export function storeManifest(
  template: string,
  version: string,
  processor: Processor,
): string {
  const values: Record<string, string> = {
    NAME: identity.name,
    PUBLISHER: identity.publisher,
    PUBLISHER_NAME: identity.publisherDisplayName,
    VERSION: storeVersion(version),
    ARCH: processor,
    PROGRAM,
    DESCRIPTION: release.bundle.shortDescription,
  };
  return template.replace(/\{([A-Z_]+)\}/g, (_, name: string) => {
    const value = values[name];
    if (!value)
      throw new ReleaseError(`the manifest of the Store asks ${name}`);
    return Bun.escapeHTML(value);
  });
}

/** Makes the package out of the installer, so that both have the same program. */
export async function buildStorePackage(
  installer: string,
  version: string,
  processor: Processor,
) {
  await rm(LAYOUT, { recursive: true, force: true });
  await rm(STORE, { recursive: true, force: true });
  await mkdir(STORE, { recursive: true });
  await run(["7z", "x", "-y", `-o${LAYOUT}`, installer]);
  for (const name of await readdir(LAYOUT)) {
    // What only the installer uses.
    if (name.startsWith("$") || name === "uninstall.exe") {
      await rm(path.join(LAYOUT, name), { recursive: true });
    }
  }
  if (!(await Bun.file(path.join(LAYOUT, PROGRAM)).exists())) {
    throw new ReleaseError(`the installer has no ${PROGRAM}`);
  }
  await checkContents(LAYOUT);

  await cp(path.join(SOURCE, "Assets"), path.join(LAYOUT, "Assets"), {
    recursive: true,
  });
  const template = await Bun.file(path.join(SOURCE, "AppxManifest.xml")).text();
  const manifest = path.join(LAYOUT, "AppxManifest.xml");
  await Bun.write(manifest, storeManifest(template, version, processor));

  // The index of the icons, by size and by theme.
  const config = path.join(WORK, "priconfig.xml");
  await run([
    ...[tool("makepri"), "createconfig", "/o", "/dq", "pt-BR"],
    ...["/pv", "10.0.0", "/cf", config],
  ]);
  // Without this, each size goes to an index of its own, for packages we do not make.
  const asked = await Bun.file(config).text();
  await Bun.write(config, asked.replace(/<packaging>.*?<\/packaging>/s, ""));
  await run([
    ...[tool("makepri"), "new", "/o", "/pr", SOURCE, "/cf", config],
    ...["/mn", manifest, "/of", path.join(LAYOUT, "resources.pri")],
  ]);
  const file = `fazer.ai.audie_${version}_${processor}.msix`;
  await run([
    ...[tool("makeappx"), "pack", "/o", "/d", LAYOUT],
    ...["/p", path.join(STORE, file)],
  ]);
  console.log(`${file} is right`);
}

/** From the SDK that the compiler of Visual Studio opened. The ones for x64 run on ARM too. */
function tool(name: string): string {
  const folder = process.env.WindowsSdkVerBinPath;
  if (!folder)
    throw new ReleaseError("the compiler of Visual Studio is not open");
  return path.join(folder, "x64", `${name}.exe`);
}
