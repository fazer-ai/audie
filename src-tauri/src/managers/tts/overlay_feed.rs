//! The overlay's feed: what the synthesis loop tells the overlay text
//! updater about each chunk, and the updater that follows the player.

use super::*;

/// What the synthesis loop tells the overlay text updater about a chunk,
/// with positions in the read's stream of samples sent to the player.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum ChunkAudio {
    /// The chunk's audio starts at this sample.
    Started(usize, u64),
    /// The chunk's audio ends at this sample.
    Finished(usize, u64),
    /// A revision of the timeline of a chunk already started, with times
    /// relative to the chunk: the updater places it and emits it.
    Timeline(Box<ChunkTimeline>),
}

/// What the overlay text updater follows: where each chunk starts and
/// ends, and how many samples the player consumed.
pub(super) struct OverlayFeed {
    pub(super) rx: mpsc::Receiver<ChunkAudio>,
    pub(super) played: Arc<AtomicU64>,
    /// The read's rate (known once playback starts).
    pub(super) gauge: QueueGauge,
    /// The read's player: paused while the start cue plays.
    pub(super) player: Arc<Player>,
}

/// A chunk with audio, in the order it reached the player.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct OverlayEntry {
    index: usize,
    start: u64,
    end: Option<u64>,
}

/// Follows `message`. A timeline comes back placed in the read's stream:
/// its `start` is the chunk's, and its `end` the chunk's start plus the
/// length the builder gave it.
pub(super) fn apply_chunk_audio(
    message: ChunkAudio,
    entries: &mut Vec<OverlayEntry>,
) -> Option<ChunkTimeline> {
    match message {
        ChunkAudio::Started(index, start) => entries.push(OverlayEntry {
            index,
            start,
            end: None,
        }),
        ChunkAudio::Finished(index, end) => {
            if let Some(entry) = entries.iter_mut().rev().find(|e| e.index == index) {
                entry.end = Some(end);
            }
        }
        ChunkAudio::Timeline(timeline) => {
            let entry = entries
                .iter()
                .rev()
                .find(|e| e.index == timeline.chunk as usize)?;
            return Some(place_timeline(*timeline, entry.start));
        }
    }
    None
}

/// `timeline` (relative to its chunk) with the chunk's sample 0 at `start`.
pub(super) fn place_timeline(mut timeline: ChunkTimeline, start: u64) -> ChunkTimeline {
    timeline.start = start;
    timeline.end = timeline.end.map(|len| start + len);
    timeline
}

/// The entry playing once the player has consumed `played` samples: the
/// last one whose first sample was consumed (`start` is that sample's
/// zero-based position, so the count must be past it). A pause or an
/// underrun exactly at a seam leaves the previous entry playing.
pub(super) fn playing_entry(entries: &[OverlayEntry], played: u64) -> Option<usize> {
    entries.iter().rposition(|e| e.start < played)
}

/// Whether the player ran out of audio: it consumed everything of the last
/// chunk that arrived, and that chunk is complete.
pub(super) fn player_starved(entries: &[OverlayEntry], played: u64) -> bool {
    entries
        .last()
        .and_then(|e| e.end)
        .is_some_and(|end| played >= end)
}

/// The read that owns what it shows on the overlay. The overlay events
/// (`overlay-text`, `tts-continuation`) are global, so a read emits them
/// only while it owns the request, under the request lock, like showing
/// and hiding the overlay: a stop either lands before (and nothing is
/// emitted) or after (and its cleanup, or the newer read's show, comes
/// later).
#[derive(Clone)]
pub(super) struct ReadOwner {
    pub(super) requests: Arc<RequestState>,
    pub(super) request_id: u64,
}

impl ReadOwner {
    /// Runs `emit` only while this read owns the request. Returns whether
    /// it ran.
    pub(super) fn emit(&self, emit: impl FnOnce()) -> bool {
        self.requests.with_owned(self.request_id, emit).is_some()
    }
}

/// The continuation the overlay's "Up next" label stands for. Found ones
/// are announced by the read, and the label goes away only when that
/// continuation (or a later one) starts playing: a late overlay update
/// about an earlier text never clears the label of the next. Nothing is
/// emitted once the read no longer owns the request.
pub(super) struct UpNext {
    owner: ReadOwner,
    pending: Mutex<Option<usize>>,
}

impl UpNext {
    pub(super) fn new(owner: ReadOwner) -> Self {
        Self {
            owner,
            pending: Mutex::new(None),
        }
    }

    /// Continuation `segment` was found: show "Up next".
    pub(super) fn announce(&self, segment: usize, host: &dyn ReadHost) {
        let mut pending = self.pending.lock().unwrap_or_else(|p| p.into_inner());
        *pending = Some(segment);
        self.owner.emit(|| host.emit_continuation(true));
    }

