use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use ndarray::Array2;
use ort::environment::Environment;
use ort::inputs;
use ort::session::builder::{AutoDevicePolicy, GraphOptimizationLevel, SessionBuilder};
use ort::session::Session;
use ort::value::TensorRef;

use super::phonemizer::{
    phonemize_with_style, phonemize_with_words, voice_lang, EspeakConfig, PhonemeStyle,
    PhonemizedText,
};
use super::voices::VoiceStore;

/// Maximum number of phoneme tokens per chunk (before padding).
pub const MAX_PHONEME_LEN: usize = 510;

/// Style vector dimension for Kokoro.
pub const STYLE_DIM: usize = 256;

/// Output sample rate from the Kokoro model.
pub const SAMPLE_RATE: u32 = 24000;

/// Crossfade (in samples) used when concatenating chunk audio.
const CHUNK_CROSSFADE_SAMPLES: usize = 240; // 10ms @ 24kHz

/// Samples one unit of the model's durations output stands for, at
/// [`SAMPLE_RATE`].
pub const SAMPLES_PER_FRAME: u64 = 600;

/// How far (as a fraction of the audio) the durations may add up away from
/// the audio's length before the times are scaled to it.
const DURATION_TOLERANCE: f64 = 0.02;

/// A word of the synthesized text and where it sounds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordSamples {
    /// Bytes in the synthesized text.
    pub text: std::ops::Range<usize>,
    /// Samples at [`SAMPLE_RATE`] from the first sample of the audio.
    pub start: u64,
    pub end: u64,
}

#[derive(thiserror::Error, Debug)]
pub enum KokoroError {
    #[error("ONNX runtime error: {0}")]
    Ort(#[from] ort::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Array shape error: {0}")]
    Shape(#[from] ndarray::ShapeError),
    #[error(
        "espeak-ng not found. Install: Linux: `sudo apt-get install espeak-ng`, \
         macOS: `brew install espeak-ng`, Windows: https://espeak-ng.org/download"
    )]
    EspeakNotFound,
    #[error("Phonemization failed: {0}")]
    PhonemizerFailed(String),
    #[error("Voice '{0}' not found. Call list_voices() to see available voices.")]
    VoiceNotFound(String),
    #[error("Model not loaded. Call load_model() first.")]
    ModelNotLoaded,
    #[error("Invalid config.json: {0}")]
    Config(String),
    #[error("Failed to parse voice file: {0}")]
    VoiceParse(String),
    #[error(
        "Invalid speed {0}: it must be a finite number from {min} to {max}",
        min = wsola::MIN_TEMPO,
        max = wsola::MAX_TEMPO
    )]
    InvalidSpeed(f32),
    #[error("Time stretch failed: {0}")]
    TimeStretch(#[from] wsola::Error),
}

// Session builder methods return their builder inside the error, for
// recovery.
impl From<ort::Error<SessionBuilder>> for KokoroError {
    fn from(err: ort::Error<SessionBuilder>) -> Self {
        Self::Ort(err.into())
    }
}

/// Internal Kokoro ONNX model state.
pub struct KokoroModel {
    session: Session,
    voice_store: VoiceStore,
    vocab: HashMap<char, i64>,
    /// Detected input name: "input_ids" or "tokens"
    tokens_input_name: String,
    /// True if the speed input expects int32, false for float32
    speed_is_int32: bool,
    /// How espeak-ng's IPA becomes this model's phonemes.
    phoneme_style: PhonemeStyle,
    /// The `.onnx` file the session was built from.
    onnx_path: std::path::PathBuf,
    /// Which outputs hold the waveform and the durations.
    outputs: OutputLayout,
}

impl KokoroModel {
    /// Load the Kokoro model from a directory.
    ///
    /// The directory must contain:
    /// - An `.onnx` file (see [`find_onnx_file`] for which one is used)
    /// - A `voices-v1.0.bin` voice archive
    /// - Optionally a `config.json` for vocabulary (falls back to hardcoded)
    pub fn load(
        model_dir: &Path,
        num_threads: Option<usize>,
        optimized_cache_dir: Option<&Path>,
        phoneme_style: PhonemeStyle,
    ) -> Result<Self, KokoroError> {
        // The preferred file first. One that fails to load (a newer model
        // ONNX Runtime cannot build, or a disk too full for its graph
        // cache) gives way to the next one there, so an install that still
        // has the model it migrates from keeps reading.
        let (onnx_path, session) = first_that_loads(find_onnx_files(model_dir)?, |path| {
            log::info!("Loading Kokoro model from {}", path.display());
            init_session(path, num_threads, optimized_cache_dir)
        })
        .map_err(|e| match e {
            Some(e) => e,
            None => KokoroError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("No .onnx file found in {}", model_dir.display()),
            )),
        })?;

        // Detect input names at load time
        let tokens_input_name = detect_tokens_input(&session);
        let speed_is_int32 = detect_speed_type(&session);

        let output_names: Vec<&str> = session.outputs().iter().map(|o| o.name()).collect();
        let outputs = output_layout(&output_names);
        log::info!(
            "Detected: tokens_input='{}', speed_is_int32={}, outputs={:?}",
            tokens_input_name,
            speed_is_int32,
            outputs
        );

        // Load voices: models on Kokoro's own pipeline bring raw
        // `<voice>.voice` files next to the archive; plain Kokoro-82M reads
        // only its archive, as it always did.
        let voice_store = match phoneme_style {
            PhonemeStyle::Tied => VoiceStore::load_dir(model_dir)?,
            PhonemeStyle::Plain => VoiceStore::load_archive_dir(model_dir)?,
        };

        // Load vocabulary
        let config_path = model_dir.join("config.json");
        let vocab = if config_path.exists() {
            log::info!("Loading vocab from config.json");
            super::vocab::load_vocab(&config_path)?
        } else {
            log::warn!("config.json not found, using hardcoded vocab");
            super::vocab::hardcoded_vocab()
        };

        Ok(Self {
            session,
            voice_store,
            vocab,
            tokens_input_name,
            speed_is_int32,
            phoneme_style,
            onnx_path,
            outputs,
        })
    }

    /// Whether the model reports how long each phoneme lasts (the
    /// `duration` output of Kokoro-82M v1.0, `durations` of Canora), which
    /// gives the time of each word.
    pub fn has_durations(&self) -> bool {
        self.outputs.durations.is_some()
    }

    /// The `.onnx` file this model was loaded from.
    pub fn onnx_path(&self) -> &Path {
        &self.onnx_path
    }

    /// Synthesize audio from text using the given voice and speed. The text
    /// is phonemized in `lang` (an espeak-ng code) when given, else in the
    /// language of the voice.
    pub fn synthesize_text(
        &mut self,
        text: &str,
        voice_name: &str,
        speed: f32,
        espeak: &EspeakConfig,
        lang: Option<&str>,
    ) -> Result<Vec<f32>, KokoroError> {
        let lang = lang.unwrap_or_else(|| voice_lang(voice_name));
        let ids = phonemize_with_style(text, lang, &self.vocab, espeak, self.phoneme_style)?;
        if ids.is_empty() {
            log::warn!("No phoneme tokens produced for text: {text:?}");
        }
        Ok(self.render(&ids, voice_name, speed)?.audio)
    }

    /// [`Self::synthesize_text`] with the time of each word, from the
    /// model's durations. Without them (an older model file), no words.
    pub fn synthesize_text_timed(
        &mut self,
        text: &str,
        voice_name: &str,
        speed: f32,
        espeak: &EspeakConfig,
        lang: Option<&str>,
    ) -> Result<(Vec<f32>, Vec<WordSamples>), KokoroError> {
        let lang = lang.unwrap_or_else(|| voice_lang(voice_name));
        let phonemized = phonemize_with_words(text, lang, &self.vocab, espeak, self.phoneme_style)?;
        if phonemized.ids.is_empty() {
            log::warn!("No phoneme tokens produced for text: {text:?}");
        }
        let rendered = self.render(&phonemized.ids, voice_name, speed)?;
        let words = rendered
            .token_spans
            .as_deref()
            .map(|spans| word_samples(&phonemized, spans))
            .unwrap_or_default();
        Ok((rendered.audio, words))
    }

    fn render(
        &mut self,
        ids: &[i64],
        voice_name: &str,
        speed: f32,
    ) -> Result<Rendered, KokoroError> {
        let Self {
            session,
            voice_store,
            tokens_input_name,
            speed_is_int32,
            outputs,
            ..
        } = self;
        render_ids(ids, voice_store, voice_name, |tokens, style| {
            run_chunk(
                session,
                tokens_input_name,
                *speed_is_int32,
                outputs,
                tokens,
                style,
                speed,
            )
        })
    }

    /// Whether a style named `voice` is loaded (listed or borrowed).
    pub fn has_voice(&self, voice: &str) -> bool {
        self.voice_store.contains(voice)
    }

    /// List all available voice names.
    pub fn list_voices(&self) -> Vec<&str> {
        self.voice_store.list_voices()
    }
}

