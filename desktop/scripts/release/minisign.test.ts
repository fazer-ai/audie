import { describe, expect, test } from "bun:test";
import { keyId, signedVersion, verifySignature } from "./minisign";

// Made by the Tauri CLI: `signer generate`, then `signer sign --app-version 9.9.9`. Nothing else was
// ever signed with this key.
const KEY =
  "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDJFQjNCOTI4QTM4MkQ5RTQKUldUazJZS2pLTG16TG0xMU5ZdHRNOXZKWUVjbUFITG1qb0VNbm9sMlVzOWc4YWVBViszUm8xVkQK";
const SIGNATURE =
  "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUazJZS2pLTG16THNkcmNueDdRU05taFhsdXpiaWVoelVBdzBYSnhCYVoxMFlWV1dKMVpKVE9UZFU1RlBTM0M0V1VKY0JsU3RmSDN0NGlkTVl3d0ZCUVpKMGM3ejRlK1FJPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MTc1OTIwCWZpbGU6dXBkYXRlLmJpbgl2ZXJzaW9uOjkuOS45CmVGUHFkelZIQVpPMEE4Ymg3UldVOVRuTXBZYmJub3lIUkE5SGdWcm9LK0FUbldaZ3pnYWV5SkY0K1ZUbitBOE1KdnByNldhODBmcXM5T0NkMEk4Q0FRPT0K";
const UPDATE = Buffer.from("an update\n");

/** The same signature with its text changed. */
function tampered(change: (text: string) => string): string {
  const text = Buffer.from(SIGNATURE, "base64").toString();
  return Buffer.from(change(text)).toString("base64");
}

describe("the signature of an update", () => {
  test("is accepted as Tauri makes it", () => {
    expect(() => verifySignature(UPDATE, SIGNATURE, KEY)).not.toThrow();
    expect(signedVersion(SIGNATURE)).toBe("9.9.9");
    expect(keyId(SIGNATURE)).toBe(keyId(KEY));
  });

  test("is refused for another file", () => {
    const other = Buffer.from("an update!");
    expect(() => verifySignature(other, SIGNATURE, KEY)).toThrow(
      "not of this file",
    );
  });

  test("is refused when the version it names was changed", () => {
    const older = tampered((text) => text.replace("9.9.9", "1.0.0"));
    expect(signedVersion(older)).toBe("1.0.0");
    expect(() => verifySignature(UPDATE, older, KEY)).toThrow("comment");
  });

  test("is refused from another key", () => {
    const [title, line = ""] = Buffer.from(KEY, "base64")
      .toString()
      .split("\n");
    const bytes = Buffer.from(line, "base64");
    bytes[2] = (bytes[2] ?? 0) ^ 1;
    const key = Buffer.from(`${title}\n${bytes.toString("base64")}\n`);
    expect(() =>
      verifySignature(UPDATE, SIGNATURE, key.toString("base64")),
    ).toThrow("signed by the key");
  });
});
