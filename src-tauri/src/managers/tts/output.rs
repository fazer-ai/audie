//! A read's audio on its way out: resampled and joined with crossfades,
//! queued in the player with a count of the samples played, and written to
//! the history.

use super::*;
use crate::timeline::HistoryTimeline;

/// Why pushing audio stopped.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum PushStop {
    /// The read went past [`MAX_READ_AUDIO_SECS`].
    OverBudget,
    /// The read was stopped while waiting for room in the player.
    Cancelled,
}

/// Audio is handed on in blocks of at most this much (at the read's rate),
/// so a long piece at another rate is never converted all at once.
pub(super) const PUSH_BLOCK_SECS: f64 = 0.25;

/// A read's audio before the player: brought to one sample rate (the first
/// chunk's) with a band-limited resampler, checked against the read's audio
/// budget and joined with crossfades, block by block.
pub(super) struct AudioPrep {
    joiner: ChunkJoiner,
    /// The same audio joined for the history, per text: the playback
    /// crossfades a text into the next, the history keeps each text's own
    /// audio (see [`AudioPrep::end_text`]).
    history: ChunkJoiner,
    /// Joined for the history and not handed over yet.
    history_ready: Vec<f32>,
    rate: Option<u32>,
    /// Converts the current chunk when its rate differs from the read's.
    resampler: Option<(u32, SincResampler)>,
    received_secs: f64,
    budget_secs: f64,
    /// Samples held here (crossfade tail, resampler history, at the read's
    /// rate), published after each block so the queue limit counts them.
    held: Arc<AtomicU64>,
    /// The current chunk's own audio at the read's rate, before any
    /// crossfade: what its timeline is estimated over.
    chunk_audio: Vec<f32>,
}

impl AudioPrep {
    pub(super) fn new(budget_secs: f64) -> Self {
        Self {
            joiner: ChunkJoiner::default(),
            history: ChunkJoiner::default(),
            history_ready: Vec::new(),
            rate: None,
            resampler: None,
            received_secs: 0.0,
            budget_secs,
            held: Arc::new(AtomicU64::new(0)),
            chunk_audio: Vec::new(),
        }
    }

    /// Samples held back (crossfade, resampler history), at the read's rate.
    fn held(&self) -> u64 {
        let joined = (self.joiner.tail.len() + self.joiner.head.len()) as u64;
        let resampling = match (&self.resampler, self.rate) {
            (Some((from, resampler)), Some(to)) => {
                resampler.held() as u64 * u64::from(to) / u64::from((*from).max(1)) + 1
            }
            _ => 0,
        };
        joined + resampling
    }

    fn publish_held(&self) {
        self.held.store(self.held(), Ordering::Relaxed);
    }

    pub(super) fn rate(&self) -> Option<u32> {
        self.rate
    }

    pub(super) fn begin_chunk(&mut self) {
        self.resampler = None;
        self.chunk_audio.clear();
        self.joiner.begin_chunk();
        self.history.begin_chunk();
    }

    /// The current chunk's audio so far, at the read's rate.
    pub(super) fn chunk_audio(&self) -> &[f32] {
        &self.chunk_audio
    }

    /// Takes frames of the current chunk at the read's rate: joined for the
    /// player and for the history. Returns what is ready to play.
    fn take_frames(&mut self, frames: &[f32]) -> Vec<f32> {
        self.chunk_audio.extend_from_slice(frames);
        self.history_ready.extend(self.history.push(frames));
        self.joiner.push(frames)
    }

    /// Ends the resampling of the current rate, if any: what the resampler
    /// still holds belongs before whatever comes next at another rate.
    fn drain_resampler(&mut self) -> Vec<f32> {
        let Some((_, mut resampler)) = self.resampler.take() else {
            return Vec::new();
        };
        let mut frames = Vec::new();
        resampler.finish(&mut |frame| frames.extend_from_slice(frame));
        self.take_frames(&frames)
    }