    /// Text `segment` started playing (or was given up): the label goes
    /// away if it stood for it or for an earlier one.
    pub(super) fn started(&self, segment: usize, host: &dyn ReadHost) {
        let mut pending = self.pending.lock().unwrap_or_else(|p| p.into_inner());
        if pending.is_some_and(|p| p <= segment) {
            *pending = None;
            self.owner.emit(|| host.emit_continuation(false));
        }
    }
}

/// Ticks of [`overlay_text_updater`] between two `reading-progress` events
/// while the read plays (every 100 ms).
pub(super) const PROGRESS_EVERY_TICKS: u32 = 4;

/// Where playback stands, for `reading-progress`. Paused is the user's
/// pause only: the player held during the start cue waits like a player
/// out of audio.
pub(super) fn playback_state(lifecycle: u8, player_paused: bool, starved: bool) -> PlaybackState {
    if lifecycle == TtsLifecycleState::Paused as u8 {
        PlaybackState::Paused
    } else if starved || player_paused {
        PlaybackState::Starved
    } else {
        PlaybackState::Playing
    }
}

/// Runs on a dedicated thread, spawned when playback starts. Follows the
/// samples the player actually consumed (`played`) against where each
/// chunk's audio starts ([`ChunkAudio`]), and emits `overlay-text` when a
/// chunk starts playing, so the overlay shows the text being read aloud.
/// A pause or an underrun stops the player's count, and the overlay with it.
/// Emits each chunk's timeline placed in the read's stream
/// (`reading-chunk`), and the position of playback (`reading-progress`)
/// every [`PROGRESS_EVERY_TICKS`] ticks while it plays and at once when its
/// state changes (the end is the read's own, see `play_read`).
#[allow(clippy::too_many_arguments)]
pub(super) fn overlay_text_updater(
    feed: OverlayFeed,
    texts: &Mutex<Vec<OverlayChunk>>,
    up_next: &UpNext,
    owner: &ReadOwner,
    lifecycle_state: &AtomicU8,
    generation: &AtomicU64,
    host: &dyn ReadHost,
    read_started_at: Instant,
) {
    const TICK: Duration = Duration::from_millis(25);
    let OverlayFeed {
        rx,
        played,
        gauge,
        player,
    } = feed;
    let mut entries: Vec<OverlayEntry> = Vec::new();
    // Entry whose text is shown. Chunk 0's text is already shown by
    // show_speaking_overlay.
    let mut shown: usize = 0;
    let mut starved_since: Option<Instant> = None;
    let mut disconnected = false;
    let mut last_state: Option<PlaybackState> = None;
    let mut ticks_since_progress: u32 = 0;
    let progress = |state: PlaybackState| {
        let consumed = played.load(Ordering::SeqCst);
        owner.emit(|| {
            host.emit_reading_progress(&ReadingProgress {
                read_id: owner.request_id,
                played: consumed,
                sample_rate: gauge.rate(),
                state,
                latency_samples: 0,
            })
        })
    };

    loop {
        if generation.load(Ordering::SeqCst) != owner.request_id {
            return;
        }
        let state = lifecycle_state.load(Ordering::SeqCst);
        if state != TtsLifecycleState::Speaking as u8 && state != TtsLifecycleState::Paused as u8 {
            return;
        }
        loop {
            match rx.try_recv() {
                Ok(message) => {
                    if let Some(timeline) = apply_chunk_audio(message, &mut entries) {
                        if !owner.emit(|| host.emit_reading_chunk(&timeline)) {
                            return;
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        let consumed = played.load(Ordering::SeqCst);
        if let Some(playing) = playing_entry(&entries, consumed) {
            if playing > shown {
                shown = playing;
                let chunk = texts
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .get(entries[playing].index)
                    .cloned();
                let Some(chunk) = chunk else {
                    continue;
                };
                // A continuation's text starts with its first chunk's
                // audio, and its "Up next" label goes away then.
                up_next.started(chunk.segment, host);
                if !owner.emit(|| host.emit_overlay_text(&chunk.text)) {
                    return;
                }
                let gap_ms = starved_since
                    .take()
                    .map(|since| since.elapsed().as_millis() as u64)
                    .unwrap_or(0);
                info!(
                    "{}",
                    format_chunk_playback(
                        chunk.index,
                        chunk.total,
                        read_started_at.elapsed().as_millis() as u64,
                        gap_ms,
                    )
                );
            }
        }
        let starved = player_starved(&entries, consumed);
        if starved && disconnected {
            // Every chunk has played: the read reports the end as it ends.
            return;
        }
        if starved {
            starved_since.get_or_insert_with(Instant::now);
        }
        let now = playback_state(state, player.is_paused(), starved);
        ticks_since_progress += 1;
        let due = now == PlaybackState::Playing && ticks_since_progress >= PROGRESS_EVERY_TICKS;
        if last_state != Some(now) || due {
            if !progress(now) {
                return;
            }
            last_state = Some(now);
            ticks_since_progress = 0;
        }
        thread::sleep(TICK);
    }
}
