use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use rtrb::{Consumer, Producer, RingBuffer};

/// Whether sound may come out. Closing it takes effect on the next call of the device, whatever the
/// rest of the player is doing.
#[derive(Default)]
pub(super) struct Gate(AtomicBool);

impl Gate {
    pub(super) fn set_open(&self, open: bool) {
        self.0.store(open, Ordering::Release);
    }

    fn is_open(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Signs of life of one stream.
#[derive(Default)]
pub(super) struct Health {
    pub calls: AtomicU64,
    pub failed: AtomicBool,
}

/// Frames of the reading that the device took in one call.
#[derive(Debug, Clone, Copy)]
pub(super) struct Block {
    /// Frames this stream had taken before.
    pub first: u64,
    pub frames: u64,
    /// When the first of them leaves the speaker.
    pub heard_at: Instant,
}

/// Blocks that fit before the worker reads them. A device asks for one every 3 to 20 ms.
const BLOCKS: usize = 512;

/// The sound for one stream, from the side of the device. It never waits, allocates or takes a lock,
/// so it can run on the thread the system calls for audio.
pub struct Render {
    samples: Consumer<f32>,
    blocks: Producer<Block>,
    gate: Arc<Gate>,
    health: Arc<Health>,
    taken: u64,
}

impl Render {
    /// The render of a stream that is fed `ahead` frames early, and the ends that feed and follow it.
    pub(super) fn new(
        ahead: usize,
        gate: Arc<Gate>,
        health: Arc<Health>,
    ) -> (Self, Producer<f32>, Consumer<Block>) {
        let (samples_in, samples) = RingBuffer::new(ahead);
        let (blocks, blocks_out) = RingBuffer::new(BLOCKS);
        let render = Self {
            samples,
            blocks,
            gate,
            health,
            taken: 0,
        };
        (render, samples_in, blocks_out)
    }

    /// Calls `write` once for each of `frames`, with silence for what there is no sound for.
    /// `heard_at` is when the first of them leaves the speaker, with the delay of the device in it.
    pub fn render(&mut self, frames: usize, heard_at: Instant, mut write: impl FnMut(f32)) {
        self.health.calls.fetch_add(1, Ordering::Relaxed);
        let ready = if self.gate.is_open() {
            self.samples.slots().min(frames)
        } else {
            0
        };
        let mut written = 0;
        if ready > 0
            && let Ok(chunk) = self.samples.read_chunk(ready)
        {
            for sample in chunk {
                write(sample);
            }
            written = ready;
            let block = Block {
                first: self.taken,
                frames: ready as u64,
                heard_at,
            };
            self.taken += block.frames;
            // Full only when the worker has not run for seconds. The next block says where it is.
            let _full = self.blocks.push(block);
        }
        for _ in written..frames {
            write(0.0);
        }
    }
}
