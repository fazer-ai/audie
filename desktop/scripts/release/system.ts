// What every release script asks of the machine: where things are, and to run a program.
import path from "node:path";

export const DESKTOP = path.resolve(import.meta.dir, "../..");
export const ROOT = path.resolve(DESKTOP, "..");
/** Where the scripts put what they make. Inside target/, so git and the linters skip it. */
export const WORK = path.join(DESKTOP, "target/packaging");

export class ReleaseError extends Error {}

type Options = {
  cwd?: string;
  env?: Record<string, string>;
  input?: string;
  /** Prints as it goes instead of giving the output back. */
  show?: boolean;
};

/** Runs a program to its end and gives back what it printed. A failure throws with its output. */
export async function run(
  command: string[],
  options: Options = {},
): Promise<string> {
  const child = Bun.spawn(command, {
    cwd: options.cwd,
    env: { ...process.env, ...options.env },
    stdin: new Blob([options.input ?? ""]),
    stdout: options.show ? "inherit" : "pipe",
    stderr: options.show ? "inherit" : "pipe",
  });
  const [output, errors, code] = await Promise.all([
    child.stdout ? new Response(child.stdout).text() : "",
    child.stderr ? new Response(child.stderr).text() : "",
    child.exited,
  ]);
  if (code !== 0) {
    throw new ReleaseError(
      `${command.join(" ")} ended with ${code}\n${output}${errors}`,
    );
  }
  return output;
}

export function sha256(bytes: Uint8Array): string {
  return new Bun.CryptoHasher("sha256").update(bytes).digest("hex");
}

/** A file from the network with the digest written here, or nothing at all. */
export async function download(url: string, digest: string, to: string) {
  const kept = Bun.file(to);
  if ((await kept.exists()) && sha256(await kept.bytes()) === digest) return;
  const response = await fetch(url);
  if (!response.ok) throw new ReleaseError(`${url}: HTTP ${response.status}`);
  const bytes = await response.bytes();
  const found = sha256(bytes);
  if (found !== digest) {
    throw new ReleaseError(`${url} has SHA-256 ${found}, expected ${digest}`);
  }
  await Bun.write(to, bytes);
}

/** Runs the script and turns what it throws into one line and a failed exit. */
export async function main(script: () => Promise<void>) {
  try {
    await script();
  } catch (error) {
    if (!(error instanceof ReleaseError)) throw error;
    console.error(error.message);
    process.exit(1);
  }
}
