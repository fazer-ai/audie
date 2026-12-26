//! The sound of an entry: WAV with IMA ADPCM in it, four bits a sample. That is a quarter of plain
//! WAV with no codec to link, and the players of the three systems open it.
//!
//! What came from the old app is plain 16-bit WAV, and is read too.

use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// A block starts over by itself, so playing from the middle reads nothing before it.
const BLOCK: usize = 512;
const BLOCK_HEADER: usize = 4;
/// The first sample of a block is in its header.
const BLOCK_SAMPLES: usize = (BLOCK - BLOCK_HEADER) * 2 + 1;

const PCM: u16 = 1;
const IMA_ADPCM: u16 = 0x11;

/// How many plain samples are read at a time.
const PIECE: usize = 1024;

const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];
const STEP_CHANGE: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

#[derive(Clone, Copy, Default)]
struct Adpcm {
    last: i32,
    /// Into [`STEPS`].
    step: usize,
}

impl Adpcm {
    fn encode(&mut self, sample: i16) -> u8 {
        let mut left = i32::from(sample) - self.last;
        let mut code = 0;
        if left < 0 {
            code = 8;
            left = -left;
        }
        let mut step = STEPS[self.step];
        for bit in [4, 2, 1] {
            if left >= step {
                code |= bit;
                left -= step;
            }
            step >>= 1;
        }
        // As the reader will, so that errors do not add up.
        self.decode(code);
        code
    }

    fn decode(&mut self, code: u8) -> i16 {
        let step = STEPS[self.step];
        let mut change = step >> 3;
        for (bit, part) in [(4, step), (2, step >> 1), (1, step >> 2)] {
            if code & bit != 0 {
                change += part;
            }
        }
        if code & 8 != 0 {
            change = -change;
        }
        self.last = (self.last + change).clamp(i32::from(i16::MIN), i32::from(i16::MAX));
        let step = self.step as i32 + STEP_CHANGE[usize::from(code & 7)];
        self.step = step.clamp(0, STEPS.len() as i32 - 1) as usize;
        self.last as i16
    }
}

/// Writes a sound file. Without [`finish`](Self::finish) it is not a valid one.
pub(crate) struct SoundWriter {
    file: BufWriter<File>,
    rate: u32,
    codec: Adpcm,
    /// Short of a whole block.
    waiting: Vec<i16>,
    samples: u64,
    blocks: u64,
}

impl SoundWriter {
    pub(crate) fn create(path: &Path, rate: u32) -> io::Result<Self> {
        let mut writer = Self {
            file: BufWriter::new(File::create(path)?),
            rate,
            codec: Adpcm::default(),
            waiting: Vec::with_capacity(BLOCK_SAMPLES),
            samples: 0,
            blocks: 0,
        };
        writer.write_header()?;
        Ok(writer)
    }

    pub(crate) fn push(&mut self, pcm: &[f32]) -> io::Result<()> {
        self.samples += pcm.len() as u64;
        for sample in pcm {
            let sample = sample.clamp(-1.0, 1.0) * f32::from(i16::MAX);
            self.waiting.push(sample.round() as i16);
            if self.waiting.len() == BLOCK_SAMPLES {
                self.write_block()?;
            }
        }
        Ok(())
    }

    /// Returns how many samples the file has.
    pub(crate) fn finish(mut self) -> io::Result<u64> {
        if !self.waiting.is_empty() {
            self.waiting.resize(BLOCK_SAMPLES, 0);
            self.write_block()?;
        }
        self.file.seek(SeekFrom::Start(0))?;
        self.write_header()?;
        self.file.flush()?;
        Ok(self.samples)
    }

    fn write_block(&mut self) -> io::Result<()> {
        let first = self.waiting[0];
        self.codec.last = i32::from(first);
        let mut block = Vec::with_capacity(BLOCK);
        block.extend(first.to_le_bytes());
        block.extend([self.codec.step as u8, 0]);
        for &[first, second] in self.waiting[1..].as_chunks().0 {
            let low = self.codec.encode(first);
            block.push(low | self.codec.encode(second) << 4);
        }
        self.waiting.clear();
        self.blocks += 1;
        self.file.write_all(&block)
    }

    fn write_header(&mut self) -> io::Result<()> {
        let small = |size: u64| u32::try_from(size).unwrap_or(u32::MAX);
        let data = self.blocks * BLOCK as u64;
        let bytes_a_second = u64::from(self.rate) * BLOCK as u64 / BLOCK_SAMPLES as u64;
        let mut header = Vec::with_capacity(60);
        header.extend(b"RIFF");
        header.extend(small(data + 52).to_le_bytes());
        header.extend(b"WAVEfmt ");
        header.extend(20_u32.to_le_bytes());
        header.extend(IMA_ADPCM.to_le_bytes());
        header.extend(1_u16.to_le_bytes());
        header.extend(self.rate.to_le_bytes());
        header.extend(small(bytes_a_second).to_le_bytes());
        header.extend((BLOCK as u16).to_le_bytes());
        header.extend(4_u16.to_le_bytes());
        header.extend(2_u16.to_le_bytes());
        header.extend((BLOCK_SAMPLES as u16).to_le_bytes());
        header.extend(b"fact");
        header.extend(4_u32.to_le_bytes());
        header.extend(small(self.samples).to_le_bytes());
        header.extend(b"data");
        header.extend(small(data).to_le_bytes());
        self.file.write_all(&header)
    }
}

