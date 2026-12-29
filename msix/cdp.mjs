let stage = "list of pages";
const limit = Number(process.env.LIMIT ?? 60000);
setTimeout(() => { console.log("no answer at: " + stage); process.exit(0); }, limit);
const expression = process.env.EXPR;
const port = "9222";
let page;
for (let i = 0; i < 20 && !page; i++) {
  try {
    const all = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
    page = all.find((p) => p.type === "page" && /index|localhost/.test(p.url)) ?? all.find((p) => p.type === "page");
  } catch {}
  if (!page) await new Promise((r) => setTimeout(r, 1000));
}
if (!page) { console.log("no page"); process.exit(0); }
stage = "socket";
const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => { socket.onopen = r; });
stage = "evaluate";
socket.onmessage = ({ data }) => { const m = JSON.parse(data); console.log(JSON.stringify(m.result?.result?.value ?? m.result ?? m)); process.exit(0); };
socket.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression: `(async () => { try { return await (${expression}) } catch (e) { return { refused: e instanceof Error ? String(e) : e } } })()`, awaitPromise: true, returnByValue: true } }));

