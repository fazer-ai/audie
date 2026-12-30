use crate::sound::SoundWriter;
use crate::{AudioFile, History, HistoryError};

/// The sound of an entry that is not there yet, written as it comes. Dropped before an entry takes it,
/// it leaves nothing.
pub struct SoundDraft {
    // First, so the file is closed before it is deleted: Windows asks for it.
    writer: SoundWriter,
    file: AudioFile,
}

impl SoundDraft {
    /// One channel at `rate`.
    pub fn start(history: &History, rate: u32) -> Result<Self, HistoryError> {
        let file = history.new_audio_file()?;
        let writer = SoundWriter::create(file.path(), rate)?;
        Ok(Self { writer, file })
    }

    pub fn push(&mut self, pcm: &[f32]) -> Result<(), HistoryError> {
        Ok(self.writer.push(pcm)?)
    }

    /// For [`NewDictation::audio`](crate::NewDictation::audio).
    pub fn finish(self) -> Result<AudioFile, HistoryError> {
        self.writer.finish()?;
        Ok(self.file)
    }
}
