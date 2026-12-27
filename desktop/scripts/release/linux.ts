// What has to be true of the Ubuntu packages before they are published.
import { ReleaseError, run } from "./system";

/** The package says it needs everything its programs load, so apt brings it. Ubuntu names the package
 * of each library, which is why this runs on the Ubuntu that built them. */
export async function checkDependencies(deb: string, programs: string[]) {
  const declared = await run(["dpkg-deb", "--field", deb, "Depends"]);
  const missing = missingPackages(await librariesOf(programs), declared);
  if (missing.length > 0) {
    throw new ReleaseError(
      `${deb} does not ask for ${missing.join(", ")}: add it to desktop/app/tauri.linux.conf.json`,
    );
  }
}

/** From `readelf -d` and `dpkg -S`: the packages of the libraries the programs load themselves. */
async function librariesOf(programs: string[]): Promise<string[]> {
  const sections = await run(["readelf", "-d", ...programs]);
  const packages = new Set<string>();
  for (const [, library = ""] of sections.matchAll(/NEEDED.*\[(.+)\]/g)) {
    // It comes in the package.
    if (library.startsWith("libtranscribe.so")) continue;
    const owner = await run(["dpkg", "-S", `*/${library}`]);
    packages.add(owner.split(":")[0] ?? "");
  }
  return [...packages];
}

export function missingPackages(needed: string[], depends: string): string[] {
  const declared = depends
    .split(/[,|]/)
    .map((one) => one.trim().split(/[ :]/)[0]);
  return needed.filter((name) => !declared.includes(name));
}
