import { describe, expect, test } from "bun:test";
import type {
  ChunkTimeline,
  HistoryTimeline,
  TimedSpan,
  TimingSource,
} from "@/bindings";
import {
  historyReadingAt,
  prepareHistoryTimeline,
  sampleAt,
  secondsAtOffset,
  SEEK_INTO_SPAN_SECONDS,
} from "@/components/settings/history/historyHighlight";

const RATE = 24000;

const span = (
  text_start: number,
  text_end: number,
  start: number,
  end: number | null,
  granularity: "sentence" | "word" = "word",
  source: TimingSource = "engine",
): TimedSpan => ({ text_start, text_end, start, end, source, granularity });

// "Uma frase. Outra frase." in two chunks, one second each, the second
// with estimated words.
const TEXT = "Uma frase. Outra frase.";

const chunk = (overrides: Partial<ChunkTimeline>): ChunkTimeline => ({
  read_id: 3,
  document_id: 3,
  segment: 0,
  chunk: 0,
  revision: 1,
  sample_rate: RATE,
  start: 0,
  end: RATE,
  text_start: 0,
  text_end: 10,
  sentences: [],
  words: [],
  fallback: null,
  ...overrides,
});

const FIRST = chunk({
  sentences: [span(0, 10, 0, RATE, "sentence")],
  words: [span(0, 3, 2400, 9600), span(4, 10, 9600, 20000)],
});
const SECOND = chunk({
  chunk: 1,
  start: RATE,
  end: 2 * RATE,
  text_start: 11,
  text_end: 23,
  sentences: [span(11, 23, 0, RATE, "sentence")],
  words: [
    span(11, 16, 1200, 12000, "word", "estimated"),
    span(17, 23, 12000, 22000, "word", "estimated"),
  ],
});

const timeline = (chunks: ChunkTimeline[]): HistoryTimeline =>
  prepareHistoryTimeline({
    version: 1,
    display_text: TEXT,
    sample_rate: RATE,
    chunks,
  });

describe("history highlight", () => {
  const saved = timeline([SECOND, FIRST]);

  test("the chunks are put in order of start", () => {
    expect(saved.chunks.map((c) => c.chunk)).toEqual([0, 1]);
  });

  test("the sample is currentTime times the timeline's rate", () => {
    expect(sampleAt(saved, 0.5)).toBe(12000);
    expect(sampleAt(saved, 0)).toBe(0);
    expect(sampleAt(saved, Number.NaN)).toBe(0);
  });

  test("nothing is lit before the audio plays", () => {
    expect(historyReadingAt(saved, 0, true)).toBeNull();
  });

  test("the sentence and the word follow currentTime", () => {
    const at = (seconds: number) => historyReadingAt(saved, seconds, true);
    expect(at(0.2)).toMatchObject({
      chunk: 0,
      sentence: { start: 0, end: 10 },
      word: { start: 0, end: 3, source: "engine" },
    });
    expect(at(0.5)?.word).toEqual({ start: 4, end: 10, source: "engine" });
    // Between the end of the last word and the end of the chunk.
    expect(at(0.9)?.word).toBeNull();
    expect(at(0.9)?.sentence).toEqual({ start: 0, end: 10 });
    expect(at(1.6)).toMatchObject({
      chunk: 1,
      sentence: { start: 11, end: 23 },
      word: { start: 17, end: 23, source: "estimated" },
    });
  });

  test("with word highlighting off, only the sentence is lit", () => {
    const reading = historyReadingAt(saved, 0.2, false);
    expect(reading?.sentence).toEqual({ start: 0, end: 10 });
    expect(reading?.word).toBeNull();
  });

  test("a click on a word seeks to its start", () => {
    expect(secondsAtOffset(saved, 5)).toBeCloseTo(
      9600 / RATE + SEEK_INTO_SPAN_SECONDS,
      6,
    );
    expect(secondsAtOffset(saved, 18)).toBeCloseTo(
      (RATE + 12000) / RATE + SEEK_INTO_SPAN_SECONDS,
      6,
    );
  });

  test("the seek lands inside the clicked word", () => {
    for (const offset of [0, 4, 11, 17]) {
      const seconds = secondsAtOffset(saved, offset)!;
      const word = historyReadingAt(saved, seconds, true)?.word;
      expect(word?.start).toBe(offset);
    }
  });

  test("a click on a space or punctuation seeks to the word before it", () => {
    // The space after "Uma" and the period after "frase".
    expect(secondsAtOffset(saved, 3)).toBeCloseTo(
      2400 / RATE + SEEK_INTO_SPAN_SECONDS,
      6,
    );
    // The space between the chunks belongs to the first chunk's last word.
    expect(secondsAtOffset(saved, 10)).toBeCloseTo(
      9600 / RATE + SEEK_INTO_SPAN_SECONDS,
      6,
    );
  });

  test("a chunk without words seeks to its start", () => {
    const rewritten = timeline([
      FIRST,
      { ...SECOND, words: [], fallback: "llm_rewrite" },
    ]);
    expect(secondsAtOffset(rewritten, 18)).toBeCloseTo(
      1 + SEEK_INTO_SPAN_SECONDS,
      6,
    );
  });

  test("a sentence cut into two chunks seeks in the chunk that holds the offset", () => {
    // One sentence over both chunks: each lists the whole sentence.
    const sentence = span(0, 23, 0, RATE, "sentence");
    const cut = timeline([
      { ...FIRST, words: [], sentences: [sentence] },
      { ...SECOND, words: [], sentences: [sentence] },
    ]);
    expect(secondsAtOffset(cut, 2)).toBeCloseTo(SEEK_INTO_SPAN_SECONDS, 6);
    expect(secondsAtOffset(cut, 15)).toBeCloseTo(1 + SEEK_INTO_SPAN_SECONDS, 6);
  });

  test("an offset before every chunk does not seek", () => {
    const later = timeline([SECOND]);
    expect(secondsAtOffset(later, 2)).toBeNull();
  });
});
