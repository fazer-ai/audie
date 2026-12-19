import type {
  ChunkTimeline,
  ReadingSegment,
  TimedSpan,
  TimingSource,
} from "@/bindings";

/** A stretch of a segment's display text, in UTF-16 units. */
export interface TextRange {
  start: number;
  end: number;
}

/** The word being read, with where its timing came from. */
export interface ActiveWord extends TextRange {
  source: TimingSource;
}

/** What is being read at one position of the read's stream. */
export interface ActiveReading {
  segment: number;
  /** Index of the chunk in the read (`ChunkTimeline.chunk`). */
  chunk: number;
  sentence: TextRange | null;
  /** The word to light, null with word highlighting off. */
  word: ActiveWord | null;
  /**
   * Where the reading is in the text, for views that follow it: the start
   * of the timed word, even with word highlighting off, or null.
   */
  follow: number | null;
}

/**
 * Index of the last item whose start is at or before `at`, or -1.
 * `items` is sorted by start.
 */
export function lastAtOrBefore<T>(
  items: readonly T[],
  at: number,
  startOf: (item: T) => number,
): number {
  let lo = 0;
  let hi = items.length - 1;
  let found = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (startOf(items[mid]) <= at) {
      found = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return found;
}

/**
 * The chunk playing at `position`: the last one whose start is before it.
 * `position` counts samples already played, so at a chunk's start none of
 * it has played yet, and a pause right at a seam keeps the previous chunk
 * (as `playing_entry` does for `overlay-text`). `chunks` is sorted by start.
 */
export function activeChunk(
  chunks: readonly ChunkTimeline[],
  position: number,
): ChunkTimeline | null {
  const index = lastAtOrBefore(chunks, position - 1, (c) => c.start);
  return index < 0 ? null : chunks[index];
}

/**
 * The sentence of `chunk` at `position` (samples of the read's stream).
 * Sentences cover the chunk, so the last one that started stays lit
 * through a pause or a wait for audio.
 */
export function activeSentence(
  chunk: ChunkTimeline,
  position: number,
): TimedSpan | null {
  const index = lastAtOrBefore(
    chunk.sentences,
    position - chunk.start,
    (s) => s.start,
  );
  return index < 0 ? null : chunk.sentences[index];
}

/**
 * The word of `chunk` at `position`, or null between words. A word with no
 * end lasts until the chunk ends.
 */
export function activeWord(
  chunk: ChunkTimeline,
  position: number,
): TimedSpan | null {
  const at = position - chunk.start;
  const index = lastAtOrBefore(chunk.words, at, (w) => w.start);
  if (index < 0) return null;
  const word = chunk.words[index];
  const end = word.end ?? (chunk.end === null ? null : chunk.end - chunk.start);
  return end === null || at < end ? word : null;
}

/**
 * What one read has said about itself: its segments and the latest
 * revision of each chunk's timeline.
 */
export class ReadingTimeline {
  private readId: number | null = null;
  private segments = new Map<number, ReadingSegment>();
  private chunks: ChunkTimeline[] = [];
  private ended = false;

  get read(): number | null {
    return this.readId;
  }

  get hasEnded(): boolean {
    return this.ended;
  }

  /** Whether a segment of the current read arrived. */
  get hasSegment(): boolean {
    return this.segments.size > 0;
  }

  reset(): void {
    this.readId = null;
    this.segments = new Map();
    this.chunks = [];
    this.ended = false;
  }

  /**
   * Takes a `reading-segment`. A segment of another read starts over with
   * that read: a new read always replaces the one before it.
   */
  addSegment(segment: ReadingSegment): void {
    if (segment.read_id !== this.readId) {
      this.reset();
      this.readId = segment.read_id;
    }
    this.segments.set(segment.segment, segment);
  }

  /**
   * Takes a `reading-chunk`. A revision replaces the one before it for the
   * same chunk, and an older revision arriving late is dropped. Returns
   * whether the timeline changed.
   */
  addChunk(chunk: ChunkTimeline): boolean {
    if (chunk.read_id !== this.readId) return false;
    const index = this.chunks.findIndex((c) => c.chunk === chunk.chunk);
    if (index >= 0) {
      if (this.chunks[index].revision > chunk.revision) return false;
      this.chunks[index] = chunk;
    } else {
      this.chunks.push(chunk);
    }
    this.chunks.sort((a, b) => a.start - b.start || a.chunk - b.chunk);
    return true;
  }

  /** Takes a `reading-ended` for `readId`. */
  end(readId: number): void {
    if (readId === this.readId) this.ended = true;
  }

  segment(segment: number): ReadingSegment | null {
    return this.segments.get(segment) ?? null;
  }

  /** The segments received so far, in order. */
  allSegments(): ReadingSegment[] {
    return [...this.segments.values()].sort((a, b) => a.segment - b.segment);
  }

  /** The chunks received so far, by start. */
  allChunks(): readonly ChunkTimeline[] {
    return this.chunks;
  }

  /**
   * The segment to show at `position`: the one of the chunk playing, or the
   * first one before any chunk starts.
   */
  currentSegment(position: number): ReadingSegment | null {
    const chunk = activeChunk(this.chunks, position);
    if (chunk) {
      const segment = this.segments.get(chunk.segment);
      if (segment) return segment;
    }
    return this.allSegments()[0] ?? null;
  }

  /**
   * The sentence and word at `position`. The word is left out when the
   * segment has word highlighting off.
   */
  activeAt(position: number): ActiveReading | null {
    const chunk = activeChunk(this.chunks, position);
    if (!chunk) return null;
    const sentence = activeSentence(chunk, position);
    const segment = this.segments.get(chunk.segment);
    const timed = activeWord(chunk, position);
    const word = segment && segment.word_highlight ? timed : null;
    return {
      segment: chunk.segment,
      chunk: chunk.chunk,
      sentence: sentence
        ? { start: sentence.text_start, end: sentence.text_end }
        : null,
      word: word
        ? { start: word.text_start, end: word.text_end, source: word.source }
        : null,
      follow: timed ? timed.text_start : null,
    };
  }
}

/** Whether two readings light the same text the same way. */
export function sameReading(
  a: ActiveReading | null,
  b: ActiveReading | null,
): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return (
    a.segment === b.segment &&
    a.chunk === b.chunk &&
    sameRange(a.sentence, b.sentence) &&
    sameRange(a.word, b.word) &&
    a.word?.source === b.word?.source &&
    a.follow === b.follow
  );
}

function sameRange(a: TextRange | null, b: TextRange | null): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return a.start === b.start && a.end === b.end;
}
