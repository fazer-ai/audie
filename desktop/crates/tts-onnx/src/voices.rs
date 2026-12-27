use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use audie_speech::{SpeechError, VoiceInfo};
use zip::ZipArchive;

use crate::Language;
use crate::model::Model;

/// The voice its authors rate the highest, first so that it is the one a person gets.
const BEST_IN_THE_ARCHIVE: &str = "af_heart";

/// Numbers in one style.
pub(crate) const STYLE_SIZE: usize = 256;

/// The voices of a model in its folder, without loading the model.
pub fn installed_voices(model: Model, folder: &Path) -> Result<Vec<VoiceInfo>, SpeechError> {
    Ok(Voices::open(model, folder)?.info())
}

/// The voices of a model. Each is read from the disk when it first speaks, since Kokoro-82M comes
/// with 54 of them and a person uses one or two.
pub(crate) struct Voices {
    listed: Vec<Voice>,
    /// The voices of Kokoro-82M, a zip of numpy files.
    archive: Option<ZipArchive<File>>,
    styles: HashMap<String, Styles>,
}

struct Voice {
    id: String,
    language: Language,
    /// The file of a voice that is not in the archive.
    file: Option<PathBuf>,
}

impl Voices {
    /// Lists the voices of `model` in `folder`. A model with voices of its own lists them first, and
    /// from the archive, when it is there, it takes only the voices of other languages.
    pub(crate) fn open(model: Model, folder: &Path) -> Result<Self, SpeechError> {
        let own = model.own_voices();
        let mut listed = Vec::new();
        for id in own {
            let file = folder.join(format!("{id}.voice"));
            if !file.is_file() {
                return Err(SpeechError::ModelMissing);
            }
            listed.extend(Voice::new(id, Some(file)));
        }
        let archive = match File::open(folder.join(Model::VOICE_ARCHIVE)) {
            Ok(file) => Some(ZipArchive::new(file).map_err(|error| not_read(&error))?),
            Err(_) if own.is_empty() => return Err(SpeechError::ModelMissing),
            Err(_) => None,
        };
        let from_archive = archive.iter().flat_map(ZipArchive::file_names);
        let mut others: Vec<Voice> = from_archive
            .filter_map(|name| Voice::new(name.ok()?.strip_suffix(".npy")?, None))
            .filter(|voice| listed.iter().all(|own| own.language != voice.language))
            .collect();
        others.sort_by_key(|voice| (voice.id != BEST_IN_THE_ARCHIVE, voice.id.clone()));
        listed.extend(others);
        Ok(Self {
            listed,
            archive,
            styles: HashMap::new(),
        })
    }

    pub(crate) fn info(&self) -> Vec<VoiceInfo> {
        self.listed.iter().map(Voice::info).collect()
    }

    /// The language of a voice and its styles.
    pub(crate) fn get(&mut self, id: &str) -> Result<(Language, &Styles), SpeechError> {
        let voice = self.listed.iter().find(|voice| voice.id == id);
        let voice = voice.ok_or_else(|| SpeechError::UnknownVoice {
            voice: id.to_owned(),
        })?;
        let styles = match self.styles.entry(id.to_owned()) {
            Entry::Occupied(read) => read.into_mut(),
            Entry::Vacant(empty) => empty.insert(voice.read(self.archive.as_mut())?),
        };
        Ok((voice.language, styles))
    }
}

impl Voice {
    fn new(id: &str, file: Option<PathBuf>) -> Option<Self> {
        Some(Self {
            id: id.to_owned(),
            language: Language::of_voice(id)?,
            file,
        })
    }

    fn info(&self) -> VoiceInfo {
        // `pf_dora` is shown as `Dora`.
        let mut name = self.id.chars().skip(3);
        let first = name.next().map(|letter| letter.to_ascii_uppercase());
        VoiceInfo {
            id: self.id.clone(),
            name: first.into_iter().chain(name).collect(),
            language: self.language.tag().to_owned(),
        }
    }

    fn read(&self, archive: Option<&mut ZipArchive<File>>) -> Result<Styles, SpeechError> {
        let styles = if let Some(file) = &self.file {
            let bytes = std::fs::read(file).map_err(|error| not_read(&error))?;
            Styles::parse(&bytes)
        } else {
            let archive = archive.ok_or(SpeechError::ModelMissing)?;
            let mut bytes = Vec::new();
            archive
                .by_name(&format!("{}.npy", self.id))
                .map_err(|error| not_read(&error))?
                .read_to_end(&mut bytes)
                .map_err(|error| not_read(&error))?;
            numpy_data(&bytes).and_then(Styles::parse)
        };
        styles.ok_or_else(|| not_read(&format!("{} is not a list of styles", self.id)))
    }
}

fn not_read(cause: &dyn std::fmt::Display) -> SpeechError {
    SpeechError::LoadFailed {
        detail: format!("voices: {cause}"),
    }
}

/// How a voice speaks, one style for each number of phonemes.
#[derive(Debug, PartialEq)]
pub(crate) struct Styles(Vec<f32>);

impl Styles {
    /// Reads rows of [`STYLE_SIZE`] little-endian numbers, at least one.
    fn parse(bytes: &[u8]) -> Option<Self> {
        let (numbers, []) = bytes.as_chunks::<4>() else {
            return None;
        };
        let whole = !numbers.is_empty() && numbers.len().is_multiple_of(STYLE_SIZE);
        whole.then(|| Self(numbers.iter().map(|n| f32::from_le_bytes(*n)).collect()))
    }

    /// The style for a passage of `phonemes` phonemes. The first is for one phoneme, and the last
    /// serves every longer passage.
    pub(crate) fn for_length(&self, phonemes: usize) -> &[f32] {
        let last = self.0.len() / STYLE_SIZE - 1;
        let at = phonemes.saturating_sub(1).min(last) * STYLE_SIZE;
        &self.0[at..at + STYLE_SIZE]
    }
}