    /// The history's audio joined so far.
    fn take_history(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.history_ready)
    }

    /// The current text is over for the history: what its joiner holds
    /// back is its own, and the next text starts fresh (never blended with
    /// this one, whatever the playback does at the seam).
    fn end_text(&mut self) -> Vec<f32> {
        let tail = self.history.flush();
        self.history = ChunkJoiner::default();
        let mut ready = self.take_history();
        ready.extend(tail);
        ready
    }

    /// Takes a piece of the current chunk. Before each block, checks the
    /// budget and asks `room` (which may wait for the player; `false` when
    /// the read was stopped), then hands what is ready to play to `emit`.
    pub(super) fn push(
        &mut self,
        samples: &[f32],
        rate: u32,
        room: &mut dyn FnMut() -> bool,
        emit: &mut dyn FnMut(Vec<f32>) -> bool,
    ) -> Result<(), PushStop> {
        if rate == 0 {
            return Ok(());
        }
        let read_rate = *self.rate.get_or_insert(rate);
        // Input samples per block: PUSH_BLOCK_SECS of output whatever the
        // ratio.
        let block = ((PUSH_BLOCK_SECS * f64::from(rate)) as usize).max(1);
        for piece in samples.chunks(block) {
            let piece_secs = piece.len() as f64 / f64::from(rate);
            if self.received_secs + piece_secs > self.budget_secs {
                return Err(PushStop::OverBudget);
            }
            if !room() {
                return Err(PushStop::Cancelled);
            }
            self.received_secs += piece_secs;
            // A change of rate inside a chunk: the audio at the previous
            // rate ends first, in order.
            let mut ready = if self
                .resampler
                .as_ref()
                .is_some_and(|(from, _)| *from != rate)
            {
                self.drain_resampler()
            } else {
                Vec::new()
            };
            if rate == read_rate {
                ready.extend(self.take_frames(piece));
                self.publish_held();
                if !emit(ready) {
                    return Err(PushStop::Cancelled);
                }
                continue;
            }
            if self.resampler.is_none() {
                self.resampler = Some((rate, SincResampler::new(rate, read_rate)));
            }
            let (_, mut resampler) = self.resampler.take().expect("set above");
            let mut frames = Vec::new();
            resampler.push(piece, &mut |frame| frames.extend_from_slice(frame));
            self.resampler = Some((rate, resampler));
            ready.extend(self.take_frames(&frames));
            self.publish_held();
            if !emit(ready) {
                return Err(PushStop::Cancelled);
            }
        }
        Ok(())
    }

    /// The current chunk ended: drains the resampler and blends a start
    /// shorter than the crossfade.
    pub(super) fn finish_chunk(&mut self, emit: &mut dyn FnMut(Vec<f32>) -> bool) {
        if self.resampler.is_some() {
            let ready = self.drain_resampler();
            self.publish_held();
            if !emit(ready) {
                return;
            }
        }
        let history_start = self.history.finish_chunk();
        self.history_ready.extend(history_start);
        let ready = self.joiner.finish_chunk();
        self.publish_held();
        let _ = emit(ready);
    }

    pub(super) fn flush(&mut self) -> Vec<f32> {
        let ready = self.joiner.flush();
        self.publish_held();
        ready
    }
}

/// How much audio waits in the player, readable while the read's output is
/// borrowed (by the engine's audio callback).
#[derive(Clone, Default)]
pub(super) struct QueueGauge {
    /// Samples sent to the player.
    appended: Arc<AtomicU64>,
    /// Samples the player consumed.
    played: Arc<AtomicU64>,
    /// The read's sample rate, 0 until the first audio.
    rate: Arc<std::sync::atomic::AtomicU32>,
    /// Samples held before the player (see [`AudioPrep::held`]).
    held: Arc<AtomicU64>,
}

impl QueueGauge {
    pub(super) fn rate(&self) -> u32 {
        match self.rate.load(Ordering::Relaxed) {
            0 => 24_000,
            rate => rate,
        }
    }

