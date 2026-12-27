// The page as it ships inside the app: desktop/dist, which tauri.conf.json embeds.
import { cp, rm } from "node:fs/promises";
import path from "node:path";
import { buildPage } from "./page";

const DESKTOP = path.resolve(import.meta.dir, "..");
const OUT = path.join(DESKTOP, "dist");

await rm(OUT, { recursive: true, force: true });
const result = await buildPage(OUT);
if (!result.success) {
  for (const log of result.logs) console.error(log);
  process.exit(1);
}
await cp(
  path.resolve(DESKTOP, "../public/assets/fonts"),
  path.join(OUT, "assets/fonts"),
  { recursive: true },
);
for (const output of result.outputs) {
  console.log(path.relative(OUT, output.path), output.size);
}