/// The numbers of a numpy file (version 1) of little-endian `f32`, after its header.
fn numpy_data(bytes: &[u8]) -> Option<&[u8]> {
    let rest = bytes.strip_prefix(b"\x93NUMPY\x01\x00")?;
    let (length, rest) = rest.split_first_chunk::<2>()?;
    let (header, data) = rest.split_at_checked(usize::from(u16::from_le_bytes(*length)))?;
    header.windows(3).any(|kind| kind == b"<f4").then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    /// `rows` styles, each filled with `first` plus its position.
    fn styles(rows: usize, first: f32) -> Vec<u8> {
        (0..rows)
            .flat_map(|row| std::iter::repeat_n(first + row as f32, STYLE_SIZE))
            .flat_map(f32::to_le_bytes)
            .collect()
    }

    fn numpy(kind: &str, data: &[u8]) -> Vec<u8> {
        let header = format!("{{'descr': '{kind}', 'fortran_order': False, }}\n");
        let mut file = b"\x93NUMPY\x01\x00".to_vec();
        file.extend(u16::try_from(header.len()).unwrap().to_le_bytes());
        file.extend(header.bytes());
        file.extend(data);
        file
    }

    fn write_archive(folder: &Path, voices: &[(&str, Vec<u8>)]) {
        let file = File::create(folder.join(Model::VOICE_ARCHIVE)).unwrap();
        let mut zip = ZipWriter::new(file);
        let stored =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (id, data) in voices {
            zip.start_file(format!("{id}.npy"), stored).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
    }

    fn ids(voices: &Voices) -> Vec<String> {
        voices.info().into_iter().map(|voice| voice.id).collect()
    }

    #[test]
    fn kokoro_lists_its_archive_and_reads_a_voice_when_asked() {
        let folder = tempfile::tempdir().unwrap();
        let archive = [
            ("pf_dora", numpy("<f4", &styles(3, 10.0))),
            ("af_heart", numpy("<f4", b"cut short")),
            ("notes", Vec::new()),
        ];
        write_archive(folder.path(), &archive);
        let mut voices = Voices::open(Model::Kokoro, folder.path()).unwrap();
        assert_eq!(ids(&voices), ["af_heart", "pf_dora"]);
        let dora = &voices.info()[1];
        assert_eq!((&*dora.name, &*dora.language), ("Dora", "pt-BR"));

        let (language, dora) = voices.get("pf_dora").unwrap();
        assert_eq!(language, Language::BrazilianPortuguese);
        assert_eq!(dora.for_length(2), [11.0; STYLE_SIZE]);
        assert!(matches!(
            voices.get("af_heart").err(),
            Some(SpeechError::LoadFailed { .. })
        ));
        assert_eq!(
            voices.get("pf_ana").err(),
            Some(SpeechError::UnknownVoice {
                voice: "pf_ana".into()
            })
        );
    }

    #[test]
    fn canora_speaks_portuguese_and_borrows_the_other_languages() {
        let folder = tempfile::tempdir().unwrap();
        let open = || Voices::open(Model::Canora, folder.path());
        std::fs::write(folder.path().join("pf_beatriz.voice"), styles(2, 1.0)).unwrap();
        assert_eq!(open().err(), Some(SpeechError::ModelMissing));
        std::fs::write(folder.path().join("pm_rafael.voice"), styles(2, 5.0)).unwrap();
        assert_eq!(ids(&open().unwrap()), ["pf_beatriz", "pm_rafael"]);

        let archive = ["pf_dora", "bf_emma", "af_heart"];
        let archive = archive.map(|id| (id, numpy("<f4", &styles(1, 0.0))));
        write_archive(folder.path(), &archive);
        let mut voices = open().unwrap();
        assert_eq!(
            ids(&voices),
            ["pf_beatriz", "pm_rafael", "af_heart", "bf_emma"]
        );
        let (_, rafael) = voices.get("pm_rafael").unwrap();
        assert_eq!(rafael.for_length(1), [5.0; STYLE_SIZE]);
    }

    #[test]
    fn kokoro_without_its_voices_is_not_installed() {
        let folder = tempfile::tempdir().unwrap();
        let missing = Voices::open(Model::Kokoro, folder.path()).err();
        assert_eq!(missing, Some(SpeechError::ModelMissing));
        std::fs::write(folder.path().join(Model::VOICE_ARCHIVE), "half").unwrap();
        let broken = Voices::open(Model::Kokoro, folder.path()).err();
        assert!(matches!(broken, Some(SpeechError::LoadFailed { .. })));
    }

    #[test]
    fn each_length_has_its_style_and_the_last_serves_the_longer_ones() {
        let styles = Styles::parse(&styles(3, 0.0)).unwrap();
        for (phonemes, row) in [(0, 0.0), (1, 0.0), (2, 1.0), (3, 2.0), (500, 2.0)] {
            assert_eq!(styles.for_length(phonemes), [row; STYLE_SIZE]);
        }
    }

    #[test]
    fn bytes_that_are_not_whole_styles_are_refused() {
        for bytes in [0, 3, 1_000, STYLE_SIZE * 4 + 4] {
            assert_eq!(Styles::parse(&vec![0; bytes]), None, "{bytes}");
        }
        assert_eq!(numpy_data(&numpy("<f8", b"12345678")), None);
        assert_eq!(numpy_data(b"\x93NUMPY\x01\x00\xff\xff{}"), None);
        assert_eq!(numpy_data(&numpy("<f4", b"1234")), Some(&b"1234"[..]));
    }
}
