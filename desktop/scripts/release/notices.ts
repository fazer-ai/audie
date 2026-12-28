// Writes the licenses that ship inside the app, in target/packaging/licenses: ours, the credits, and
// the texts of every crate and npm package this build contains.
//
//   bun desktop/scripts/release/notices.ts [--target <triple>]
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { cp, mkdir, rm } from "node:fs/promises";
import path from "node:path";
import { parseArgs } from "node:util";
import pinned from "../../packaging/notices/texts.json";
import intel from "../../packaging/onnxruntime-intel.json";
import { INTEL_MAC } from "./intel";
import {
  DESKTOP,
  download,
  main,
  ReleaseError,
  ROOT,
  run,
  sha256,
  WORK,
} from "./system";

export const LICENSES = path.join(WORK, "licenses");
const APP = "audie-app";
const LICENSE_FILE =
  /^(licen[cs]e|copying|notice|copyright|unlicense|third-party)/i;

export type Metadata = {
  packages: {
    id: string;
    name: string;
    version: string;
    license: string | null;
    license_file: string | null;
    manifest_path: string;
    source: string | null;
    targets: { kind: string[] }[];
  }[];
  resolve: {
    nodes: {
      id: string;
      deps: { pkg: string; dep_kinds: { kind: string | null }[] }[];
    }[];
  };
};

type Component = {
  name: string;
  license: string;
  folder: string;
  /** Named by the package itself, when it does not have a usual name. */
  file?: string;
};

export async function writeNotices(target: string) {
  const metadata = JSON.parse(
    // In this folder rustup picks the version of Rust the project is on.
    await run(
      [
        ...["cargo", "metadata", "--format-version", "1", "--locked"],
        ...["--filter-platform", target],
      ],
      { cwd: DESKTOP },
    ),
  ) as Metadata;
  if (target !== INTEL_MAC) checkOnnxRuntime(metadata);

  await rm(LICENSES, { recursive: true, force: true });
  await mkdir(LICENSES, { recursive: true });
  const ours: string[] = [];
  for (const file of ["NOTICE", "LICENSE"]) {
    await cp(path.join(ROOT, file), path.join(LICENSES, file));
    ours.push(await Bun.file(path.join(ROOT, file)).text());
  }
  // One file with everything: it is what the app opens in "Credits and licenses".
  const parts = [
    ...ours,
    `Software inside fazer.ai audie for ${target}, and its licenses.`,
    "eSpeak NG is a program of its own, with its license and source in the folder espeak-ng.",
  ];
  for (const { title, url, sha256: digest } of textsFor(target)) {
    const kept = path.join(WORK, "downloads", digest);
    await download(url, digest, kept);
    parts.push(section(title, await Bun.file(kept).text()));
  }
  parts.push(
    listing("Rust crates", "https://crates.io", shippedCrates(metadata)),
    listing("npm packages", "https://www.npmjs.com", shippedModules(ROOT)),
  );
  await Bun.write(path.join(LICENSES, "THIRD-PARTY.txt"), parts.join("\n\n"));
}

/** The Intel Macs have an ONNX Runtime of their own, with other notices. */
export function textsFor(target: string) {
  const version = target === INTEL_MAC ? intel.version : pinned.onnxRuntime;
  return pinned.texts.filter(
    ({ onnxRuntime = version }) => onnxRuntime === version,
  );
}

/** What cargo compiles into the app: neither the build scripts nor the macros, which only run while
 * it is built, nor our own crates. */
export function shippedCrates(metadata: Metadata): Component[] {
  const packages = new Map(metadata.packages.map((p) => [p.id, p]));
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  const start = metadata.packages.find((p) => p.name === APP && !p.source);
  if (!start) throw new ReleaseError(`the workspace has no ${APP}`);
  const seen = new Set([start.id]);
  for (const id of seen) {
    for (const { pkg, dep_kinds } of nodes.get(id)?.deps ?? []) {
      const linked = dep_kinds.some(({ kind }) => kind === null);
      const targets = packages.get(pkg)?.targets ?? [];
      const macro = targets.every(({ kind }) => kind.includes("proc-macro"));
      if (linked && !macro) seen.add(pkg);
    }
  }
  return [...seen].flatMap((id) => {
    const found = packages.get(id);
    // The ones in desktop/vendor have no source either, and are not ours.
    const vendored = found?.manifest_path.split(/[\\/]/).at(-3) === "vendor";
    if (!found || (!found.source && !vendored)) return [];
    return {
      name: `${found.name} ${found.version}`,
      license: found.license ?? "",
      folder: path.dirname(found.manifest_path),
      file: found.license_file ?? undefined,
    };
  });
}

