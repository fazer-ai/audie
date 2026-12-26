use audie_speech::{
    Cancel, Runs, SpeechError, Synthesizer, SynthesizerInfo, TtsRequest, TtsSink, WordTiming,
};

use crate::delivery::deliver;
use crate::speed::rate;
use crate::system;
use crate::voices::installed_voices;

/// Reads with the voices installed on the Mac.
///
/// It speaks the language of the voice: [`TtsRequest::language`] changes nothing. The first read with
/// a voice takes longer, while the system loads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct AppleVoices;

impl Synthesizer for AppleVoices {
    /// Asks the system for its voices on every call (see [`installed_voices`]).
    fn info(&self) -> SynthesizerInfo {
        SynthesizerInfo {
            voices: installed_voices().into_iter().map(Into::into).collect(),
            word_timing: if system::gives_markers() {
                WordTiming::WithAudio
            } else {
                WordTiming::None
            },
            runs: Runs::OnDevice,
        }
    }

    fn synthesize(
        &mut self,
        request: &TtsRequest,
        sink: &mut dyn TtsSink,
        cancel: &Cancel,
    ) -> Result<(), SpeechError> {
        let text = request.text.expose();
        let rate = rate(&request.voice, request.speed);
        let reading = system::Reading::start(text, &request.voice, rate)?;
        deliver(|limit| reading.next(limit), text, sink, cancel)
    }
}
