// The page in development, with hot reload: the app's window loads it, and so does any browser, where
// the Rust side is replaced by desktop/ui/lib/mock.ts.
import path from "node:path";
import page from "../ui/index.html";

const FONTS = path.resolve(import.meta.dir, "../../public/assets/fonts");

const server = Bun.serve({
  hostname: "127.0.0.1",
  // The same as devUrl in tauri.conf.json.
  port: Number(process.env.AUDIE_UI_PORT ?? 1420),
  development: { hmr: true, console: true },
  routes: {
    "/assets/fonts/:file": (request) =>
      new Response(
        Bun.file(path.join(FONTS, path.basename(request.params.file))),
      ),
    "/*": page,
  },
});
console.log(`UI on ${server.url.href}`);