    /// Seconds of audio sent to the player so far.
    pub(super) fn queued_secs(&self) -> f32 {
        self.appended.load(Ordering::Relaxed) as f32 / self.rate() as f32
    }

    /// Seconds of audio waiting in the player.
    /// Seconds of audio waiting: in the player, plus what is held back
    /// before it (crossfade tail, resampler history).
    pub(super) fn ahead_secs(&self) -> f32 {
        let appended = self.appended.load(Ordering::Relaxed);
        let played = self.played.load(Ordering::Relaxed);
        let held = self.held.load(Ordering::Relaxed);
        (appended.saturating_sub(played) + held) as f32 / self.rate() as f32
    }

    /// Whether more than `limit` seconds are waiting. Applies from the first
    /// sample on: playback starts long before (STREAM_START_BUFFER_SECS), so
    /// a paused or stalled player is the only thing that makes this wait.
    pub(super) fn over(&self, limit: f32) -> bool {
        self.ahead_secs() > limit
    }
}

/// A player source that counts the samples the player consumed.
pub(super) struct Counted {
    inner: SamplesBuffer,
    played: Arc<AtomicU64>,
}

impl Iterator for Counted {
    type Item = rodio::Sample;

    fn next(&mut self) -> Option<Self::Item> {
        let sample = self.inner.next();
        if sample.is_some() {
            self.played.fetch_add(1, Ordering::Relaxed);
        }
        sample
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl rodio::Source for Counted {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.inner.channels()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

/// Whether a chunk's audio was queued (see [`enqueue_if_current`]).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Enqueue {
    Appended,
    /// The read was stopped: nothing queued.
    NotOwned,
    /// The engine was switched or unloaded: nothing queued.
    Stale,
}

pub(super) fn counted(played: &Arc<AtomicU64>, sample_rate: u32, samples: Vec<f32>) -> Counted {
    Counted {
        inner: SamplesBuffer::new(
            NonZero::new(1u16).unwrap(),
            NonZero::new(sample_rate).unwrap(),
            samples,
        ),
        played: Arc::clone(played),
    }
}

/// Queues audio on the read's player only while `request_id` owns the
/// request and its engine generation is current, checked under the request
/// lock (which every stop takes) and the slot lock (which invalidation
/// takes), with the append inside both. rodio's `append` clears a stop, so
/// an append landing after one would resume a stopped player, and on a
/// stopped player with sounds still queued it waits for them to drain.
/// Every stop of a read's player either takes ownership away first under
/// the request lock (stop, cancel, model switch, reconfigure) or is done by
/// the read thread itself, which queues nothing after it. So a player found
/// owned here is not stopped, `append` returns at once, and the dispatch
/// permit held around a synthesis is never stuck behind it. Every append
/// of a read, the held-back tail included, goes through here.
#[allow(clippy::too_many_arguments)]
pub(super) fn enqueue_if_current<E>(
    requests: &RequestState,
    request_id: u64,
    slot: &EngineSlot<E>,
    read_generation: u64,
    sink: &Player,
    played: &Arc<AtomicU64>,
    sample_rate: u32,
    samples: Vec<f32>,
) -> Enqueue {
    requests
        .with_owned(request_id, || {
            slot.with_current(read_generation, || {
                sink.append(counted(played, sample_rate, samples))
            })
            .map_or(Enqueue::Stale, |()| Enqueue::Appended)
        })
        .unwrap_or(Enqueue::NotOwned)
}

/// Where a read's audio goes: the player (counted, for the overlay and for
/// backpressure) and the history file, written as it plays.
pub(super) struct ReadOutput {
    prep: AudioPrep,
    sender: AudioSender,
}

/// The player end of [`ReadOutput`].
pub(super) struct AudioSender {
    sink: Arc<Player>,
    gauge: QueueGauge,
    /// Writes the history off this thread; `None` without a history.
    history: Option<HistoryWriter>,
    /// Who may queue audio; `None` only in tests.
    gate: Option<EnqueueGate>,
    /// Why audio was refused; nothing is queued after that.
    refused: Option<Enqueue>,
}

/// Queues audio for one read (player, consumed-sample counter, rate,
/// samples): [`enqueue_if_current`] bound to that read.
pub(super) type EnqueueGate = Box<dyn FnMut(&Player, &Arc<AtomicU64>, u32, Vec<f32>) -> Enqueue>;

impl ReadOutput {
    pub(super) fn new(
        sink: Arc<Player>,
        history: Option<Arc<dyn HistoryStore>>,
        gate: Option<EnqueueGate>,
    ) -> Self {
        Self::with_budget(sink, history, gate, MAX_READ_AUDIO_SECS)
    }

    pub(super) fn with_budget(
        sink: Arc<Player>,
        history: Option<Arc<dyn HistoryStore>>,
        gate: Option<EnqueueGate>,
        budget_secs: f64,
    ) -> Self {
        let prep = AudioPrep::new(budget_secs);
        let gauge = QueueGauge {
            held: Arc::clone(&prep.held),
            ..QueueGauge::default()
        };
        Self {
            prep,
            sender: AudioSender {
                sink,
                gauge,
                history: history.map(HistoryWriter::spawn),
                gate,
                refused: None,
            },
        }
    }

    /// A continuation begins: it gets the read's whole audio budget.
    pub(super) fn begin_segment(&mut self) {
        self.prep.received_secs = 0.0;
    }

    /// Why audio stopped being queued (the read was stopped, or its engine
    /// switched or unloaded), if it did.
    pub(super) fn refused(&self) -> Option<&Enqueue> {
        self.sender.refused.as_ref()
    }

    pub(super) fn gauge(&self) -> QueueGauge {
        self.sender.gauge.clone()
    }

    pub(super) fn played(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.sender.gauge.played)
    }

    pub(super) fn appended(&self) -> u64 {
        self.sender.gauge.appended.load(Ordering::Relaxed)
    }

    pub(super) fn queued_secs(&self) -> f32 {
        self.sender.gauge.queued_secs()
    }

    pub(super) fn queued_ahead_secs(&self) -> f32 {
        self.sender.gauge.ahead_secs()
    }

    pub(super) fn begin_chunk(&mut self) {
        self.prep.begin_chunk();
    }

    /// Where the first sample holding the current chunk's audio sits in the
    /// stream sent to the player (after any prefix that is only the
    /// previous chunk's held tail), `None` while the chunk has contributed
    /// nothing to play (no audio yet, audio that resampled to no sample, or
    /// a start still gathering for the crossfade). The player has played
    /// some of the chunk once it consumed past this.
    pub(super) fn chunk_start(&self) -> Option<u64> {
        self.prep.joiner.chunk_start()
    }

    /// [`Self::chunk_start`] in the history file of the current text.
    pub(super) fn history_chunk_start(&self) -> Option<u64> {
        self.prep.history.chunk_start()
    }

    /// The read's sample rate, once its first audio arrived.
    pub(super) fn rate(&self) -> Option<u32> {
        self.prep.rate()
    }

    /// The current chunk's own audio so far, at the read's rate.
    pub(super) fn chunk_audio(&self) -> &[f32] {
        self.prep.chunk_audio()
    }

    pub(super) fn push(
        &mut self,
        samples: &[f32],
        rate: u32,
        room: &mut dyn FnMut() -> bool,
    ) -> Result<(), PushStop> {
        let read_rate = *self.prep.rate.get_or_insert(rate);
        self.sender.gauge.rate.store(read_rate, Ordering::Relaxed);
        let sender = &mut self.sender;
        let pushed = self.prep.push(samples, rate, room, &mut |ready| {
            sender.send(ready, read_rate)
        });
        self.record_history();
        pushed
    }

    pub(super) fn finish_chunk(&mut self) {
        let Some(rate) = self.prep.rate() else {
            return;
        };
        let sender = &mut self.sender;
        self.prep
            .finish_chunk(&mut |ready| sender.send(ready, rate));
        self.record_history();
    }

    /// Hands the history what was joined for it, while the read's audio
    /// is still accepted.
    fn record_history(&mut self) {
        let ready = self.prep.take_history();
        if let (Some(rate), None) = (self.prep.rate(), self.sender.refused.as_ref()) {
            self.sender.record(&ready, rate);
        }
    }

    pub(super) fn flush(&mut self) {
        let ready = self.prep.flush();
        if let Some(rate) = self.prep.rate() {
            let _ = self.sender.send(ready, rate);
        }
    }

    /// The text read so far is over: its audio becomes a history entry
    /// with `text` and its `timeline` (chunks placed in the entry's audio),
    /// saved by the history worker.
    pub(super) fn save_history(&mut self, text: String, timeline: Option<HistoryTimeline>) {
        let own_tail = self.prep.end_text();
        if let (Some(rate), None) = (self.prep.rate(), self.sender.refused.as_ref()) {
            self.sender.record(&own_tail, rate);
        }
        if let Some(history) = self.sender.history.as_mut() {
            history.save(text, timeline);
        }
    }
}

impl AudioSender {
    /// Queues `ready` on the player (see [`enqueue_if_current`]). `false`
    /// once audio was refused: nothing more is queued for this read. The
    /// history gets its own join of the audio (see [`AudioPrep::end_text`]).
    fn send(&mut self, ready: Vec<f32>, rate: u32) -> bool {
        if self.refused.is_some() {
            return false;
        }
        if ready.is_empty() || rate == 0 {
            return true;
        }
        let len = ready.len() as u64;
        let outcome = match &mut self.gate {
            Some(gate) => gate(&self.sink, &self.gauge.played, rate, ready),
            None => {
                self.sink.append(counted(&self.gauge.played, rate, ready));
                Enqueue::Appended
            }
        };
        if outcome != Enqueue::Appended {
            self.refused = Some(outcome);
            return false;
        }
        self.gauge.appended.fetch_add(len, Ordering::Relaxed);
        true
    }