/// Model files [`find_onnx_file`] prefers, best first: Kokoro-82M v1.0 in
/// half precision (with the `duration` output), the 8-bit export it
/// replaces, and the name a Hugging Face export uses.
pub const PREFERRED_ONNX_FILES: [&str; 3] = [
    "kokoro-v1.0.fp16.onnx",
    "kokoro-quant-convinteger.onnx",
    "model.onnx",
];

/// Suffix of the optimized graph cached next to a model.
const GRAPH_CACHE_SUFFIX: &str = "-optimized.onnx";
/// Suffix of the stamp that ties a cached graph to its source file.
const GRAPH_STAMP_SUFFIX: &str = "-optimized.stamp";

/// Find the ONNX model file in the given directory: the first of
/// [`PREFERRED_ONNX_FILES`] there, else the first other `.onnx` file by name
/// that is not a cached graph.
pub fn find_onnx_file(model_dir: &Path) -> Result<std::path::PathBuf, KokoroError> {
    find_onnx_files(model_dir)?
        .into_iter()
        .next()
        .ok_or_else(|| {
            KokoroError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("No .onnx file found in {}", model_dir.display()),
            ))
        })
}

/// The model files in `model_dir`, in the order a load tries them: those of
/// [`PREFERRED_ONNX_FILES`] there, best first, then any other `.onnx` file
/// by name that is not a cached graph.
pub fn find_onnx_files(model_dir: &Path) -> Result<Vec<std::path::PathBuf>, KokoroError> {
    let mut files: Vec<std::path::PathBuf> = PREFERRED_ONNX_FILES
        .iter()
        .map(|name| model_dir.join(name))
        .filter(|path| path.is_file())
        .collect();
    let mut others: Vec<std::path::PathBuf> = std::fs::read_dir(model_dir)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            path.extension().and_then(|e| e.to_str()) == Some("onnx")
                && !name.ends_with(GRAPH_CACHE_SUFFIX)
                && !PREFERRED_ONNX_FILES.contains(&name)
                && path.is_file()
        })
        .collect();
    others.sort();
    files.extend(others);
    Ok(files)
}

/// The first of `candidates` that `load` accepts, with what it built. When
/// none does: the error of the first (the preferred file's), or `None` with
/// no candidate at all.
fn first_that_loads<T>(
    candidates: Vec<std::path::PathBuf>,
    mut load: impl FnMut(&Path) -> Result<T, KokoroError>,
) -> Result<(std::path::PathBuf, T), Option<KokoroError>> {
    let mut first_error = None;
    for path in candidates {
        match load(&path) {
            Ok(built) => return Ok((path, built)),
            Err(e) => {
                log::warn!("Could not load {}: {e}", path.display());
                first_error.get_or_insert(e);
            }
        }
    }
    Err(first_error)
}

/// Where the optimized graph of `onnx_path` is cached in `cache_dir`, and
/// the stamp its source must match.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct GraphCache {
    /// `<model name without .onnx>-optimized.onnx`.
    pub graph: std::path::PathBuf,
    /// `<model name without .onnx>-optimized.stamp`, holding [`Self::source`].
    pub stamp: std::path::PathBuf,
    /// Size and modification time of the source model.
    pub source: String,
    /// Whether `graph` is there and was built from the source as it is now.
    pub valid: bool,
}

/// Size and modification time (ns since the epoch) of `path`, as a stamp.
fn source_stamp(path: &Path) -> std::io::Result<String> {
    let meta = std::fs::metadata(path)?;
    let modified = meta
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Ok(format!("{} {}", meta.len(), modified))
}

/// Finds the cached graph of `onnx_path` in `cache_dir`, and deletes it
/// when it cannot be used: a cache without a stamp, or with the stamp of
/// another source. The graphs of other models stay until this one has
/// loaded (see [`remove_other_graph_caches`]).
pub(crate) fn prepare_graph_cache(
    onnx_path: &Path,
    cache_dir: &Path,
) -> std::io::Result<GraphCache> {
    let stem = graph_stem(onnx_path);
    let graph = cache_dir.join(format!("{stem}{GRAPH_CACHE_SUFFIX}"));
    let stamp = cache_dir.join(format!("{stem}{GRAPH_STAMP_SUFFIX}"));
    let source = source_stamp(onnx_path)?;
    let valid =
        graph.is_file() && std::fs::read_to_string(&stamp).is_ok_and(|s| s.trim() == source);
    if !valid {
        remove_cache_file(&graph);
        remove_cache_file(&stamp);
    }
    Ok(GraphCache {
        graph,
        stamp,
        source,
        valid,
    })
}

fn graph_stem(onnx_path: &Path) -> &str {
    onnx_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("model")
}

