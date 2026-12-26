// The page as it ships inside the app. Apart from the script that calls it, so a test can open what
// people get, and not the development build.
import path from "node:path";
import tailwind from "bun-plugin-tailwind";

const DESKTOP = path.resolve(import.meta.dir, "..");

export function buildPage(outdir: string) {
  return Bun.build({
    entrypoints: [path.join(DESKTOP, "ui/index.html")],
    outdir,
    plugins: [tailwind],
    minify: true,
    target: "browser",
    define: { "process.env.NODE_ENV": JSON.stringify("production") },
  });
}