    /// Hands `samples` to the history worker (see [`HistoryWriter`]).
    pub(super) fn record(&mut self, samples: &[f32], rate: u32) {
        if let Some(history) = self.history.as_mut() {
            history.record(samples, rate);
        }
    }
}

/// Where a read's history goes: the history manager in the app.
pub(super) trait HistoryStore: Send + Sync {
    /// A new file for a text's audio.
    fn begin(&self, sample_rate: u32) -> anyhow::Result<HistorySpool>;
    /// Adds the finished file to the history with its text and, when the
    /// read built one, the timeline of its chunks in the file's samples.
    fn save(
        &self,
        spool: HistorySpool,
        text: String,
        timeline: Option<HistoryTimeline>,
    ) -> anyhow::Result<()>;
}

impl HistoryStore for HistoryManager {
    fn begin(&self, sample_rate: u32) -> anyhow::Result<HistorySpool> {
        self.begin_spool(sample_rate)
    }

    /// The history keeps no timeline yet: the file next to the WAV comes
    /// with the history highlight.
    fn save(
        &self,
        spool: HistorySpool,
        text: String,
        _timeline: Option<HistoryTimeline>,
    ) -> anyhow::Result<()> {
        self.save_spooled(spool, text)
    }
}

/// Jobs the history worker can have waiting: about 16 s of audio in
/// [`PUSH_BLOCK_SECS`] blocks.
pub(super) const HISTORY_QUEUE_JOBS: usize = 64;

pub(super) enum HistoryJob {
    Audio(Vec<f32>, u32),
    /// The text so far is over: save its audio under this text, with its
    /// timeline.
    Save(String, Option<HistoryTimeline>),
}

/// A read's history, written by a worker of its own through a bounded
/// queue, so a slow or stalled disk never holds up the read (its callbacks
/// run with the HTTP body open and the dispatch permit held). If the queue
/// fills, the history of the rest of the read is dropped instead of
/// waiting, and the read goes on.
pub(super) struct HistoryWriter {
    tx: mpsc::SyncSender<HistoryJob>,
    pub(super) abandoned: Arc<AtomicBool>,
}

impl HistoryWriter {
    pub(super) fn spawn(store: Arc<dyn HistoryStore>) -> Self {
        Self::spawn_with_capacity(store, HISTORY_QUEUE_JOBS)
    }