/// Deletes, once `loaded` has loaded, the cached graphs in `cache_dir` of
/// any other model (one it replaced, or a file that failed to load), and
/// the `kokoro-optimized.onnx` of older versions, which carried no link to
/// its source.
pub(crate) fn remove_other_graph_caches(loaded: &Path, cache_dir: &Path) {
    let stem = graph_stem(loaded);
    let keep = [
        format!("{stem}{GRAPH_CACHE_SUFFIX}"),
        format!("{stem}{GRAPH_STAMP_SUFFIX}"),
    ];
    let Ok(entries) = std::fs::read_dir(cache_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let is_cache = name.ends_with(GRAPH_CACHE_SUFFIX) || name.ends_with(GRAPH_STAMP_SUFFIX);
        if is_cache && !keep.iter().any(|k| k == name) {
            remove_cache_file(&path);
        }
    }
}

fn remove_cache_file(path: &Path) {
    match std::fs::remove_file(path) {
        Ok(()) => log::info!("Removed stale graph cache {}", path.display()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => log::warn!("Could not remove {}: {e}", path.display()),
    }
}

/// The ONNX Runtime environment, created on first use. ONNX Runtime
/// allows only one per process, even after it is dropped, so it lives as
/// long as the process and every model load reuses it.
fn ort_environment() -> Result<&'static Environment, KokoroError> {
    static ENVIRONMENT: OnceLock<Result<Environment, String>> = OnceLock::new();
    ENVIRONMENT
        .get_or_init(|| ort::init().build().map_err(|e| e.to_string()))
        .as_ref()
        .map_err(|e| KokoroError::Ort(ort::Error::new(e.clone())))
}

/// Builds a session from `path` at `level`, serialising the optimized
/// graph to `save_to` when given.
fn build_session(
    path: &Path,
    level: GraphOptimizationLevel,
    save_to: Option<&Path>,
    num_threads: Option<usize>,
) -> Result<Session, KokoroError> {
    // ort 2.0.0-rc.15 picks a device by itself, and on macOS that always
    // registers CoreML, whose compiled nodes cannot be saved to the graph
    // cache and which crashed Kokoro's inference. PreferCPU registers none,
    // which keeps the CPU provider below the only one, as before.
    let mut builder = Session::builder(ort_environment()?)?
        .with_auto_device(AutoDevicePolicy::PreferCPU)?
        .with_optimization_level(level)?
        .with_execution_providers([ort::ep::CPU::default().build()])?
        .with_parallel_execution(true)?;
    if let Some(graph) = save_to {
        builder = builder.with_optimized_model_path(graph)?;
    }
    if let Some(threads) = num_threads {
        builder = builder
            .with_intra_threads(threads)?
            .with_inter_threads(threads)?;
    }
    Ok(builder.commit_from_file(path)?)
}

/// Initialize an ONNX session with optional on-disk graph caching.
///
/// The first time a model is loaded, ORT runs Level3 graph optimization (5 to
/// 10 s) and serialises the result to `<model>-optimized.onnx` in
/// `optimized_cache_dir`, stamped with the size and modification time of the
/// model. Every later load of the same file reads the pre-optimized graph
/// at `Disable` optimization level, in under a second. A model that changed
/// (another file, or the same name with other bytes) is optimized again.
///
/// The cache never makes a load fail: a cached graph that does not load is
/// deleted and the model built from its source, and a graph that cannot be
/// written (a full disk) leaves the model optimized in memory only. Once
/// the model loaded, the graphs of other models in the directory go.
///
/// With `optimized_cache_dir` `None` the graph is always optimized in memory,
/// which is useful for unit-testing or read-only deployments.
pub(crate) fn init_session(
    onnx_path: &Path,
    num_threads: Option<usize>,
    optimized_cache_dir: Option<&Path>,
) -> Result<Session, KokoroError> {
    let Some(dir) = optimized_cache_dir else {
        return build_session(onnx_path, GraphOptimizationLevel::Level3, None, num_threads);
    };
    let cache = match prepare_graph_cache(onnx_path, dir) {
        Ok(cache) => cache,
        Err(e) => {
            log::warn!("Graph cache unavailable in {}: {e}", dir.display());
            return build_session(onnx_path, GraphOptimizationLevel::Level3, None, num_threads);
        }
    };

    if cache.valid {
        log::info!(
            "Loading pre-optimized Kokoro graph ({:.1} MB) from {:?}, skipping Level3",
            cache
                .graph
                .metadata()
                .map(|m| m.len() as f64 / 1_048_576.0)
                .unwrap_or(0.0),
            cache.graph
        );
        match build_session(
            &cache.graph,
            GraphOptimizationLevel::Disable,
            None,
            num_threads,
        ) {
            Ok(session) => {
                remove_other_graph_caches(onnx_path, dir);
                return Ok(session);
            }
            Err(e) => {
                log::warn!(
                    "Cached graph {:?} did not load, rebuilding: {e}",
                    cache.graph
                );
                remove_cache_file(&cache.graph);
                remove_cache_file(&cache.stamp);
            }
        }
    }

    log::info!(
        "First load of {:?}: running Level3 optimization; saving graph to {:?}",
        onnx_path,
        cache.graph
    );
    let session = match build_session(
        onnx_path,
        GraphOptimizationLevel::Level3,
        Some(&cache.graph),
        num_threads,
    ) {
        Ok(session) => {
            // The stamp goes last: a graph whose load failed or was cut
            // short has none, and is rebuilt next time.
            if cache.graph.is_file() {
                if let Err(e) = std::fs::write(&cache.stamp, &cache.source) {
                    log::warn!("Could not stamp {}: {e}", cache.graph.display());
                    remove_cache_file(&cache.graph);
                }
            }
            session
        }
        Err(e) => {
            // Saving the graph may be what failed (a full disk): the model
            // is built again, in memory only. A model that cannot be
            // built fails here with its own error.
            log::warn!("Could not build {:?} with its graph cache: {e}", onnx_path);
            remove_cache_file(&cache.graph);
            remove_cache_file(&cache.stamp);
            build_session(onnx_path, GraphOptimizationLevel::Level3, None, num_threads)?
        }
    };
    remove_other_graph_caches(onnx_path, dir);
    Ok(session)
}

/// Detect the token input name ("input_ids" or "tokens") from session inputs.
fn detect_tokens_input(session: &Session) -> String {
    for input in session.inputs() {
        if input.name() == "input_ids" || input.name() == "tokens" {
            return input.name().to_string();
        }
    }
    // Default to "input_ids" if neither is found
    "input_ids".to_string()
}

/// Detect whether the speed input expects int32 (true) or float32 (false).
fn detect_speed_type(session: &Session) -> bool {
    for input in session.inputs() {
        if input.name() == "speed" {
            // Check the type description
            let type_str = format!("{:?}", input.dtype());
            return type_str.contains("Int32") || type_str.contains("int32");
        }
    }
    // Default: modern Kokoro models use int32
    true
}

/// Which model outputs hold the waveform and the phoneme durations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OutputLayout {
    pub waveform: String,
    pub durations: Option<String>,
}

/// Finds the outputs by name: the durations in the one whose name contains
/// `duration` (`duration` in Kokoro-82M v1.0, `durations` in Canora), else
/// the second output, and the waveform in `waveform`, else the first.
pub(crate) fn output_layout(names: &[&str]) -> OutputLayout {
    let waveform = names
        .iter()
        .find(|n| **n == "waveform")
        .or(names.first())
        .map(|n| n.to_string())
        .unwrap_or_default();
    let durations = names
        .iter()
        .find(|n| n.contains("duration"))
        .or(names.get(1))
        .filter(|n| **n != waveform)
        .map(|n| n.to_string());
    OutputLayout {
        waveform,
        durations,
    }
}

