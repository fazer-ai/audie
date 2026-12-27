//! The one place that chooses between streaming, cutting at pauses and a single run.

/// What a model can do that decides how its audio is decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelTraits {
    /// Decodes audio as it is recorded.
    pub streaming: bool,
    /// Keeps its accuracy in one run over audio longer than its native window.
    pub long_form: bool,
}

/// How a recording is decoded while it is still going.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveDecode {
    /// The model takes the audio as it arrives.
    Stream,
    /// A [`Chunker`](crate::chunking::Chunker) cuts it and each chunk is decoded when ready.
    Chunked,
    /// Nothing happens until it stops. Then it is decoded as a clip.
    AfterStop,
}

/// How a finished clip is decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipDecode {
    /// Cut at pauses, one chunk after the other.
    Chunked,
    /// One run.
    Whole,
}

impl ModelTraits {
    /// How to decode a recording in progress. `cut_long_audio` is the person's choice.
    #[must_use]
    pub fn live_decode(self, cut_long_audio: bool) -> LiveDecode {
        if self.streaming {
            LiveDecode::Stream
        } else if cut_long_audio && !self.long_form {
            LiveDecode::Chunked
        } else {
            LiveDecode::AfterStop
        }
    }

    /// How to decode a clip. A streaming model handles long audio itself, so it takes it whole.
    #[must_use]
    pub fn clip_decode(self, cut_long_audio: bool) -> ClipDecode {
        if cut_long_audio && !self.long_form && !self.streaming {
            ClipDecode::Chunked
        } else {
            ClipDecode::Whole
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(streaming: bool, long_form: bool, cut: bool) -> (LiveDecode, ClipDecode) {
        let model = ModelTraits {
            streaming,
            long_form,
        };
        (model.live_decode(cut), model.clip_decode(cut))
    }

    #[test]
    fn only_a_batch_model_without_long_form_is_cut() {
        let cut = (LiveDecode::Chunked, ClipDecode::Chunked);
        let whole = (LiveDecode::AfterStop, ClipDecode::Whole);
        assert_eq!(decode(false, false, true), cut);
        assert_eq!(decode(false, false, false), whole);
        assert_eq!(decode(false, true, true), whole);
    }

    #[test]
    fn a_streaming_model_streams_whatever_else_it_does() {
        for (long_form, cut) in [(false, false), (false, true), (true, false), (true, true)] {
            assert_eq!(
                decode(true, long_form, cut),
                (LiveDecode::Stream, ClipDecode::Whole)
            );
        }
    }
}
