// The latest.json that tells the installed apps about a version: made from the files of a release,
// and checked against them before a person publishes it.
//
//   bun desktop/scripts/release/feed.ts newer <version>  the version here is above that one, published
//   bun desktop/scripts/release/feed.ts make <folder>    writes <folder>/latest.json and checks all
//   bun desktop/scripts/release/feed.ts check <folder>   checks a folder that already has one
import path from "node:path";
import { SOURCES } from "./appimage";
import {
  appVersion,
  espeakSourceName,
  FILES,
  fileName,
  type ReleaseFile,
  releaseUrl,
  type Target,
  updater,
} from "./identity";
import { signedVersion, verifySignature } from "./minisign";
import { main, ReleaseError } from "./system";

type Feed = {
  version: string;
  notes: string;
  pub_date: string;
  platforms: Record<string, { signature: string; url: string }>;
};

/** How a release is read, so a test needs no files. */
export type Folder = {
  names: string[];
  read: (name: string) => Promise<Uint8Array>;
};

async function openFolder(folder: string): Promise<Folder> {
  const names = await Array.fromAsync(
    new Bun.Glob("*").scan({ cwd: folder, onlyFiles: true }),
  );
  return { names, read: (name) => Bun.file(path.join(folder, name)).bytes() };
}

const updates = (Object.values(FILES).flat() as ReleaseFile[]).flatMap(
  ({ updates: platform, ...file }) => (platform ? { ...file, platform } : []),
);

export async function makeFeed(
  release: Folder,
  version: string,
  date: Date,
): Promise<Feed> {
  const platforms: Feed["platforms"] = {};
  for (const file of updates) {
    const name = fileName(file, version);
    const signature = `${name}.sig`;
    if (!release.names.includes(signature)) {
      throw new ReleaseError(`the release has no ${signature}`);
    }
    platforms[file.platform] = {
      signature: Buffer.from(await release.read(signature))
        .toString()
        .trim(),
      url: `${releaseUrl(version)}/${name}`,
    };
  }
  return {
    version,
    notes: releaseUrl(version).replace("/download/", "/tag/"),
    pub_date: date.toISOString(),
    platforms,
  };
}

/** What is wrong with a release, or nothing. */
export async function problemsOf(
  release: Folder,
  feed: Feed,
  version: string,
  publicKey: string,
): Promise<string[]> {
  const problems: string[] = [];
  if (feed.version !== version) {
    problems.push(`latest.json is for ${feed.version}, not ${version}`);
  }
  for (const name of [...expectedFiles(version), espeakSourceName()]) {
    if (!release.names.includes(name)) problems.push(`${name} is missing`);
  }
  for (const name of release.names) {
    if (name.endsWith(".msix")) problems.push(`${name} is only for the Store`);
  }
  for (const file of updates) {
    const name = fileName(file, version);
    const entry = feed.platforms[file.platform];
    if (entry?.url !== `${releaseUrl(version)}/${name}`) {
      problems.push(`latest.json sends ${file.platform} to ${entry?.url}`);
      continue;
    }
    if (!release.names.includes(name)) continue;
    try {
      verifySignature(await release.read(name), entry.signature, publicKey);
      if (signedVersion(entry.signature) !== version) {
        throw new ReleaseError(`its signature is not bound to ${version}`);
      }
    } catch (error) {
      if (!(error instanceof ReleaseError)) throw error;
      problems.push(`${name}: ${error.message}`);
    }
  }
  return problems;
}

function expectedFiles(version: string): string[] {
  return Object.keys(FILES).flatMap((target) =>
    FILES[target as Target].flatMap((file) => {
      const name = fileName(file, version);
      return name.endsWith(".AppImage") ? [name, `${name}${SOURCES}`] : name;
    }),
  );
}

/** Installed apps only move up, and a feed that went back would hide a version from everyone. */
export function isNewer(version: string, published: string): boolean {
  return Bun.semver.order(version, published) > 0;
}

function checkNewer(version: string, published: string) {
  if (!isNewer(version, published)) {
    throw new ReleaseError(`${version} is not above ${published}, published`);
  }
  console.log(`${version} is above ${published}, published`);
}

if (import.meta.main) {
  const [command, folder] = process.argv.slice(2);
  await main(async () => {
    const version = appVersion();
    if (command === "newer" && folder) {
      return checkNewer(version, folder.replace(/^v/, ""));
    }
    if ((command !== "make" && command !== "check") || !folder) {
      throw new ReleaseError(
        "usage: feed.ts newer <version> | make <dir> | check <dir>",
      );
    }
    const release = await openFolder(folder);
    const file = Bun.file(path.join(folder, "latest.json"));
    if (command === "make") {
      const feed = await makeFeed(release, version, new Date());
      await file.write(`${JSON.stringify(feed, null, 2)}\n`);
    }
    const feed = (await file.json()) as Feed;
    const problems = await problemsOf(
      release,
      feed,
      version,
      updater().publicKey,
    );
    if (problems.length > 0) throw new ReleaseError(problems.join("\n"));
    console.log(`latest.json ${version} is right for every platform`);
  });
}
