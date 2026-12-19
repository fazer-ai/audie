/**
 * Runs the Tauri CLI. `bun run tauri dev` gets the dev overlay
 * (`src-tauri/tauri.dev.conf.json`), which gives the dev app its own
 * identifier and product name: its own app data, logs, keychain service,
 * single-instance socket and login item, apart from an installed release on
 * the same machine. Every other subcommand, `build` included, passes through
 * untouched, so release builds keep `src-tauri/tauri.conf.json` as it is.
 */
import { spawn } from "node:child_process";
import { createRequire } from "node:module";

export const DEV_CONFIG = "src-tauri/tauri.dev.conf.json";

/**
 * The arguments for the Tauri CLI, given the ones `bun run tauri` got. The
 * CLI takes its global flags (`-v`, `--verbose`) before the subcommand too,
 * so the subcommand is the first argument that is not a flag.
 */
export function tauriArgs(args: string[]): string[] {
  const at = args.findIndex((arg) => !arg.startsWith("-"));
  if (at === -1 || args[at] !== "dev") return args;
  return [
    ...args.slice(0, at + 1),
    "--config",
    DEV_CONFIG,
    ...args.slice(at + 1),
  ];
}

if (import.meta.main) {
  const cli = createRequire(import.meta.url).resolve(
    "@tauri-apps/cli/tauri.js",
  );
  const child = spawn(
    process.execPath,
    [cli, ...tauriArgs(process.argv.slice(2))],
    {
      stdio: "inherit",
    },
  );
  for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"] as const) {
    process.on(signal, () => child.kill(signal));
  }
  child.on("exit", (code, signal) => {
    process.exit(code ?? (signal ? 1 : 0));
  });
}
