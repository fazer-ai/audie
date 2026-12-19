import { describe, expect, test } from "bun:test";
import type {
  ChunkTimeline,
  ReadingSegment,
  TimedSpan,
  TimingSource,
} from "@/bindings";
import {
  activeSentence,
  activeWord,
  lastAtOrBefore,
  ReadingTimeline,
} from "@/lib/reading/timeline";

const span = (
  text_start: number,
  text_end: number,
  start: number,
  end: number | null,
  granularity: "sentence" | "word" = "word",
  source: TimingSource = "engine",
): TimedSpan => ({ text_start, text_end, start, end, source, granularity });

// "Uma frase. Outra frase." Chunk 0 is the first sentence, chunk 1 the second.
const TEXT = "Uma frase. Outra frase.";

const segment = (overrides: Partial<ReadingSegment> = {}): ReadingSegment => ({
  read_id: 7,
  document_id: 7,
  segment: 0,
  display_text: TEXT,
  spoken_from: 0,
  word_highlight: true,
  ...overrides,
});

const chunk = (overrides: Partial<ChunkTimeline> = {}): ChunkTimeline => ({
  read_id: 7,
  document_id: 7,
  segment: 0,
  chunk: 0,
  revision: 1,
  sample_rate: 24000,
  start: 1000,
  end: 25000,
  text_start: 0,
  text_end: 10,
  sentences: [span(0, 10, 0, null, "sentence")],
  words: [span(0, 3, 2000, 8000), span(4, 10, 9000, null)],
  fallback: null,
  ...overrides,
});

const secondChunk = (overrides: Partial<ChunkTimeline> = {}) =>
  chunk({
    chunk: 1,
    start: 25000,
    end: 49000,
    text_start: 11,
    text_end: 23,
    sentences: [span(11, 23, 0, null, "sentence")],
    words: [span(11, 16, 1000, 10000), span(17, 23, 11000, 20000)],
    ...overrides,
  });

describe("binary search", () => {
  test("finds the last item at or before a position", () => {
    const starts = [0, 10, 10, 30];
    const at = (n: number) => lastAtOrBefore(starts, n, (s) => s);
    expect(at(-1)).toBe(-1);
    expect(at(0)).toBe(0);
    expect(at(9)).toBe(0);
    expect(at(10)).toBe(2);
    expect(at(29)).toBe(2);
    expect(at(1000)).toBe(3);
    expect(lastAtOrBefore([], 5, (s: number) => s)).toBe(-1);
  });
});

describe("active sentence and word", () => {
  test("the word is the one whose time holds the position", () => {
    const c = chunk();
    expect(activeWord(c, 1000 + 1999)).toBeNull();
    expect(activeWord(c, 1000 + 2000)?.text_start).toBe(0);
    expect(activeWord(c, 1000 + 7999)?.text_start).toBe(0);
    // Between the two words: none.
    expect(activeWord(c, 1000 + 8500)).toBeNull();
    // A word with no end lasts until the chunk ends.
    expect(activeWord(c, 1000 + 9000)?.text_start).toBe(4);
    expect(activeWord(c, 24999)?.text_start).toBe(4);
    expect(activeWord(c, 25000)).toBeNull();
  });

  test("a word with no end, in a chunk still arriving, has no end", () => {
    const c = chunk({ end: null });
    expect(activeWord(c, 10_000_000)?.text_start).toBe(4);
  });

  test("the last sentence that started stays lit", () => {
    const c = chunk({
      sentences: [
        span(0, 4, 0, 5000, "sentence"),
        span(5, 10, 6000, null, "sentence"),
      ],
    });
    expect(activeSentence(c, 999)).toBeNull();
    expect(activeSentence(c, 1000)?.text_start).toBe(0);
    expect(activeSentence(c, 1000 + 5500)?.text_start).toBe(0);
    expect(activeSentence(c, 1000 + 6000)?.text_start).toBe(5);
  });

  test("the reading follows the chunk that plays", () => {
    const timeline = new ReadingTimeline();
    timeline.addSegment(segment());
    timeline.addChunk(secondChunk());
    timeline.addChunk(chunk());
    expect(timeline.activeAt(500)).toBeNull();
    expect(timeline.activeAt(1000 + 3000)).toEqual({
      segment: 0,
      chunk: 0,
      sentence: { start: 0, end: 10 },
      word: { start: 0, end: 3, source: "engine" },
      follow: 0,
    });
    expect(timeline.activeAt(25000 + 12000)).toEqual({
      segment: 0,
      chunk: 1,
      sentence: { start: 11, end: 23 },
      word: { start: 17, end: 23, source: "engine" },
      follow: 17,
    });
  });

  test("with word highlighting off, no word is lit", () => {
    const timeline = new ReadingTimeline();
    timeline.addSegment(segment({ word_highlight: false }));
    timeline.addChunk(chunk());
    const active = timeline.activeAt(1000 + 3000);
    expect(active?.sentence).toEqual({ start: 0, end: 10 });
    expect(active?.word).toBeNull();
    // The views still follow the timed word.
    expect(active?.follow).toBe(0);
  });

  test("a pause right at a seam keeps the chunk that played", () => {
    const timeline = new ReadingTimeline();
    timeline.addSegment(segment());
    timeline.addChunk(chunk());
    timeline.addChunk(secondChunk());
    // `played` counts samples already played: at 25000, none of the second
    // chunk has played yet.
    expect(timeline.activeAt(25000)?.chunk).toBe(0);
    expect(timeline.activeAt(25001)?.chunk).toBe(1);
  });

  test("a chunk without words lights only its sentence", () => {
    const timeline = new ReadingTimeline();
    timeline.addSegment(segment());
    timeline.addChunk(chunk({ words: [], fallback: "llm_rewrite" }));
    const active = timeline.activeAt(1000 + 3000);
    expect(active?.sentence).toEqual({ start: 0, end: 10 });
    expect(active?.word).toBeNull();
  });
});

