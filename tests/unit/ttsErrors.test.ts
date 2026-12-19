import { describe, expect, it } from "bun:test";
import { readError } from "../../src/lib/ttsErrors";
import en from "../../src/i18n/locales/en/translation.json";
import pt from "../../src/i18n/locales/pt/translation.json";

describe("readError for a missing espeak-ng", () => {
  it("names the translated message, with or without a prefix", () => {
    const expected = { key: "errors.speechEngineMissing", params: {} };
    expect(readError("espeak-missing")).toEqual(expected);
    expect(readError("TTS synthesis failed: espeak-missing")).toEqual(expected);
  });

  it("leaves other errors alone", () => {
    expect(readError("espeak-missing: something else")).toBeNull();
    expect(readError("espeak-ng not found")).toBeNull();
  });

  it("asks to reinstall instead of installing espeak-ng", () => {
    for (const text of [
      en.errors.speechEngineMissing,
      pt.errors.speechEngineMissing,
    ]) {
      expect(text).toContain("fazer.ai reader");
      expect(text).not.toMatch(/brew|apt-get|espeak/i);
    }
  });
});
