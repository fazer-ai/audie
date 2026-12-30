use std::fs;
use std::path::PathBuf;

use super::*;

const RATE: u32 = 16_000;

/// A plain WAV: 16 bits, or 32-bit floats.
fn wav(rate: u32, channels: u16, samples: &[f32], floats: bool) -> Vec<u8> {
    let bytes: Vec<u8> = samples
        .iter()
        .flat_map(|sample| match floats {
            true => sample.to_le_bytes().to_vec(),
            false => ((sample * 32_767.0) as i16).to_le_bytes().to_vec(),
        })
        .collect();
    let width: u16 = if floats { 4 } else { 2 };
    let mut file = b"RIFF".to_vec();
    file.extend((bytes.len() as u32 + 36).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend(if floats { 3_u16 } else { 1 }.to_le_bytes());
    file.extend(channels.to_le_bytes());
    file.extend(rate.to_le_bytes());
    file.extend((rate * u32::from(channels * width)).to_le_bytes());
    file.extend((channels * width).to_le_bytes());
    file.extend((width * 8).to_le_bytes());
    file.extend(b"data");
    file.extend((bytes.len() as u32).to_le_bytes());
    file.extend(bytes);
    file
}

struct Saved {
    _folder: tempfile::TempDir,
    path: PathBuf,
}

fn save(name: &str, bytes: &[u8]) -> Saved {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(name);
    fs::write(&path, bytes).unwrap();
    Saved {
        _folder: folder,
        path,
    }
}

fn read(bytes: &[u8]) -> Result<Vec<f32>, MediaError> {
    read_to_the_end(bytes).map(|(sound, _)| sound)
}

/// The sound, and whether some of it is missing.
fn read_to_the_end(bytes: &[u8]) -> Result<(Vec<f32>, bool), MediaError> {
    let saved = save("sound.bin", bytes);
    let mut file = MediaFile::open(&saved.path, RATE)?;
    let mut out = Vec::new();
    while file.read(&mut out)? {}
    assert!(file.progress() > 0.99);
    Ok((out, file.was_cut_short()))
}

fn code(result: Result<Vec<f32>, MediaError>) -> &'static str {
    result.unwrap_err().code()
}

#[test]
fn two_channels_at_another_rate_become_one_at_ours() {
    // Each channel holds a level, and the sum of them is what is heard.
    let samples: Vec<f32> = [0.5, 0.1].repeat(44_100);
    let sound = read(&wav(44_100, 2, &samples, false)).unwrap();
    assert_eq!(sound.len(), 16_000);
    assert!((sound[8_000] - 0.3).abs() < 0.01, "{}", sound[8_000]);
}

/// A second of a tone, which goes up through zero 440 times. The half in the middle is enough: a codec
/// adds a little noise around what it was given.
fn is_the_tone(sound: &[f32]) -> bool {
    let middle = &sound[4_000..12_000];
    let rises = middle
        .windows(2)
        .filter(|two| two[0] < 0.0 && two[1] >= 0.0);
    (218..=222).contains(&rises.count()) && (15_000..=18_000).contains(&sound.len())
}

#[test]
fn a_voice_message_and_the_sound_of_a_video_are_heard() {
    // Opus in Ogg, as WhatsApp has it, and a video whose first track is the picture.
    assert!(is_the_tone(
        &read(include_bytes!("samples/voice.ogg")).unwrap()
    ));
    assert!(is_the_tone(
        &read(include_bytes!("samples/clip.mp4")).unwrap()
    ));
}

#[test]
fn a_rate_that_changes_halfway_keeps_the_pitch() {
    // Two recordings joined, at 44,100 and 22,050: the second half would sound an octave up or down.
    let sound = read(include_bytes!("samples/joined.ogg")).unwrap();
    let rises = |part: &[f32]| {
        part.windows(2)
            .filter(|two| two[0] < 0.0 && two[1] >= 0.0)
            .count()
    };
    // A quarter of a second in each half.
    assert!((108..=112).contains(&rises(&sound[2_000..6_000])));
    assert!((108..=112).contains(&rises(&sound[11_000..15_000])));
}

#[test]
fn a_file_cut_short_gives_what_it_has_and_says_so() {
    let whole = wav(RATE, 1, &[0.25; 32_000], false);
    let (sound, is_short) = read_to_the_end(&whole[..whole.len() / 2]).unwrap();
    assert!((14_000..=16_000).contains(&sound.len()), "{}", sound.len());
    assert!(is_short);
    let (_, is_short) = read_to_the_end(&whole).unwrap();
    assert!(!is_short);
}

/// Four seconds of silence, with the count of frames that most programs write in the first one.
fn mp3() -> Vec<u8> {
    let mut frame = vec![0; 417];
    frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
    let mut count = frame.clone();
    count[36..44].copy_from_slice(b"Xing\0\0\0\x01");
    count[44..48].copy_from_slice(&153_u32.to_be_bytes());
    count.extend(frame.repeat(153));
    count
}

#[test]
fn half_an_mp3_says_so() {
    let whole = mp3();
    let (sound, is_short) = read_to_the_end(&whole).unwrap();
    assert!(sound.len() > 60_000 && !is_short, "{}", sound.len());
    let (sound, is_short) = read_to_the_end(&whole[..whole.len() / 4]).unwrap();
    assert!((14_000..=16_000).contains(&sound.len()), "{}", sound.len());
    assert!(is_short);
}

#[test]
fn a_wav_that_does_not_know_its_length_is_whole() {
    let mut piped = wav(RATE, 1, &[0.25; 16_000], false);
    piped[4..8].fill(0xFF);
    piped[40..44].fill(0xFF);
    let (sound, is_short) = read_to_the_end(&piped).unwrap();
    assert!(sound.len() > 14_000 && !is_short, "{}", sound.len());
}

#[test]
fn damage_in_the_middle_loses_only_that_piece() {
    // A frame that ends too soon, and one that asks for what the decoder does not have.
    for (at, byte) in [(3_036, 0xFF), (2_012, 0x5A)] {
        let mut video = include_bytes!("samples/clip.mp4").to_vec();
        video[at..at + 8].fill(byte);
        let sound = read(&video).unwrap();
        assert!((14_000..=18_000).contains(&sound.len()), "{}", sound.len());
    }
}

#[test]
fn what_is_not_a_number_is_silence() {
    let sound = read(&wav(RATE, 1, &[f32::NAN, f32::INFINITY, 0.5], true)).unwrap();
    assert_eq!(sound, [0.0, 0.0, 0.5]);
}

#[test]
fn what_is_not_sound_says_so() {
    assert_eq!(code(read(b"")), "file_unsupported");
    let text = "uma ata de reunião, com o nome errado\n".repeat(200);
    assert_eq!(code(read(text.as_bytes())), "file_unsupported");
    assert_eq!(code(read(&wav(RATE, 1, &[], false))), "file_no_sound");
    // Its sound was past the cut.
    let video = include_bytes!("samples/clip.mp4");
    assert_eq!(code(read(&video[..2_000])), "file_unreadable");
}

#[test]
fn a_folder_and_a_file_that_is_gone_are_told_apart() {
    let folder = tempfile::tempdir().unwrap();
    let open = |path| MediaFile::open(path, RATE).err().unwrap().code();
    assert_eq!(open(folder.path()), "file_unsupported");
    assert_eq!(open(&folder.path().join("gone.mp3")), "file_unreadable");
}