/// Reads a sound file, a piece at a time.
pub struct SoundFile {
    file: File,
    kind: Kind,
    rate: u32,
    /// Where the samples start in the file.
    data: u64,
    samples: u64,
    next: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    Adpcm,
}

impl SoundFile {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let end = file.metadata()?.len();
        let mut riff = [0; 12];
        file.read_exact(&mut riff)?;
        if !riff.starts_with(b"RIFF") || !riff.ends_with(b"WAVE") {
            return Err(unknown());
        }
        let mut format = None;
        let mut counted = None;
        loop {
            let mut head = [0; 8];
            file.read_exact(&mut head)?;
            let size = u64::from(u32_at(&head, 4));
            let start = file.stream_position()?;
            match &head[..4] {
                b"fmt " => {
                    let mut fields = [0; 16];
                    file.read_exact(&mut fields)?;
                    format = Some(read_format(&fields)?);
                }
                b"fact" => {
                    let mut count = [0; 4];
                    file.read_exact(&mut count)?;
                    counted = Some(u64::from(u32::from_le_bytes(count)));
                }
                b"data" => {
                    let (kind, rate) = format.ok_or_else(unknown)?;
                    let bytes = size.min(end.saturating_sub(start));
                    let there = match kind {
                        Kind::Plain => bytes / 2,
                        Kind::Adpcm => bytes / BLOCK as u64 * BLOCK_SAMPLES as u64,
                    };
                    return Ok(Self {
                        file,
                        kind,
                        rate,
                        data: start,
                        samples: counted.map_or(there, |count| count.min(there)),
                        next: 0,
                    });
                }
                _ => {}
            }
            // A chunk of odd size has a byte after it.
            file.seek(SeekFrom::Start(start + size + size % 2))?;
        }
    }

    #[must_use]
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// How many samples it has.
    #[must_use]
    pub fn samples(&self) -> u64 {
        self.samples
    }

    /// The next [`read`](Self::read) starts at this sample.
    pub fn seek(&mut self, sample: u64) {
        self.next = sample.min(self.samples);
    }

    /// Puts the next piece in `pcm`, over what was there. False at the end.
    pub fn read(&mut self, pcm: &mut Vec<f32>) -> io::Result<bool> {
        pcm.clear();
        let left = usize::try_from(self.samples - self.next).unwrap_or(usize::MAX);
        if left == 0 {
            return Ok(false);
        }
        match self.kind {
            Kind::Plain => {
                let mut bytes = vec![0; left.min(PIECE) * 2];
                self.read_at(self.next * 2, &mut bytes)?;
                let samples = bytes.as_chunks().0.iter();
                pcm.extend(samples.map(|sample| level(i16::from_le_bytes(*sample))));
            }
            Kind::Adpcm => {
                let whole = BLOCK_SAMPLES as u64;
                let mut block = [0; BLOCK];
                self.read_at(self.next / whole * BLOCK as u64, &mut block)?;
                let skipped = (self.next % whole) as usize;
                pcm.extend(decode_block(&block).skip(skipped).take(left).map(level));
            }
        }
        self.next += pcm.len() as u64;
        Ok(true)
    }

    fn read_at(&mut self, at: u64, bytes: &mut [u8]) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(self.data + at))?;
        self.file.read_exact(bytes)
    }
}

fn decode_block(block: &[u8; BLOCK]) -> impl Iterator<Item = i16> {
    let first = i16_at(block, 0);
    let mut codec = Adpcm {
        last: i32::from(first),
        step: usize::from(block[2]).min(STEPS.len() - 1),
    };
    let codes = block[BLOCK_HEADER..].iter().flat_map(|b| [b & 15, b >> 4]);
    std::iter::once(first).chain(codes.map(move |code| codec.decode(code)))
}

/// Only what this app and the old one write.
fn read_format(fields: &[u8; 16]) -> io::Result<(Kind, u32)> {
    let field = |at| i16_at(fields, at) as u16;
    let kind = match (field(0), field(2), field(12), field(14)) {
        (PCM, 1, 2, 16) => Kind::Plain,
        (IMA_ADPCM, 1, block, 4) if usize::from(block) == BLOCK => Kind::Adpcm,
        _ => return Err(unknown()),
    };
    match u32_at(fields, 4) {
        0 => Err(unknown()),
        rate => Ok((kind, rate)),
    }
}

fn unknown() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "not a sound file of the history",
    )
}