/** What the page can contain: the dependencies of package.json and theirs. */
function shippedModules(root: string): Component[] {
  const found = new Map<string, Component>();
  const visit = (folder: string) => {
    const { dependencies = {} } = manifest(folder);
    for (const name of Object.keys(dependencies)) {
      const module = resolveModule(name, folder);
      if (!module || found.has(module)) continue;
      const { version, license } = manifest(module);
      const component = { name: `${name} ${version}`, license, folder: module };
      found.set(module, component);
      visit(module);
    }
  };
  visit(root);
  return [...found.values()];
}

function manifest(folder: string) {
  const file = path.join(folder, "package.json");
  return JSON.parse(readFileSync(file, "utf8")) as {
    version: string;
    license: string;
    dependencies?: Record<string, string>;
  };
}

/** As Node looks for it: in the node_modules of each folder up to the top. */
function resolveModule(name: string, from: string): string | undefined {
  for (let folder = from; ; folder = path.dirname(folder)) {
    const module = path.join(folder, "node_modules", name);
    if (existsSync(path.join(module, "package.json"))) return module;
    if (folder === path.dirname(folder)) return undefined;
  }
}

/** The names with the license of each, then each different text once. */
function listing(
  title: string,
  registry: string,
  components: Component[],
): string {
  const sorted = components.toSorted((a, b) => a.name.localeCompare(b.name));
  const texts = new Map<string, { of: string[]; text: string }>();
  for (const component of sorted) {
    const own = licenseTexts(component);
    if (own.length === 0 && !component.license) {
      throw new ReleaseError(`${component.name} has no license`);
    }
    for (const text of own) {
      const key = sha256(Buffer.from(text));
      const group = texts.get(key) ?? { of: [], text };
      group.of.push(component.name);
      texts.set(key, group);
    }
  }
  const names = sorted.map(({ name, license }) => `${name}: ${license}`);
  const bodies = [...texts.values()].map(
    ({ of, text }) => `--- ${of.join(", ")}\n\n${text}`,
  );
  return section(
    `${title} (${sorted.length})`,
    [
      `Each one is at ${registry}, source included.`,
      names.join("\n"),
      ...bodies,
    ].join("\n\n"),
  );
}

function licenseTexts({ folder, file }: Component): string[] {
  const files = readdirSync(folder, { withFileTypes: true })
    .filter((entry) => entry.isFile() && LICENSE_FILE.test(entry.name))
    .map((entry) => entry.name);
  const all = new Set(file ? [...files, file] : files);
  return [...all]
    .toSorted()
    .map((name) => readFileSync(path.join(folder, name), "utf8").trim());
}

function section(title: string, body: string): string {
  const line = "=".repeat(78);
  return `${line}\n${title}\n${line}\n\n${body.trim()}`;
}

/** ONNX Runtime comes compiled, from a crate that has no copy of its notices. */
function checkOnnxRuntime(metadata: Metadata) {
  const crate = metadata.packages.find(({ name }) => name === "ort-sys");
  if (!crate) return;
  const table = path.join(
    path.dirname(crate.manifest_path),
    "build/download/dist.tsv",
  );
  if (!readFileSync(table, "utf8").includes(`ms@${pinned.onnxRuntime}/`)) {
    throw new ReleaseError(
      `ort-sys ${crate.version} no longer brings ONNX Runtime ${pinned.onnxRuntime}: update desktop/packaging/notices/texts.json`,
    );
  }
}

/** The triple cargo builds for when it is not told another. */
export async function hostTarget(): Promise<string> {
  const host = /^host: (.+)$/m.exec(
    await run(["rustc", "-vV"], { cwd: DESKTOP }),
  )?.[1];
  if (!host) throw new ReleaseError("rustc does not say what it builds for");
  return host;
}

if (import.meta.main) {
  const { values } = parseArgs({ options: { target: { type: "string" } } });
  await main(async () => {
    await writeNotices(values.target ?? (await hostTarget()));
    console.log(path.relative(DESKTOP, LICENSES));
  });
}
