import type { ChunkTimeline, HistoryTimeline } from "@/bindings";
import {
  activeChunk,
  activeSentence,
  activeWord,
  lastAtOrBefore,
  type ActiveReading,
} from "@/lib/reading/timeline";

/**
 * A saved timeline ready for lookups: its chunks sorted by start, which is
 * how the writer saves them, but a file is input and the lookups are
 * binary searches.
 */
export function prepareHistoryTimeline(
  timeline: HistoryTimeline,
): HistoryTimeline {
  const chunks = [...timeline.chunks].sort(
    (a, b) => a.start - b.start || a.chunk - b.chunk,
  );
  return { ...timeline, chunks };
}

/** The sample of the entry's WAV at `seconds` of its audio element. */
export function sampleAt(timeline: HistoryTimeline, seconds: number): number {
  if (!isFinite(seconds) || seconds <= 0) return 0;
  return Math.round(seconds * timeline.sample_rate);
}

/**
 * What the entry's audio is saying at `seconds` (the audio element's
 * `currentTime`): the sentence and, with `wordHighlight`, the word. Null
 * before the first sample plays.
 */
export function historyReadingAt(
  timeline: HistoryTimeline,
  seconds: number,
  wordHighlight: boolean,
): ActiveReading | null {
  const position = sampleAt(timeline, seconds);
  const chunk = activeChunk(timeline.chunks, position);
  if (!chunk) return null;
  const sentence = activeSentence(chunk, position);
  const timed = activeWord(chunk, position);
  const word = wordHighlight ? timed : null;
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

/** How far past a word's start a click seeks (see secondsAtOffset). */
export const SEEK_INTO_SPAN_SECONDS = 0.001;

/**
 * Where in the audio, in seconds, the text at the UTF-16 `offset` is
 * spoken. The chunk is the one whose text holds the offset (or the last
 * one before it), and in it the word at the offset or the last word before
 * it (a click on a space or punctuation). A chunk without words, or a
 * click before its first word, gives the chunk's start. Null when the
 * offset is before every chunk.
 *
 * The time is a hair past the start ([SEEK_INTO_SPAN_SECONDS]): at the
 * exact start no sample of the word has played, so a paused player would
 * still light what came before it.
 */
export function secondsAtOffset(
  timeline: HistoryTimeline,
  offset: number,
): number | null {
  if (timeline.sample_rate <= 0) return null;
  let chunk: ChunkTimeline | null = null;
  for (const candidate of timeline.chunks) {
    if (candidate.text_start > offset) continue;
    const holds = offset < candidate.text_end;
    const chosenHolds = chunk !== null && offset < chunk.text_end;
    if (
      !chunk ||
      (holds && !chosenHolds) ||
      (holds === chosenHolds && candidate.text_start > chunk.text_start)
    ) {
      chunk = candidate;
    }
  }
  if (!chunk) return null;
  const index = lastAtOrBefore(chunk.words, offset, (w) => w.text_start);
  const start = index < 0 ? 0 : chunk.words[index].start;
  return (chunk.start + start) / timeline.sample_rate + SEEK_INTO_SPAN_SECONDS;
}