fn level(sample: i16) -> f32 {
    f32::from(sample) / f32::from(i16::MAX)
}

fn i16_at(bytes: &[u8], at: usize) -> i16 {
    i16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 24_000;

    /// Something with the slopes and the pauses of speech.
    fn voice(samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|at| {
                let time = at as f32 / RATE as f32;
                let loud = (time * 9.0).sin().max(0.0) * 0.6;
                let tone = |hz: f32| (time * hz * std::f32::consts::TAU).sin();
                loud * (tone(140.0) * 0.6 + tone(900.0) * 0.3 + tone(2_600.0) * 0.1)
            })
            .collect()
    }

    fn written(pcm: &[f32], piece: usize) -> (tempfile::TempDir, std::path::PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("sound.wav");
        let mut writer = SoundWriter::create(&path, RATE).unwrap();
        for piece in pcm.chunks(piece) {
            writer.push(piece).unwrap();
        }
        assert_eq!(writer.finish().unwrap(), pcm.len() as u64);
        (folder, path)
    }

    fn rest(sound: &mut SoundFile) -> Vec<f32> {
        let (mut all, mut piece) = (Vec::new(), Vec::new());
        while sound.read(&mut piece).unwrap() {
            all.extend_from_slice(&piece);
        }
        all
    }

    #[test]
    fn speech_comes_back_as_long_as_it_was_and_far_louder_than_what_was_lost() {
        let pcm = voice(50_000);
        let (_folder, path) = written(&pcm, 777);
        let mut sound = SoundFile::open(&path).unwrap();
        assert_eq!((sound.rate(), sound.samples()), (RATE, 50_000));
        let back = rest(&mut sound);
        assert_eq!(back.len(), pcm.len());
        let power = |all: &mut dyn Iterator<Item = f32>| all.map(|s| s * s).sum::<f32>();
        let lost = power(&mut pcm.iter().zip(&back).map(|(a, b)| a - b));
        let decibels = 10.0 * (power(&mut pcm.iter().copied()) / lost).log10();
        assert!(decibels > 25.0, "{decibels} dB");
    }

    #[test]
    fn a_minute_takes_less_than_three_quarters_of_a_megabyte() {
        let (_folder, path) = written(&voice(RATE as usize * 60), 24_000);
        let size = path.metadata().unwrap().len();
        assert!((700_000..750_000).contains(&size), "{size}");
    }

    #[test]
    fn reading_from_the_middle_is_the_same_as_getting_there() {
        let (_folder, path) = written(&voice(5_000), 5_000);
        let mut sound = SoundFile::open(&path).unwrap();
        let whole = rest(&mut sound);
        for from in [0, 1, 1_016, 1_017, 3_333, 4_999, 5_000, 9_999] {
            sound.seek(from);
            let from = usize::try_from(from).unwrap().min(whole.len());
            assert_eq!(rest(&mut sound), whole[from..], "{from}");
        }
    }

    #[test]
    fn a_click_as_loud_as_it_gets_does_not_break_the_codec() {
        let pcm: Vec<f32> = (0..4_000).map(|at| [2.0, -2.0][at / 40 % 2]).collect();
        let (_folder, path) = written(&pcm, 100);
        let back = rest(&mut SoundFile::open(&path).unwrap());
        assert!(back.iter().all(|sample| sample.abs() <= 1.001));
        assert!(back[3_999] < -0.9);
    }

    /// As hound, which the old app wrote with, makes it.
    fn old_file(channels: u16, samples: &[i16]) -> Vec<u8> {
        let size = samples.len() as u32 * 2;
        let mut bytes = b"RIFF".to_vec();
        bytes.extend((size + 36).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16_u32.to_le_bytes());
        for field in [PCM, channels] {
            bytes.extend(field.to_le_bytes());
        }
        bytes.extend(22_050_u32.to_le_bytes());
        bytes.extend(44_100_u32.to_le_bytes());
        bytes.extend(2_u16.to_le_bytes());
        bytes.extend(16_u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(size.to_le_bytes());
        bytes.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
        bytes
    }

    #[test]
    fn a_file_of_the_old_app_plays() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("old.wav");
        std::fs::write(&path, old_file(1, &[0, i16::MAX, -i16::MAX])).unwrap();
        let mut sound = SoundFile::open(&path).unwrap();
        assert_eq!(sound.rate(), 22_050);
        assert_eq!(rest(&mut sound), [0.0, 1.0, -1.0]);
        sound.seek(2);
        assert_eq!(rest(&mut sound), [-1.0]);
    }

    #[test]
    fn what_is_not_a_sound_file_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("other.wav");
        let cut = old_file(1, &[1; 8])[..30].to_vec();
        for bytes in [
            Vec::new(),
            b"not a sound".repeat(9),
            cut,
            old_file(2, &[1; 8]),
        ] {
            std::fs::write(&path, bytes).unwrap();
            assert!(SoundFile::open(&path).is_err());
        }
    }
}