    pub(super) fn spawn_with_capacity(store: Arc<dyn HistoryStore>, capacity: usize) -> Self {
        let (tx, rx) = mpsc::sync_channel(capacity);
        let abandoned = Arc::new(AtomicBool::new(false));
        let worker_abandoned = Arc::clone(&abandoned);
        thread::spawn(move || history_worker(rx, store.as_ref(), &worker_abandoned));
        Self { tx, abandoned }
    }

    pub(super) fn record(&mut self, samples: &[f32], rate: u32) {
        self.send(HistoryJob::Audio(samples.to_vec(), rate));
    }

    pub(super) fn save(&mut self, text: String, timeline: Option<HistoryTimeline>) {
        self.send(HistoryJob::Save(text, timeline));
    }

    /// Never waits: a full queue gives the read's history up.
    fn send(&mut self, job: HistoryJob) {
        if self.abandoned.load(Ordering::SeqCst) {
            return;
        }
        match self.tx.try_send(job) {
            Ok(()) => {}
            Err(mpsc::TrySendError::Full(_)) => {
                self.abandoned.store(true, Ordering::SeqCst);
                warn!("The history of this read fell behind; it is not saved");
            }
            Err(mpsc::TrySendError::Disconnected(_)) => {
                self.abandoned.store(true, Ordering::SeqCst);
            }
        }
    }
}

/// Writes each text of a read to its own file and saves it when the text
/// is over. A failure drops that text's history (logged), never the read.
/// Once the read gave its history up, whatever is left is discarded (an
/// unfinished file is deleted when dropped).
pub(super) fn history_worker(
    rx: mpsc::Receiver<HistoryJob>,
    store: &dyn HistoryStore,
    abandoned: &AtomicBool,
) {
    let mut spool: Option<HistorySpool> = None;
    let mut failed = false;
    for job in rx {
        if abandoned.load(Ordering::SeqCst) {
            spool = None;
            continue;
        }
        match job {
            HistoryJob::Audio(samples, rate) => {
                if failed {
                    continue;
                }
                if spool.is_none() {
                    match store.begin(rate) {
                        Ok(started) => spool = Some(started),
                        Err(e) => {
                            error!("Could not start the history file of this read: {}", e);
                            failed = true;
                            continue;
                        }
                    }
                }
                if let Some(file) = spool.as_mut() {
                    if let Err(e) = file.write(&samples) {
                        error!("Could not write the history file of this read: {}", e);
                        spool = None;
                        failed = true;
                    }
                }
            }
            HistoryJob::Save(text, timeline) => {
                if let Some(file) = spool.take().filter(|f| f.samples() > 0) {
                    if let Err(e) = store.save(file, text, timeline) {
                        error!("Failed to save TTS history entry: {}", e);
                    }
                }
                failed = false;
            }
        }
    }
}

/// Joins chunks' audio on its way to the player, crossfading each chunk's
/// last [`CROSSFADE_SAMPLES`] into the start of the next to avoid clicks.
/// Audio may arrive in pieces of any size: the tail of each piece is held
/// back until more audio (or the end of the read) shows whether it is the
/// end of its chunk.
#[derive(Default)]
pub(super) struct ChunkJoiner {
    /// Held back: the end of the audio so far.
    tail: Vec<f32>,
    /// `tail` ends the previous chunk and still has to be crossfaded into
    /// the start of the current one.
    at_boundary: bool,
    /// Start of the current chunk, gathered until it is long enough to
    /// crossfade.
    head: Vec<f32>,
    /// Samples handed out so far: positions in the joined stream.
    emitted: u64,
    /// Where the current chunk's first sample sits in the joined stream,
    /// once that is settled (see [`ChunkJoiner::chunk_start`]).
    chunk_start: Option<u64>,
}

impl ChunkJoiner {
    /// A new chunk starts: what is held back ends the previous one.
    pub(super) fn begin_chunk(&mut self) {
        self.at_boundary = !self.tail.is_empty();
        self.chunk_start = None;
    }

