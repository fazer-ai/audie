// The AppImage. Tauri assembles it, and this pins the tools it does that with, takes out the library
// that breaks it, and adds the licenses and the source of the libraries that come from Ubuntu, most
// of them LGPL.
import { chmod, cp, mkdir, readdir, rename, rm } from "node:fs/promises";
import path from "node:path";
import release from "../../app/tauri.release.conf.json";
import pinned from "../../packaging/linux/appimage/tools.json";
import { releaseUrl } from "./identity";
import { DESKTOP, download, ReleaseError, run, WORK } from "./system";

export type Arch = "aarch64" | "x86_64";

const CACHE = path.join(WORK, "tools");
const TOOLS = path.join(CACHE, "tauri");
const LICENSES = path.join(DESKTOP, "packaging/linux/appimage");
/** Where Tauri puts the resources of the app, in every package for Linux. */
const RESOURCES = `usr/lib/${release.productName}/`;
/** The only library that Tauri brings, with its own license, which THIRD-PARTY.txt has. */
const TAURI_PLUGIN = "libgsttauriasset.so";
const NOTICES = "usr/share/doc/fazer-ai-audie/appimage";

const file = (name: string, arch: Arch) =>
  path.join(TOOLS, name.replaceAll("{arch}", arch));

/** Puts every tool where the bundler looks before it downloads one. */
export async function installTools(arch: Arch) {
  for (const { file: name, url, sha256 } of pinned.tools) {
    const to = file(name, arch);
    await download(url.replaceAll("{arch}", arch), sha256[arch], to);
    await chmod(to, 0o755);
  }
}

export function toolsEnv(arch: Arch) {
  return {
    XDG_CACHE_HOME: CACHE,
    // The tools are AppImages, and a build machine has no FUSE to mount them with.
    APPIMAGE_EXTRACT_AND_RUN: "1",
    ARCH: arch,
    // Without it the tool downloads whatever the last one is.
    LDAI_RUNTIME_FILE: file("audie-runtime-{arch}", arch),
  };
}

/** Throws if the bundler downloaded a tool of its own, which a new version of it does. */
export async function checkTools(arch: Arch) {
  const known = [
    ...pinned.tools.map((tool) => file(tool.file, arch)),
    // This one is inside the CLI, which writes it here.
    file(`gstreamer-1.0/{arch}/${TAURI_PLUGIN}`, arch),
  ];
  const found = new Bun.Glob("**/*").scan({ cwd: TOOLS, absolute: true });
  for await (const tool of found) {
    if (!known.includes(tool)) {
      throw new ReleaseError(
        `Tauri now uses ${path.relative(TOOLS, tool)}: pin it in packaging/linux/appimage/tools.json`,
      );
    }
  }
}

/** Packs `appDir` again into `to`, with the source of its libraries beside it. */
export async function finishAppImage(
  appDir: string,
  to: string,
  arch: Arch,
  version: string,
) {
  // The graphics driver of the machine needs its own copy, and a second one closes the app where the
  // system is newer than the one that built it.
  await run(["find", appDir, "-name", "libwayland-client.so*", "-delete"]);
  const engine = await joinEngine(appDir);
  const packages = await packagesIn(appDir, engine);
  const sources = `${path.basename(to)}${SOURCES}`;
  await packSources(packages, path.join(path.dirname(to), sources));
  await writeNotices(
    path.join(appDir, NOTICES),
    packages,
    `${releaseUrl(version)}/${sources}`,
  );
  await run(
    [
      file(
        "linuxdeploy-plugin-appimage-{arch}/linuxdeploy-plugin-appimage.AppImage",
        arch,
      ),
      ...["--appdir", appDir],
    ],
    { env: { ...toolsEnv(arch), LDAI_OUTPUT: to, LDAI_NO_APPSTREAM: "1" } },
  );
}

/** The assembler copies the libraries the app loads by name into `usr/lib`, and the app then looks only
 * there. The speech engine looks for its processors beside itself, so all of it goes there too. */
