use crate::phonemes::Style;

/// The models this crate speaks with. Both are the same network with other weights, and each has
/// its files in a folder of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    /// Kokoro-82M v1.0 in half precision, nine languages: `kokoro-v1.0.fp16.onnx` and
    /// `voices-v1.0.bin`.
    Kokoro,
    /// Canora Portuguese, tuned from Kokoro-82M: `model.onnx`, `pf_beatriz.voice` and
    /// `pm_rafael.voice`. With `voices-v1.0.bin` next to them it also speaks the other languages, in
    /// the voices of Kokoro.
    Canora,
}

impl Model {
    pub(crate) const VOICE_ARCHIVE: &str = "voices-v1.0.bin";

    pub(crate) fn network_file(self) -> &'static str {
        match self {
            Self::Kokoro => "kokoro-v1.0.fp16.onnx",
            Self::Canora => "model.onnx",
        }
    }

    /// The voices that are files of their own.
    pub(crate) fn own_voices(self) -> &'static [&'static str] {
        match self {
            Self::Kokoro => &[],
            Self::Canora => &["pf_beatriz", "pm_rafael"],
        }
    }

    pub(crate) fn style(self) -> Style {
        match self {
            Self::Kokoro => Style::Plain,
            Self::Canora => Style::Tied,
        }
    }
}