/// What the model gives for one chunk of phonemes.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ChunkOutput {
    pub audio: Vec<f32>,
    /// Frames per input position, pads included (`tokens + 2`), when the
    /// model reports them.
    pub durations: Option<Vec<f64>>,
}

/// The audio of a phoneme sequence and where each phoneme sounds in it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Rendered {
    pub audio: Vec<f32>,
    /// Samples of each token in `audio`, when every chunk had durations.
    pub token_spans: Option<Vec<std::ops::Range<u64>>>,
}

/// Render a phoneme sequence with `voice`: split past `MAX_PHONEME_LEN`,
/// give each chunk the style row of its own phoneme count, run `infer` on it
/// and crossfade the chunks together. With durations from every chunk, the
/// samples of each token in the crossfaded audio: chunk `j` starts at the
/// length assembled so far minus its crossfade with it,
/// `min(240, assembled, L_j)`, as [`append_with_crossfade`] lays it.
pub(crate) fn render_ids(
    ids: &[i64],
    voice_store: &VoiceStore,
    voice_name: &str,
    mut infer: impl FnMut(&[i64], &[f32; STYLE_DIM]) -> Result<ChunkOutput, KokoroError>,
) -> Result<Rendered, KokoroError> {
    if ids.is_empty() {
        return Ok(Rendered {
            audio: vec![],
            token_spans: Some(vec![]),
        });
    }
    let estimated_samples = ids.len() * 300;
    let chunks = if ids.len() > MAX_PHONEME_LEN {
        log::debug!(
            "Kokoro phoneme sequence exceeded limit ({} > {}), chunking",
            ids.len(),
            MAX_PHONEME_LEN
        );
        split_chunks(ids)
    } else {
        vec![ids.to_vec()]
    };

    let mut combined = Vec::with_capacity(estimated_samples);
    let mut spans = Some(Vec::with_capacity(ids.len()));

    for chunk_ids in chunks.iter() {
        let style = voice_store.get_style(voice_name, style_row(chunk_ids.len()))?;
        let ChunkOutput { audio, durations } = infer(chunk_ids, &style)?;
        let overlap = if combined.is_empty() {
            0
        } else {
            CHUNK_CROSSFADE_SAMPLES.min(combined.len()).min(audio.len())
        };
        let offset = (combined.len() - overlap) as u64;
        let local = durations.and_then(|d| token_spans(&d, chunk_ids.len(), audio.len()));
        match (spans.as_mut(), local) {
            (Some(all), Some(local)) => all.extend(
                local
                    .into_iter()
                    .map(|span| span.start + offset..span.end + offset),
            ),
            _ => spans = None,
        }
        if audio.is_empty() {
            continue;
        }

        if combined.is_empty() {
            combined.extend_from_slice(&audio);
        } else {
            append_with_crossfade(&mut combined, &audio, CHUNK_CROSSFADE_SAMPLES);
        }
    }

    Ok(Rendered {
        audio: combined,
        token_spans: spans,
    })
}

/// Where each of `tokens` tokens sounds in a chunk's audio of `audio_len`
/// samples, from the model's durations (`tokens + 2` of them, the pads
/// included). Token `k` sits at input position `k + 1`, so it starts at
/// `600 * sum(d[0..=k])` and lasts `600 * d[k + 1]`. When the durations add
/// up more than 2% away from the audio, the times are scaled to it.
pub(crate) fn token_spans(
    durations: &[f64],
    tokens: usize,
    audio_len: usize,
) -> Option<Vec<std::ops::Range<u64>>> {
    if durations.len() < tokens + 2 || durations.iter().any(|d| !d.is_finite() || *d < 0.0) {
        log::warn!(
            "Kokoro durations: {} values for {} tokens, no word timings",
            durations.len(),
            tokens
        );
        return None;
    }
    let frame = SAMPLES_PER_FRAME as f64;
    let total = durations.iter().sum::<f64>() * frame;
    let len = audio_len as f64;
    let scale = if total > 0.0 && (total - len).abs() > len * DURATION_TOLERANCE {
        log::warn!(
            "Kokoro durations add up to {total} samples for {audio_len} of audio, scaling the word timings"
        );
        len / total
    } else {
        1.0
    };
    let at = |samples: f64| ((samples * scale).round() as u64).min(audio_len as u64);
    let mut elapsed = durations[0] * frame;
    Some(
        (0..tokens)
            .map(|k| {
                let start = elapsed;
                elapsed += durations[k + 1] * frame;
                at(start)..at(elapsed)
            })
            .collect(),
    )
}

/// The samples of each word that has tokens: from its first token's start
/// to its last token's end.
pub(crate) fn word_samples(
    phonemized: &PhonemizedText,
    spans: &[std::ops::Range<u64>],
) -> Vec<WordSamples> {
    let mut words: Vec<Option<std::ops::Range<u64>>> = vec![None; phonemized.words.len()];
    for (word, span) in phonemized.token_words.iter().zip(spans) {
        let Some(slot) = word.and_then(|w| words.get_mut(w as usize)) else {
            continue;
        };
        *slot = Some(match slot.take() {
            Some(range) => range.start.min(span.start)..range.end.max(span.end),
            None => span.clone(),
        });
    }
    words
        .into_iter()
        .zip(&phonemized.words)
        .filter_map(|(samples, text)| {
            samples.map(|s| WordSamples {
                text: text.clone(),
                start: s.start,
                end: s.end,
            })
        })
        .collect()
}

/// Run ONNX inference on a single chunk of phoneme token IDs.
fn run_chunk(
    session: &mut Session,
    tokens_input_name: &str,
    speed_is_int32: bool,
    outputs: &OutputLayout,
    tokens: &[i64],
    style: &[f32; STYLE_DIM],
    speed: f32,
) -> Result<ChunkOutput, KokoroError> {
    let seq_len = tokens.len() + 2; // +2 for padding tokens

    // Build tokens tensor: [[0, t1..tN, 0]]
    let mut padded = vec![0i64; seq_len];
    padded[1..seq_len - 1].copy_from_slice(tokens);
    let tokens_arr = Array2::from_shape_vec((1, seq_len), padded)?;

    // Build style tensor: [[s0..s255]] — use a view to avoid copying the 256-float array
    let style_view = ndarray::ArrayView2::from_shape((1, STYLE_DIM), style.as_slice())?;

    // Run session
    let output = if speed_is_int32 {
        let speed_arr = ndarray::arr1(&[speed as i32]);
        let inputs = inputs![
            tokens_input_name => TensorRef::from_array_view(tokens_arr.view())?,
            "style" => TensorRef::from_array_view(style_view)?,
            "speed" => TensorRef::from_array_view(speed_arr.view())?,
        ];
        session.run(inputs)?
    } else {
        let speed_arr = ndarray::arr1(&[speed]);
        let inputs = inputs![
            tokens_input_name => TensorRef::from_array_view(tokens_arr.view())?,
            "style" => TensorRef::from_array_view(style_view)?,
            "speed" => TensorRef::from_array_view(speed_arr.view())?,
        ];
        session.run(inputs)?
    };

    let waveform = output
        .get(&outputs.waveform)
        .ok_or_else(|| KokoroError::Ort(ort::Error::new("No waveform output from model")))?
        .try_extract_array::<f32>()?;
    let audio = waveform.iter().copied().collect();
    let durations = outputs
        .durations
        .as_deref()
        .and_then(|name| output.get(name))
        .and_then(|value| {
            if let Ok(d) = value.try_extract_array::<i64>() {
                Some(d.iter().map(|v| *v as f64).collect())
            } else if let Ok(d) = value.try_extract_array::<f32>() {
                Some(d.iter().map(|v| *v as f64).collect())
            } else if let Ok(d) = value.try_extract_array::<i32>() {
                Some(d.iter().map(|v| *v as f64).collect())
            } else {
                log::warn!("Kokoro durations output has an unexpected type");
                None
            }
        });

    Ok(ChunkOutput { audio, durations })
}

