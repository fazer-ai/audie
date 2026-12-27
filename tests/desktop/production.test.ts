import { afterAll, beforeAll, expect, test } from "bun:test";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { screen } from "@testing-library/react";
import { installMock } from "@/desktop/lib/mock";
import { buildPage } from "../../desktop/scripts/page";

let folder: string;
beforeAll(async () => {
  folder = await mkdtemp(path.join(tmpdir(), "audie-page-"));
});
afterAll(async () => {
  // The page has a React of its own, which the clean-up of the library does not reach.
  document.body.innerHTML = "";
  await rm(folder, { recursive: true, force: true });
});

// The build that ships drops code that development runs, and once dropped the root of the page.
test("the page that ships draws the window", async () => {
  const { outputs } = await buildPage(folder);
  const script = outputs.find(({ path }) => path.endsWith(".js"));
  if (!script) throw new Error("the build has no script");
  installMock();
  document.body.innerHTML = '<div id="root"></div>';
  await import(script.path);
  expect(
    await screen.findByRole("navigation", {}, { timeout: 5000 }),
  ).toBeDefined();
});