    /// Position, in the stream this joiner hands out, of the first sample
    /// that holds any of the current chunk's audio (a blended one counts).
    /// Samples before it are only the previous chunk's. `None` until the
    /// chunk has audio placed in the stream (a start shorter than the
    /// crossfade is placed when the chunk ends).
    pub(super) fn chunk_start(&self) -> Option<u64> {
        self.chunk_start
    }

    /// Takes a piece of the current chunk; returns the audio ready to play.
    pub(super) fn push(&mut self, samples: &[f32]) -> Vec<f32> {
        if self.at_boundary {
            self.head.extend_from_slice(samples);
            if self.head.len() < CROSSFADE_SAMPLES {
                return Vec::new();
            }
            return self.cross_boundary();
        }
        if self.chunk_start.is_none() && !samples.is_empty() {
            self.chunk_start = Some(self.emitted + self.tail.len() as u64);
        }
        let out = self.hold_back_tail(samples.to_vec());
        self.emit(out)
    }

    /// The current chunk ended: a start shorter than the crossfade is
    /// blended now. Returns the audio ready to play.
    pub(super) fn finish_chunk(&mut self) -> Vec<f32> {
        if self.at_boundary && !self.head.is_empty() {
            return self.cross_boundary();
        }
        Vec::new()
    }