/// The style row a chunk of `phoneme_count` phonemes uses. Voice packs hold
/// one style vector per phoneme count, so n phonemes use row n - 1, as the
/// reference KPipeline does (`pack[len(ps)-1]`).
fn style_row(phoneme_count: usize) -> usize {
    phoneme_count.saturating_sub(1)
}

/// Split phoneme IDs into chunks of at most `MAX_PHONEME_LEN`, preferring punctuation.
fn split_chunks(ids: &[i64]) -> Vec<Vec<i64>> {
    let mut chunks = Vec::new();
    let mut start = 0;

    while start < ids.len() {
        let end = (start + MAX_PHONEME_LEN).min(ids.len());
        if end == ids.len() {
            chunks.push(ids[start..end].to_vec());
            break;
        }

        // Try to find a good split point (last punctuation before `end`).
        // Punctuation IDs (hardcoded vocab): ';':1 ':':2 ',':3 '.':4 '!':5 '?':6
        const PUNCT_IDS: &[i64] = &[1, 2, 3, 4, 5, 6];
        let split = ids[start..end]
            .iter()
            .enumerate()
            .rev()
            .find(|(_, &id)| PUNCT_IDS.contains(&id))
            .map(|(i, _)| start + i + 1)
            .unwrap_or(end);

        chunks.push(ids[start..split].to_vec());
        start = split;
    }

    chunks
}

fn append_with_crossfade(dst: &mut Vec<f32>, src: &[f32], crossfade_samples: usize) {
    let overlap = crossfade_samples.min(dst.len()).min(src.len());
    if overlap == 0 {
        dst.extend_from_slice(src);
        return;
    }

    let dst_start = dst.len() - overlap;
    for i in 0..overlap {
        let t = (i + 1) as f32 / (overlap as f32 + 1.0);
        let left = dst[dst_start + i] * (1.0 - t);
        let right = src[i] * t;
        dst[dst_start + i] = left + right;
    }

    dst.extend_from_slice(&src[overlap..]);
}

#[cfg(test)]
mod tests {
    use super::{
        render_ids, split_chunks, style_row, token_spans, word_samples, ChunkOutput, KokoroError,
        WordSamples, CHUNK_CROSSFADE_SAMPLES, MAX_PHONEME_LEN, SAMPLES_PER_FRAME, STYLE_DIM,
    };
    use crate::engines::kokoro::phonemizer::PhonemizedText;
    use crate::engines::kokoro::phonemizer::{phonemize_with_style, EspeakConfig, PhonemeStyle};
    use crate::engines::kokoro::vocab::hardcoded_vocab;
    use crate::engines::kokoro::voices::VoiceStore;

    /// A voice whose row i is filled with i, so a style tells its row.
    /// `name` keeps the tests that run in parallel in directories of their own.
    fn numbered_voice_dir(name: &str, rows: usize) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("tts-rs-style-row-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let data: Vec<u8> = (0..rows)
            .flat_map(|row| std::iter::repeat_n(row as f32, 256))
            .flat_map(f32::to_le_bytes)
            .collect();
        std::fs::write(dir.join("pf_test.voice"), data).unwrap();
        dir
    }

