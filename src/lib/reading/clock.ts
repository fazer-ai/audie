import type { PlaybackState, ReadingProgress } from "@/bindings";

/** Longest stretch the clock runs ahead of the last tick, in seconds. */
export const MAX_EXTRAPOLATION_SECS = 0.25;

/**
 * How far behind the predicted position a tick must land before the clock
 * is allowed to go back, in seconds. Anything closer is jitter, and the
 * clock holds its position until playback catches up.
 */
export const BACKWARD_TOLERANCE_SECS = 0.05;

/**
 * Playback position of one read, between `reading-progress` ticks.
 *
 * The backend reports `played` (samples of the read the mixer pulled) every
 * 100 ms. In between, the clock extrapolates at the read's rate while it
 * plays, for at most {@link MAX_EXTRAPOLATION_SECS}, and stands still in any
 * other state. The output latency is taken off, so the position is what the
 * person hears. The position never goes back within a read, unless a tick
 * lands more than {@link BACKWARD_TOLERANCE_SECS} behind the prediction.
 */
export class ReadingClock {
  private readId: number | null = null;
  private played = 0;
  private receivedAt = 0;
  private rate = 0;
  private state: PlaybackState = "paused";
  private latency = 0;
  /** Lowest position the clock may report: the last one it reported. */
  private floor = 0;

  /** The read the clock follows, or null before the first tick. */
  get read(): number | null {
    return this.readId;
  }

  get playbackState(): PlaybackState {
    return this.state;
  }

  /** Forgets the read, as before the first tick. */
  reset(): void {
    this.readId = null;
    this.played = 0;
    this.receivedAt = 0;
    this.rate = 0;
    this.state = "paused";
    this.latency = 0;
    this.floor = 0;
  }

  /** Takes a `reading-progress` tick, received at `now` (ms). */
  tick(progress: ReadingProgress, now: number): void {
    if (progress.read_id !== this.readId) {
      this.reset();
      this.readId = progress.read_id;
    } else {
      const predicted = this.raw(now);
      const next = progress.played - progress.latency_samples;
      const tolerance = BACKWARD_TOLERANCE_SECS * progress.sample_rate;
      if (next < predicted - tolerance) this.floor = 0;
    }
    this.played = progress.played;
    this.receivedAt = now;
    this.rate = progress.sample_rate;
    this.state = progress.state;
    this.latency = progress.latency_samples;
  }

  /** Position at `now` (ms), in samples of the read's stream. */
  position(now: number): number {
    if (this.readId === null) return 0;
    const position = Math.max(this.raw(now), this.floor);
    this.floor = position;
    return position;
  }

  private raw(now: number): number {
    let position = this.played;
    if (this.state === "playing") {
      const elapsed = Math.max(0, now - this.receivedAt);
      position += Math.min(
        (elapsed * this.rate) / 1000,
        MAX_EXTRAPOLATION_SECS * this.rate,
      );
    }
    return Math.max(0, position - this.latency);
  }
}
