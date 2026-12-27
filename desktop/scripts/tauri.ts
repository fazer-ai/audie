// The Tauri CLI, told where the shell is instead of left to search for it.
import path from "node:path";

const root = path.resolve(import.meta.dir, "../..");
const app = path.join(root, "desktop/app");
const args = process.argv
  .slice(2)
  .map((arg) => (arg.startsWith("desktop/") ? path.join(root, arg) : arg));
// Run by Bun itself: the file asks for Node, which a computer with only Bun does not have.
const program = path.join(root, "node_modules/@tauri-apps/cli/tauri.js");
const cli = Bun.spawn([process.execPath, program, ...args], {
  cwd: app,
  env: { ...process.env, TAURI_APP_PATH: app, TAURI_FRONTEND_PATH: root },
  stdio: ["inherit", "inherit", "inherit"],
});
for (const signal of ["SIGINT", "SIGTERM"] as const) {
  process.on(signal, () => cli.kill(signal));
}
process.exit(await cli.exited);