    #[test]
    fn each_chunk_uses_the_row_of_its_own_phoneme_count() {
        let dir = numbered_voice_dir("split", MAX_PHONEME_LEN);
        let store = VoiceStore::load_dir(&dir).unwrap();
        let row_of = |len: usize| store.get_style("pf_test", style_row(len)).unwrap()[0];

        assert_eq!(row_of(1), 0.0);
        assert_eq!(row_of(12), 11.0);
        assert_eq!(row_of(MAX_PHONEME_LEN), (MAX_PHONEME_LEN - 1) as f32);

        // A long sequence split in two: each chunk picks its own row, not the
        // row of the whole sequence (which would clamp to the last one).
        let ids: Vec<i64> = vec![50; MAX_PHONEME_LEN + 40];
        let chunks = split_chunks(&ids);
        assert!(chunks.len() > 1);
        for chunk in &chunks {
            assert_eq!(row_of(chunk.len()), (chunk.len() - 1) as f32);
        }
        assert_ne!(row_of(chunks[chunks.len() - 1].len()), row_of(ids.len()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What `render_ids` handed the model: each chunk's length and the row
    /// its style came from (row i of a numbered voice is filled with i).
    fn rendered_rows(store: &VoiceStore, ids: &[i64]) -> (Vec<(usize, usize)>, Vec<f32>) {
        let mut calls = Vec::new();
        let audio = render_ids(ids, store, "pf_test", |chunk, style: &[f32; STYLE_DIM]| {
            assert!(style.iter().all(|v| *v == style[0]));
            calls.push((chunk.len(), style[0] as usize));
            Ok::<_, KokoroError>(ChunkOutput {
                audio: vec![1.0; 1000],
                durations: None,
            })
        })
        .unwrap();
        assert!(audio.token_spans.is_none_or(|spans| spans.is_empty()));
        (calls, audio.audio)
    }

    /// The path `synthesize_text` runs, with only the ONNX call stubbed: a
    /// text past `MAX_PHONEME_LEN` phonemes is split, and every sub-chunk is
    /// rendered with the style row of its own phoneme count.
    #[test]
    fn a_long_text_renders_each_chunk_with_its_own_row() {
        let dir = numbered_voice_dir("render", MAX_PHONEME_LEN);
        let store = VoiceStore::load_dir(&dir).unwrap();

        // Synthetic ids: no espeak-ng needed, so this part always runs.
        let ids: Vec<i64> = (0..MAX_PHONEME_LEN * 2 + 37)
            .map(|i| if i % 97 == 96 { 4 } else { 50 })
            .collect();
        let (calls, audio) = rendered_rows(&store, &ids);
        assert!(calls.len() >= 3, "{calls:?}");
        assert_eq!(calls.iter().map(|(len, _)| len).sum::<usize>(), ids.len());
        for (len, row) in &calls {
            assert!(*len <= MAX_PHONEME_LEN);
            assert_eq!(*row, len - 1, "{calls:?}");
        }
        assert!(!audio.is_empty());

        // A real text through the phonemizer, when espeak-ng is installed.
        let espeak = match std::env::var("ESPEAK_NG_BIN") {
            Ok(bin) => Some(EspeakConfig {
                bin_path: Some(bin.into()),
                data_path: std::env::var("ESPEAK_NG_DATA").ok().map(Into::into),
            }),
            Err(_) => std::process::Command::new("espeak-ng")
                .arg("--version")
                .output()
                .is_ok()
                .then(EspeakConfig::default),
        };
        if let Some(espeak) = espeak {
            let text = "O pai dele mora em São Paulo e trabalha no centro da cidade. ".repeat(20);
            let ids = phonemize_with_style(
                &text,
                "pt-br",
                &hardcoded_vocab(),
                &espeak,
                PhonemeStyle::Plain,
            )
            .unwrap();
            assert!(ids.len() > MAX_PHONEME_LEN, "{} phonemes", ids.len());
            let (calls, _) = rendered_rows(&store, &ids);
            assert!(calls.len() > 1, "{calls:?}");
            for (len, row) in &calls {
                assert_eq!(*row, len - 1, "{calls:?}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_ids_render_nothing() {
        let dir = numbered_voice_dir("empty", 1);
        let store = VoiceStore::load_dir(&dir).unwrap();
        let (calls, audio) = rendered_rows(&store, &[]);
        assert!(calls.is_empty());
        assert!(audio.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Fake durations for a chunk of `tokens` tokens: pads of 3 and 4
    /// frames, token `k` lasting 1 to 4 frames.
    fn fake_durations(tokens: usize, seed: usize) -> Vec<f64> {
        let mut d = vec![3.0];
        d.extend((0..tokens).map(|k| ((k * 7 + seed) % 4 + 1) as f64));
        d.push(4.0);
        d
    }

    /// Audio as the model would render `d`: silence with an impulse of 1.0
    /// where each token starts.
    fn impulses(d: &[f64]) -> Vec<f32> {
        let frame = SAMPLES_PER_FRAME as usize;
        let total: usize = d.iter().map(|x| *x as usize * frame).sum();
        let mut audio = vec![0.0; total];
        let mut at = d[0] as usize * frame;
        for x in &d[1..d.len() - 1] {
            audio[at] = 1.0;
            at += *x as usize * frame;
        }
        audio
    }

    /// Golden test of the sub-chunks past 510 phonemes: with fake
    /// durations, every token lands where the formula of the spec puts it
    /// (chunk j starts at sum(L_0..L_j-1) - sum(o_1..o_j), with
    /// o_j = min(240, assembled, L_j)), and that is where its impulse sits
    /// in the audio `append_with_crossfade` assembled. A word split
    /// between two chunks runs from its start in the first to its end in
    /// the second.
    #[test]
    fn sub_chunk_times_follow_the_crossfade() {
        let dir = numbered_voice_dir("golden", MAX_PHONEME_LEN);
        let store = VoiceStore::load_dir(&dir).unwrap();
        let ids: Vec<i64> = vec![50; MAX_PHONEME_LEN * 2 + 100];
        let mut lengths = Vec::new();
        let mut chunk_durations = Vec::new();
        let rendered = render_ids(&ids, &store, "pf_test", |chunk, _| {
            let d = fake_durations(chunk.len(), lengths.len());
            let audio = impulses(&d);
            lengths.push(audio.len() as u64);
            chunk_durations.push(d.clone());
            Ok::<_, KokoroError>(ChunkOutput {
                audio,
                durations: Some(d),
            })
        })
        .unwrap();
        assert_eq!(lengths.len(), 3);
        let spans = rendered.token_spans.clone().unwrap();
        assert_eq!(spans.len(), ids.len());

        // The formula, written out on its own.
        let mut expected = Vec::new();
        let mut assembled = 0u64;
        let mut overlaps = 0u64;
        let mut before = 0u64;
        for (j, d) in chunk_durations.iter().enumerate() {
            if j > 0 {
                overlaps += (CHUNK_CROSSFADE_SAMPLES as u64)
                    .min(assembled)
                    .min(lengths[j]);
            }
            let chunk_start = before - overlaps;
            let mut t = d[0] as u64 * SAMPLES_PER_FRAME;
            for x in &d[1..d.len() - 1] {
                let end = t + *x as u64 * SAMPLES_PER_FRAME;
                expected.push(chunk_start + t..chunk_start + end);
                t = end;
            }
            before += lengths[j];
            assembled = before - overlaps;
        }
        assert_eq!(spans, expected);
        assert_eq!(rendered.audio.len() as u64, assembled);

        // And the impulses in the assembled audio sit there.
        for span in &spans {
            assert_eq!(rendered.audio[span.start as usize], 1.0, "{span:?}");
        }
        let peaks = rendered.audio.iter().filter(|x| **x == 1.0).count();
        assert_eq!(peaks, ids.len());

        // A word over the split between the first two chunks.
        let split = MAX_PHONEME_LEN;
        let phonemized = PhonemizedText {
            ids: ids.clone(),
            token_words: (0..ids.len())
                .map(|k| match k {
                    k if k < split - 2 => None,
                    k if k < split + 3 => Some(0),
                    _ => None,
                })
                .collect(),
            words: std::iter::once(0..4).collect(),
        };
        assert_eq!(
            word_samples(&phonemized, &spans),
            vec![WordSamples {
                text: 0..4,
                start: spans[split - 2].start,
                end: spans[split + 2].end,
            }]
        );
        assert!(spans[split - 1].end <= spans[split].start + CHUNK_CROSSFADE_SAMPLES as u64);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One chunk without durations (an older model file) leaves the whole
    /// text without times, and the audio as it was.
    #[test]
    fn a_chunk_without_durations_gives_no_times() {
        let dir = numbered_voice_dir("no-durations", MAX_PHONEME_LEN);
        let store = VoiceStore::load_dir(&dir).unwrap();
        let ids: Vec<i64> = vec![50; MAX_PHONEME_LEN + 20];
        let mut first = true;
        let rendered = render_ids(&ids, &store, "pf_test", |chunk, _| {
            let d = fake_durations(chunk.len(), 0);
            let durations = first.then(|| d.clone());
            first = false;
            Ok::<_, KokoroError>(ChunkOutput {
                audio: impulses(&d),
                durations,
            })
        })
        .unwrap();
        assert!(rendered.token_spans.is_none());
        assert!(!rendered.audio.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn token_spans_follow_the_durations() {
        // Pad 2, tokens 1, 3, 2, pad 1: 9 frames, 5400 samples.
        let d = [2.0, 1.0, 3.0, 2.0, 1.0];
        assert_eq!(
            token_spans(&d, 3, 5400).unwrap(),
            vec![1200..1800, 1800..3600, 3600..4800]
        );
        // Within 2% of the audio: kept as they are.
        assert_eq!(
            token_spans(&d, 3, 5450).unwrap(),
            vec![1200..1800, 1800..3600, 3600..4800]
        );
        // Further off: scaled to the real length.
        assert_eq!(
            token_spans(&d, 3, 10800).unwrap(),
            vec![2400..3600, 3600..7200, 7200..9600]
        );
        // Never past the audio.
        assert!(token_spans(&d, 3, 5000)
            .unwrap()
            .iter()
            .all(|s| s.end <= 5000));
        // Fewer durations than tokens and pads, or nonsense: no times.
        assert!(token_spans(&d, 4, 5400).is_none());
        assert!(token_spans(&[1.0, f64::NAN, 1.0], 1, 1800).is_none());
        assert!(token_spans(&[1.0, -1.0, 1.0], 1, 1800).is_none());
    }

    #[test]
    fn outputs_are_found_by_name() {
        use super::{output_layout, OutputLayout};
        let layout = |w: &str, d: Option<&str>| OutputLayout {
            waveform: w.to_string(),
            durations: d.map(str::to_string),
        };
        // Kokoro-82M v1.0 and Canora.
        assert_eq!(
            output_layout(&["waveform", "duration"]),
            layout("waveform", Some("duration"))
        );
        assert_eq!(
            output_layout(&["durations", "waveform"]),
            layout("waveform", Some("durations"))
        );
        // The 8-bit export of earlier versions: audio only.
        assert_eq!(output_layout(&["audio"]), layout("audio", None));
        // Unnamed: the first is the waveform, the second the durations.
        assert_eq!(
            output_layout(&["out0", "out1"]),
            layout("out0", Some("out1"))
        );
    }

    #[test]
    fn an_empty_chunk_uses_the_first_row() {
        assert_eq!(style_row(0), 0);
    }
}

#[cfg(test)]
mod model_file_tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tts-rs-kokoro-{name}-{}-{:?}",
            std::process::id(),
            std::time::Instant::now()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn found(dir: &Path) -> String {
        find_onnx_file(dir)
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn find_onnx_file_prefers_the_new_model_then_the_old_then_any() {
        let dir = temp_dir("order");
        touch(&dir, "kokoro-optimized.onnx", b"legacy cache");
        touch(&dir, "zeta.onnx", b"z");
        touch(&dir, "alpha.onnx", b"a");
        assert_eq!(found(&dir), "alpha.onnx");
        touch(&dir, "model.onnx", b"m");
        assert_eq!(found(&dir), "model.onnx");
        touch(&dir, "kokoro-quant-convinteger.onnx", b"old");
        assert_eq!(found(&dir), "kokoro-quant-convinteger.onnx");
        touch(&dir, "kokoro-v1.0.fp16.onnx.partial", b"half");
        assert_eq!(found(&dir), "kokoro-quant-convinteger.onnx");
        touch(&dir, "kokoro-v1.0.fp16.onnx", b"new");
        assert_eq!(found(&dir), "kokoro-v1.0.fp16.onnx");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn find_onnx_file_never_picks_a_graph_cache() {
        let dir = temp_dir("only-cache");
        touch(&dir, "kokoro-optimized.onnx", b"legacy cache");
        touch(&dir, "model-optimized.onnx", b"cache");
        assert!(find_onnx_file(&dir).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_graph_cache_is_named_after_its_source_and_kept_while_stamped() {
        let dir = temp_dir("stamped");
        let model = touch(&dir, "kokoro-v1.0.fp16.onnx", b"model bytes");
        let first = prepare_graph_cache(&model, &dir).unwrap();
        assert_eq!(first.graph, dir.join("kokoro-v1.0.fp16-optimized.onnx"));
        assert_eq!(first.stamp, dir.join("kokoro-v1.0.fp16-optimized.stamp"));
        assert!(!first.valid);

        fs::write(&first.graph, b"optimized").unwrap();
        fs::write(&first.stamp, &first.source).unwrap();
        let again = prepare_graph_cache(&model, &dir).unwrap();
        assert!(again.valid);
        assert!(again.graph.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cache_with_another_stamp_or_none_is_deleted() {
        let dir = temp_dir("stale");
        let model = touch(&dir, "kokoro-v1.0.fp16.onnx", b"model bytes");
        let graph = touch(&dir, "kokoro-v1.0.fp16-optimized.onnx", b"optimized");
        let stamp = touch(&dir, "kokoro-v1.0.fp16-optimized.stamp", b"11 12345");
        let cache = prepare_graph_cache(&model, &dir).unwrap();
        assert!(!cache.valid);
        assert!(!graph.exists());
        assert!(!stamp.exists());

        // Without a stamp, a graph is never trusted.
        touch(&dir, "kokoro-v1.0.fp16-optimized.onnx", b"optimized");
        let cache = prepare_graph_cache(&model, &dir).unwrap();
        assert!(!cache.valid);
        assert!(!graph.exists());

        // The same name with other bytes is another source.
        fs::write(&graph, b"optimized").unwrap();
        fs::write(&stamp, &cache.source).unwrap();
        fs::write(&model, b"other model bytes, longer").unwrap();
        let cache = prepare_graph_cache(&model, &dir).unwrap();
        assert!(!cache.valid);
        assert!(!graph.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_legacy_cache_and_the_caches_of_other_models_are_deleted() {
        let dir = temp_dir("legacy");
        let model = touch(&dir, "kokoro-v1.0.fp16.onnx", b"model bytes");
        let legacy = touch(&dir, "kokoro-optimized.onnx", b"old graph");
        let replaced = touch(&dir, "kokoro-quant-convinteger-optimized.onnx", b"old");
        let replaced_stamp = touch(&dir, "kokoro-quant-convinteger-optimized.stamp", b"1 2");
        let voices = touch(&dir, "voices-v1.0.bin", b"voices");
        let cache = prepare_graph_cache(&model, &dir).unwrap();
        // Kept until the model loaded: it may still be the one that loads.
        assert!(legacy.exists() && replaced.exists() && replaced_stamp.exists());
        fs::write(&cache.graph, b"optimized").unwrap();
        fs::write(&cache.stamp, &cache.source).unwrap();
        remove_other_graph_caches(&model, &dir);
        assert!(cache.graph.exists() && cache.stamp.exists());
        assert!(!legacy.exists());
        assert!(!replaced.exists());
        assert!(!replaced_stamp.exists());
        assert!(model.exists());
        assert!(voices.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_model_that_fails_to_load_gives_way_to_the_next_one() {
        let dir = temp_dir("fallback");
        touch(&dir, "kokoro-v1.0.fp16.onnx", b"new");
        touch(&dir, "kokoro-quant-convinteger.onnx", b"old");
        let mut tried = Vec::new();
        let (path, built) = first_that_loads(find_onnx_files(&dir).unwrap(), |p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            tried.push(name.clone());
            if name == "kokoro-v1.0.fp16.onnx" {
                Err(KokoroError::Config("cannot build".into()))
            } else {
                Ok(name)
            }
        })
        .unwrap();
        assert_eq!(built, "kokoro-quant-convinteger.onnx");
        assert_eq!(path, dir.join("kokoro-quant-convinteger.onnx"));
        assert_eq!(
            tried,
            ["kokoro-v1.0.fp16.onnx", "kokoro-quant-convinteger.onnx"]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn when_nothing_loads_the_preferred_file_error_is_returned() {
        let dir = temp_dir("none-loads");
        touch(&dir, "kokoro-v1.0.fp16.onnx", b"new");
        touch(&dir, "kokoro-quant-convinteger.onnx", b"old");
        let error = first_that_loads(find_onnx_files(&dir).unwrap(), |p| {
            Err::<(), _>(KokoroError::Config(p.display().to_string()))
        })
        .unwrap_err()
        .unwrap();
        assert!(
            error.to_string().contains("kokoro-v1.0.fp16.onnx"),
            "{error}"
        );
        assert!(first_that_loads(Vec::new(), |_| Ok(()))
            .unwrap_err()
            .is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    /// espeak-ng for the tests with a real model: ESPEAK_NG_BIN and
    /// ESPEAK_NG_DATA.
    fn real_espeak() -> EspeakConfig {
        EspeakConfig {
            bin_path: Some(std::env::var("ESPEAK_NG_BIN").unwrap().into()),
            data_path: std::env::var("ESPEAK_NG_DATA").ok().map(Into::into),
        }
    }

    /// With the real models: the durations add up to the length of the
    /// waveform (`600 * sum(d)`), for Kokoro-82M v1.0 (`duration`) and
    /// Canora (`durations`). Run with `KOKORO_DIR` (holding
    /// `kokoro-v1.0.fp16.onnx` and `voices-v1.0.bin`), `CANORA_DIR` (the
    /// Canora model as the app downloads it) and ESPEAK_NG_BIN set.
    #[test]
    #[ignore]
    fn durations_add_up_to_the_audio_in_both_models() {
        let espeak = real_espeak();
        for (var, style, voice, lang, text) in [
            (
                "KOKORO_DIR",
                PhonemeStyle::Plain,
                "af_heart",
                "en-us",
                "In twenty twenty-six, the doctor paid three dollars for a coffee.",
            ),
            (
                "CANORA_DIR",
                PhonemeStyle::Tied,
                "pf_beatriz",
                "pt-br",
                "O pai dele mora em São Paulo e trabalha no centro da cidade.",
            ),
        ] {
            let dir = PathBuf::from(std::env::var(var).unwrap());
            let mut model = KokoroModel::load(&dir, Some(4), None, style).unwrap();
            assert!(model.has_durations(), "{var}: {:?}", model.outputs);
            let ids = phonemize_with_style(text, lang, &model.vocab, &espeak, style).unwrap();
            let style_row = model.voice_store.get_style(voice, ids.len() - 1).unwrap();
            let out = run_chunk(
                &mut model.session,
                &model.tokens_input_name,
                model.speed_is_int32,
                &model.outputs,
                &ids,
                &style_row,
                1.0,
            )
            .unwrap();
            let durations = out.durations.unwrap();
            assert_eq!(durations.len(), ids.len() + 2, "{var}");
            let total = durations.iter().sum::<f64>() * SAMPLES_PER_FRAME as f64;
            println!(
                "{var}: 600 * sum(d) = {total}, waveform {} samples",
                out.audio.len()
            );
            assert!(
                (total - out.audio.len() as f64).abs()
                    <= out.audio.len() as f64 * DURATION_TOLERANCE,
                "{var}: {total} against {}",
                out.audio.len()
            );

            // And the words come in order, inside the text and the audio.
            let (audio, words) = model
                .synthesize_text_timed(text, voice, 1.0, &espeak, Some(lang))
                .unwrap();
            assert!(words.len() >= 10, "{var}: {words:?}");
            for pair in words.windows(2) {
                assert!(pair[0].text.end <= pair[1].text.start);
                assert!(pair[0].start <= pair[1].start && pair[0].end <= pair[1].start + 1);
            }
            for w in &words {
                assert!(w.start <= w.end && w.end <= audio.len() as u64, "{w:?}");
                assert!(text.is_char_boundary(w.text.start) && text.is_char_boundary(w.text.end));
            }
        }
    }

    /// With a real model: a replacement file ONNX Runtime cannot build
    /// leaves the install reading with the model it replaces. Run with
    /// `KOKORO_LEGACY_DIR` set to a directory holding
    /// `kokoro-quant-convinteger.onnx` and `voices-v1.0.bin`.
    #[test]
    #[ignore]
    fn a_broken_replacement_loads_the_legacy_model() {
        let source = PathBuf::from(std::env::var("KOKORO_LEGACY_DIR").unwrap());
        let dir = temp_dir("real-fallback");
        for name in ["kokoro-quant-convinteger.onnx", "voices-v1.0.bin"] {
            fs::copy(source.join(name), dir.join(name)).unwrap();
        }
        touch(&dir, "kokoro-v1.0.fp16.onnx", b"not a model");
        let model = KokoroModel::load(&dir, Some(2), Some(&dir), PhonemeStyle::Plain).unwrap();
        assert_eq!(model.onnx_path(), dir.join("kokoro-quant-convinteger.onnx"));
        assert!(dir
            .join("kokoro-quant-convinteger-optimized.stamp")
            .exists());
        let _ = fs::remove_dir_all(&dir);
    }

    /// With a real model: a cache that cannot be written (a read-only or
    /// full cache directory) and a cached graph that does not load both
    /// leave the model loading from its source. Run with
    /// `KOKORO_LEGACY_DIR` as above.
    #[test]
    #[ignore]
    fn a_broken_graph_cache_never_fails_the_load() {
        let source = PathBuf::from(std::env::var("KOKORO_LEGACY_DIR").unwrap());
        let dir = temp_dir("real-cache");
        let model = dir.join("kokoro-quant-convinteger.onnx");
        fs::copy(source.join("kokoro-quant-convinteger.onnx"), &model).unwrap();

        // A stamped graph that is not a model: deleted, rebuilt, stamped.
        let cache = prepare_graph_cache(&model, &dir).unwrap();
        fs::write(&cache.graph, b"not a graph").unwrap();
        fs::write(&cache.stamp, &cache.source).unwrap();
        init_session(&model, Some(2), Some(&dir)).unwrap();
        assert!(fs::metadata(&cache.graph).unwrap().len() > 1_000_000);
        assert!(prepare_graph_cache(&model, &dir).unwrap().valid);

        // A cache directory that refuses writes.
        let readonly = temp_dir("real-cache-ro");
        let mut perms = fs::metadata(&readonly).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&readonly, perms.clone()).unwrap();
        let loaded = init_session(&model, Some(2), Some(&readonly));
        perms.set_readonly(false);
        fs::set_permissions(&readonly, perms).unwrap();
        loaded.unwrap();
        let _ = fs::remove_dir_all(&readonly);
        let _ = fs::remove_dir_all(&dir);
    }
}