async function joinEngine(appDir: string): Promise<string[]> {
  const folder = path.join(appDir, RESOURCES, "speech");
  const names = await readdir(folder);
  for (const name of names) {
    await rename(path.join(folder, name), path.join(appDir, "usr/lib", name));
  }
  await rm(folder, { recursive: true });
  return names;
}

/** What the name of the archive with the sources adds to the name of the AppImage. */
export const SOURCES = "-sources.tar";

export type Package = { name: string; version: string; source: string };

async function packagesIn(
  appDir: string,
  engine: string[],
): Promise<Package[]> {
  const files = await Array.fromAsync(
    new Bun.Glob("**/*").scan({ cwd: appDir, dot: true }),
  );
  const names = libraryNames(files).filter((name) => !engine.includes(name));
  // It fails, naming them, when one belongs to no package: its license would be unknown.
  const owners = await run(["dpkg", "-S", ...names.map((name) => `*/${name}`)]);
  const format = `\${binary:Package}\\t\${Version}\\t\${source:Package}=\${source:Version}\\n`;
  const listed = await run([
    ...["dpkg-query", "--show", `--showformat=${format}`],
    ...ownersOf(owners),
  ]);
  return listed
    .trim()
    .split("\n")
    .map((line) => {
      const [name = "", version = "", source = ""] = line.split("\t");
      return { name: name.split(":")[0] ?? "", version, source };
    });
}

/** The programs and libraries among the files, which is what was copied from Ubuntu. The app, what it
 * brings and the start of the AppImage are not from there. */
export function libraryNames(files: string[]): string[] {
  const names = files
    .filter((name) => /^usr\/lib\//.test(name) && !name.startsWith(RESOURCES))
    .map((name) => path.basename(name))
    .filter((name) => /\.so(\.|$)|^[^.]+$/.test(name))
    .filter((name) => name !== TAURI_PLUGIN);
  return [...new Set(names)].toSorted();
}

/** From `dpkg -S`, whose lines are `package:arch, other: /path`. */
export function ownersOf(output: string): string[] {
  const owners = output
    .split("\n")
    .filter((line) => line.includes(": /") && !line.startsWith("diversion"))
    .flatMap((line) => line.slice(0, line.lastIndexOf(": /")).split(", "));
  return [...new Set(owners)].toSorted();
}

/** As Ubuntu publishes them, patches included. Needs `deb-src` in the sources of apt. */
async function packSources(packages: Package[], to: string) {
  const folder = path.join(WORK, "appimage-sources");
  await rm(folder, { recursive: true, force: true });
  await mkdir(folder, { recursive: true });
  const sources = [...new Set(packages.map(({ source }) => source))];
  await run(["apt-get", "source", "--download-only", ...sources], {
    cwd: folder,
  });
  await run(["tar", "-cf", to, "-C", folder, "."]);
  await rm(folder, { recursive: true, force: true });
}

async function writeNotices(folder: string, packages: Package[], url: string) {
  for (const { name } of packages) {
    await cp(
      `/usr/share/doc/${name}/copyright`,
      path.join(folder, "copyright", name),
      { dereference: true },
    );
  }
  await cp("/usr/share/common-licenses", path.join(folder, "common-licenses"), {
    recursive: true,
    dereference: true,
  });
  const licenses = new Bun.Glob("*-LICENSE.txt").scan(LICENSES);
  for await (const license of licenses) {
    await cp(path.join(LICENSES, license), path.join(folder, license));
  }
  await Bun.write(path.join(folder, "LIBRARIES.txt"), libraries(packages, url));
}

export function libraries(packages: Package[], url: string): string {
  const lines = packages.map(
    ({ name, version, source }) => `${name} ${version} (source ${source})`,
  );
  return `Libraries in this AppImage

They come from the Ubuntu packages below, unmodified except for the path they look for each other in. The license of each is in copyright/<package>, and the texts those refer to are in common-licenses. Any of them can be replaced: extract the AppImage with --appimage-extract, change the file in usr/lib and run AppRun.

The source of all of them, with the patches of Ubuntu, is published with the release this AppImage came in:

  ${url}

${lines.join("\n")}

The start of the AppImage (AppRun and the hooks) is from linuxdeploy, and what opens it is the runtime of AppImage. Their licenses are beside this file.
`;
}
