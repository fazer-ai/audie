//! What the builder is told about a chunk.

use audie_timeline::{ReadPlan, SpokenRun, Utf16Index};

use crate::language::Segment;
use crate::speech::PreparedChunk;

/// Which chunk of which read a timeline belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChunkIds {
    pub read_id: u64,
    pub document_id: u64,
    pub segment: u32,
    /// Global index of the chunk in the read.
    pub chunk: u32,
}

/// The chunk of a [`ReadPlan`] the builder works on.
#[derive(Debug, Clone, Copy)]
pub struct PlanChunk<'a> {
    pub plan: &'a ReadPlan,
    /// Index of `plan.display`, built once per plan.
    pub display_utf16: &'a Utf16Index,
    /// Index of the chunk in `plan.chunks`.
    pub index: usize,
    pub ids: ChunkIds,
    /// UTF-16 offset of `plan.display` in the segment's display text: 0, or
    /// the clicked word on a restart. Added to every text position.
    pub spoken_from: u32,
}

/// What the preprocessing made of the chunk: the runs the engine speaks
/// ([`PreparedChunk::segments`]), how each maps back ([`PreparedChunk::spoken`])
/// and whether the LLM rewrote the text ([`PreparedChunk::rewritten`]).
#[derive(Debug, Clone, Copy)]
pub struct PreparedSpeech<'a> {
    pub runs: &'a [Segment],
    pub spoken: &'a [SpokenRun],
    pub rewritten: bool,
}

/// Where a part's audio lands after `join_parts` cut its edge silence and
/// crossfaded it: time `t` of the part (at its rate) is
/// `dst_start + (t - src_trim)` of the joined audio, limited to
/// `[dst_start, dst_start + len]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartPlacement {
    pub dst_start: u64,
    pub src_trim: u64,
    pub len: u64,
}

impl<'a> From<&'a PreparedChunk> for PreparedSpeech<'a> {
    fn from(chunk: &'a PreparedChunk) -> Self {
        Self {
            runs: &chunk.segments,
            spoken: &chunk.spoken,
            rewritten: chunk.rewritten,
        }
    }
}
