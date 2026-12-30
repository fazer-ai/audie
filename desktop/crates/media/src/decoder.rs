//! From the packets of a file to one channel of sound.

use std::io::ErrorKind;

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

use crate::MediaError;
use crate::counted::Counted;

pub(crate) struct Decoder {
    format: Box<dyn FormatReader>,
    track: Track,
    interleaved: Vec<f32>,
    has_given_sound: bool,
}

struct Track {
    id: u32,
    decoder: Box<dyn AudioDecoder>,
}

impl Decoder {
    pub(crate) fn open(file: Counted) -> Result<Self, MediaError> {
        let stream = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
        let format = symphonia::default::get_probe()
            .probe(
                &Hint::new(),
                stream,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(failed)?;
        Ok(Self {
            track: Track::of(format.as_ref())?,
            format,
            interleaved: Vec::new(),
            has_given_sound: false,
        })
    }

    /// Whether any packet could be decoded so far.
    pub(crate) fn has_given_sound(&self) -> bool {
        self.has_given_sound
    }

    /// Adds the next packet to `mono` and answers with its rate. None at the end.
    pub(crate) fn read(&mut self, mono: &mut Vec<f32>) -> Result<Option<u32>, MediaError> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => return Ok(None),
                // Another recording starts in the same file, as in a radio stream that was saved.
                Err(Error::ResetRequired) => {
                    self.track = Track::of(self.format.as_ref())?;
                    continue;
                }
                Err(Error::IoError(error)) if error.kind() != ErrorKind::UnexpectedEof => {
                    return Err(error.into());
                }
                // Cut short, or damaged from here on.
                Err(error) => {
                    tracing::warn!(%error, "a file ended before its end");
                    return Ok(None);
                }
            };
            if packet.track_id != self.track.id {
                continue;
            }
            let sound = match self.track.decoder.decode(&packet) {
                Ok(sound) => sound,
                Err(error @ Error::Unsupported(_)) if !self.has_given_sound => {
                    return Err(failed(error));
                }
                // One bad packet is a click, not the end of the file. What is damaged can also look like
                // something the decoder does not have.
                Err(_) => continue,
            };
            let (rate, channels) = (sound.spec().rate(), sound.spec().channels().count());
            if sound.frames() == 0 || channels == 0 || rate == 0 {
                continue;
            }
            self.interleaved.resize(sound.samples_interleaved(), 0.0);
            sound.copy_to_slice_interleaved(&mut self.interleaved);
            let frames = self.interleaved.chunks_exact(channels);
            // A file of floats can hold what is not a number, and the model would take it in.
            mono.extend(frames.map(|frame| {
                let level = frame.iter().sum::<f32>() / channels as f32;
                if level.is_finite() { level } else { 0.0 }
            }));
            self.has_given_sound = true;
            return Ok(Some(rate));
        }
    }
}

impl Track {
    fn of(format: &dyn FormatReader) -> Result<Self, MediaError> {
        let track = format
            .default_track(TrackType::Audio)
            .ok_or(MediaError::NoSound)?;
        let codec = track
            .codec_params
            .as_ref()
            .and_then(|codec| codec.audio())
            .ok_or(MediaError::Unsupported)?;
        let decoder = codecs()
            .make_audio_decoder(codec, &AudioDecoderOptions::default())
            .map_err(failed)?;
        Ok(Self {
            id: track.id,
            decoder,
        })
    }
}

fn codecs() -> CodecRegistry {
    let mut codecs = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut codecs);
    codecs.register_audio_decoder::<symphonia_adapter_libopus::OpusDecoder>();
    codecs
}

fn failed(error: Error) -> MediaError {
    match error {
        Error::IoError(error) if error.kind() != ErrorKind::UnexpectedEof => error.into(),
        error => {
            tracing::warn!(%error, "a file could not be decoded");
            MediaError::Unsupported
        }
    }
}