    /// End of the read: whatever is held back.
    pub(super) fn flush(&mut self) -> Vec<f32> {
        if self.at_boundary && !self.head.is_empty() && self.chunk_start.is_none() {
            self.chunk_start = Some(self.emitted + self.tail.len() as u64);
        }
        self.at_boundary = false;
        let mut out = std::mem::take(&mut self.tail);
        out.append(&mut self.head);
        self.emit(out)
    }

    fn emit(&mut self, out: Vec<f32>) -> Vec<f32> {
        self.emitted += out.len() as u64;
        out
    }

    fn cross_boundary(&mut self) -> Vec<f32> {
        let mut head = std::mem::take(&mut self.head);
        let prev_tail = std::mem::take(&mut self.tail);
        // A head shorter than the tail blends into its end: the tail's
        // start comes out unblended, ahead of the chunk's first sample.
        let prefix = prev_tail.len().saturating_sub(head.len()) as u64;
        if self.chunk_start.is_none() {
            self.chunk_start = Some(self.emitted + prefix);
        }
        apply_crossfade(&prev_tail, &mut head);
        self.at_boundary = false;
        let out = self.hold_back_tail(head);
        self.emit(out)
    }

    fn hold_back_tail(&mut self, samples: Vec<f32>) -> Vec<f32> {
        let mut buffer = std::mem::take(&mut self.tail);
        buffer.extend(samples);
        if buffer.len() > CROSSFADE_SAMPLES {
            self.tail = buffer.split_off(buffer.len() - CROSSFADE_SAMPLES);
            buffer
        } else {
            self.tail = buffer;
            Vec::new()
        }
    }
}

/// Linear crossfade: blend `prev_tail` into the beginning of `samples`.
/// If `samples` is shorter than `prev_tail`, only the overlapping portion is blended
/// and the non-overlapping prefix of `prev_tail` is prepended.
pub(super) fn apply_crossfade(prev_tail: &[f32], samples: &mut Vec<f32>) {
    let overlap = prev_tail.len().min(samples.len());
    for i in 0..overlap {
        let t = (i + 1) as f32 / (overlap + 1) as f32;
        samples[i] = prev_tail[prev_tail.len() - overlap + i] * (1.0 - t) + samples[i] * t;
    }
    if prev_tail.len() > overlap {
        let prefix = &prev_tail[..prev_tail.len() - overlap];
        samples.splice(0..0, prefix.iter().copied());
    }
}