describe("revisions and reads", () => {
  test("a new revision replaces the one before it", () => {
    const timeline = new ReadingTimeline();
    timeline.addSegment(segment());
    timeline.addChunk(
      chunk({
        revision: 0,
        end: null,
        words: [],
      }),
    );
    expect(timeline.activeAt(1000 + 3000)?.word).toBeNull();
    expect(timeline.addChunk(chunk({ revision: 1 }))).toBe(true);
    expect(timeline.allChunks()).toHaveLength(1);
    expect(timeline.activeAt(1000 + 3000)?.word?.start).toBe(0);
    const estimated = chunk({
      revision: 2,
      words: [span(0, 3, 2000, 8000, "word", "estimated")],
    });
    timeline.addChunk(estimated);
    expect(timeline.activeAt(1000 + 3000)?.word?.source).toBe("estimated");
  });

  test("an older revision arriving late is dropped", () => {
    const timeline = new ReadingTimeline();
    timeline.addSegment(segment());
    timeline.addChunk(chunk({ revision: 3 }));
    expect(timeline.addChunk(chunk({ revision: 0, words: [] }))).toBe(false);
    expect(timeline.activeAt(1000 + 3000)?.word?.start).toBe(0);
  });

  test("chunks of another read are dropped", () => {
    const timeline = new ReadingTimeline();
    timeline.addSegment(segment());
    expect(timeline.addChunk(chunk({ read_id: 8 }))).toBe(false);
    expect(timeline.allChunks()).toHaveLength(0);
  });

  test("a segment of a new read replaces the read before it", () => {
    const timeline = new ReadingTimeline();
    timeline.addSegment(segment());
    timeline.addChunk(chunk());
    timeline.end(7);
    expect(timeline.hasEnded).toBe(true);
    timeline.addSegment(segment({ read_id: 9, display_text: "Outra." }));
    expect(timeline.read).toBe(9);
    expect(timeline.hasEnded).toBe(false);
    expect(timeline.allChunks()).toHaveLength(0);
    expect(timeline.currentSegment(0)?.display_text).toBe("Outra.");
  });

  test("the segment shown is the one of the chunk that plays", () => {
    const timeline = new ReadingTimeline();
    timeline.addSegment(segment());
    timeline.addSegment(segment({ segment: 1, display_text: "Depois." }));
    timeline.addChunk(chunk());
    timeline.addChunk(
      chunk({
        segment: 1,
        chunk: 1,
        start: 25000,
        text_start: 0,
        text_end: 7,
        sentences: [span(0, 7, 0, null, "sentence")],
        words: [],
      }),
    );
    // The continuation's text arrived early, but the first one still plays.
    expect(timeline.currentSegment(0)?.segment).toBe(0);
    expect(timeline.currentSegment(2000)?.segment).toBe(0);
    expect(timeline.currentSegment(26000)?.segment).toBe(1);
    expect(timeline.activeAt(26000)?.sentence).toEqual({ start: 0, end: 7 });
  });
});
