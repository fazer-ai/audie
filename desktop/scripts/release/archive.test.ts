import { describe, expect, test } from "bun:test";
import { gzipSync } from "node:zlib";
import { checkMembers, checkSingleMember } from "./archive";

const member = (text: string) => gzipSync(Buffer.from(text));

describe("the archive of the macOS app", () => {
  test("is one gzip member", () => {
    expect(() => checkSingleMember(member("the app"))).not.toThrow();
  });

  test("is refused with a second member, which the updater would not read", () => {
    const two = Buffer.concat([member("the app"), member("the rest")]);
    expect(() => checkSingleMember(two)).toThrow("after its first gzip member");
  });

  test("is refused cut, or when it is something else", () => {
    const whole = member("the app");
    expect(() => checkSingleMember(whole.subarray(0, -4))).toThrow("open");
    expect(() => checkSingleMember(Buffer.alloc(64))).toThrow("not gzip");
  });

  test("may have a name in its header", () => {
    const plain = member("the app");
    plain.writeUInt8(8, 3);
    const named = Buffer.concat([
      plain.subarray(0, 10),
      Buffer.from("app.tar\0"),
      plain.subarray(10),
    ]);
    expect(() => checkSingleMember(named)).not.toThrow();
  });

  test("holds only the app", () => {
    const inside = ["the.app/", "the.app/Contents/Info.plist"];
    expect(() => checkMembers(inside, "the.app")).not.toThrow();
    expect(() => checkMembers(["./the.app/x"], "the.app")).toThrow("./the.app");
    expect(() => checkMembers([...inside, "._the.app"], "the.app")).toThrow();
    expect(() => checkMembers([], "the.app")).toThrow("nothing");
  });
});
