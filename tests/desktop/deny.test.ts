import { expect, test } from "bun:test";
import path from "node:path";

// `cargo deny` takes an exception with no reason, and nobody would then know when it can go.
test("every advisory let through says why, and when to look at it again", async () => {
  const file = Bun.file(path.join(import.meta.dir, "../../desktop/deny.toml"));
  const { advisories } = Bun.TOML.parse(await file.text()) as {
    advisories: { ignore: (string | { id: string; reason?: string })[] };
  };
  const undated = advisories.ignore.filter(
    (one) =>
      typeof one === "string" ||
      !/\S+ .*Look again on \d{4}-\d{2}-\d{2}$/.test(one.reason ?? ""),
  );
  expect(undated).toEqual([]);
});
