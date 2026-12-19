import { describe, expect, test } from "bun:test";
import type { PlaybackState, ReadingProgress } from "@/bindings";
import { ReadingClock } from "@/lib/reading/clock";

const RATE = 24000;

const tick = (
  played: number,
  state: PlaybackState = "playing",
  read_id = 1,
  latency_samples = 0,
): ReadingProgress => ({
  read_id,
  played,
  sample_rate: RATE,
  state,
  latency_samples,
});

describe("reading clock", () => {
  test("runs ahead of the last tick at the read's rate while playing", () => {
    const clock = new ReadingClock();
    clock.tick(tick(48000), 1000);
    expect(clock.position(1000)).toBe(48000);
    expect(clock.position(1100)).toBe(48000 + 2400);
  });

  test("runs ahead by at most 0.25 s", () => {
    const clock = new ReadingClock();
    clock.tick(tick(48000), 1000);
    expect(clock.position(1250)).toBe(48000 + 6000);
    expect(clock.position(5000)).toBe(48000 + 6000);
  });

  test("stands still while paused, starved or ended", () => {
    for (const state of ["paused", "starved", "ended"] as const) {
      const clock = new ReadingClock();
      clock.tick(tick(48000, state), 1000);
      expect(clock.position(1000)).toBe(48000);
      expect(clock.position(3000)).toBe(48000);
    }
  });

  test("stops on pause without going back from where it ran ahead to", () => {
    const clock = new ReadingClock();
    clock.tick(tick(48000), 1000);
    const ahead = clock.position(1040); // 960 samples ahead, under 50 ms.
    clock.tick(tick(48500, "paused"), 1040);
    expect(clock.position(1040)).toBe(ahead);
    expect(clock.position(4000)).toBe(ahead);
  });

  test("never goes back for a tick less than 50 ms behind", () => {
    const clock = new ReadingClock();
    clock.tick(tick(48000), 1000);
    const before = clock.position(1100); // 50400
    // 40 ms behind the prediction.
    clock.tick(tick(50400 - 960), 1100);
    expect(clock.position(1100)).toBe(before);
    // Later positions keep climbing once playback catches up.
    expect(clock.position(1200)).toBe(50400 - 960 + 2400);
  });

  test("goes back for a tick more than 50 ms behind", () => {
    const clock = new ReadingClock();
    clock.tick(tick(48000), 1000);
    clock.position(1200); // 52800
    clock.tick(tick(48000), 1200);
    expect(clock.position(1200)).toBe(48000);
  });

  test("is monotonic over a jittery stream of ticks", () => {
    const clock = new ReadingClock();
    let last = -1;
    let played = 0;
    for (let i = 0; i < 200; i++) {
      const now = i * 100 + ((i * 37) % 23);
      played += 2400 + (((i * 53) % 7) - 3) * 100;
      clock.tick(tick(played), now);
      for (let f = 0; f < 6; f++) {
        const position = clock.position(now + f * 16);
        expect(position).toBeGreaterThanOrEqual(last);
        last = position;
      }
    }
  });

  test("takes the output latency off", () => {
    const clock = new ReadingClock();
    clock.tick(tick(48000, "paused", 1, 4800), 1000);
    expect(clock.position(1000)).toBe(43200);
  });

  test("a new read starts from its own position", () => {
    const clock = new ReadingClock();
    clock.tick(tick(480000), 1000);
    clock.position(1000);
    clock.tick(tick(1200, "playing", 2), 1100);
    expect(clock.read).toBe(2);
    expect(clock.position(1100)).toBe(1200);
  });
});
