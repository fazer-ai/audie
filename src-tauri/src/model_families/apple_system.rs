//! The voices macOS ships and downloads (Ajustes do Sistema >
//! Acessibilidade > Conteúdo Falado), read through `AVSpeechSynthesizer`.
//! Nothing to download: the model is listed on macOS only, and its voices
//! are the ones installed on the Mac.
//!
//! A voice id carries what the app needs without asking the system again:
//! `apple:<lang>:<quality>:<identifier>:<name>`, such as
//! `apple:pt-BR:enhanced:com.apple.voice.enhanced.pt-BR.Luciana:Luciana`.
//! The language places the voice in the read languages, the quality orders
//! and labels it, and the identifier picks it (the name can change with the
//! system language, the identifier does not).
//!
//! `AVSpeechSynthesizer` hands its audio to the main queue, so a synthesis
//! waits on the main run loop: the app's event loop runs it. A synthesis
//! never runs on the main thread itself, which would wait on itself.
//!
//! A read ends on whichever end signal comes first: the empty buffer the
//! synthesizer sends on older macOS versions, or its delegate's finish (or
//! cancel), the only one macOS 27.3 sends.
//!
//! A timed read also asks for the synthesizer's word markers
//! (`writeUtterance:toBufferCallback:toMarkerCallback:`, macOS 13 on), when
//! the system answers to it: each gives the word's UTF-16 range in the text
//! and where it starts in the audio (see [`MARKER_OFFSET_DIVISOR`]).

#[cfg(any(target_os = "macos", test))]
use super::EngineWord;
use super::{HfRepo, LoadContext, ModelFamily, SpeechEngine};
use crate::language::Lang;
use crate::managers::model::{EngineType, ModelInfo};

/// Id (and directory name) of the Mac voices model.
pub const MODEL_ID: &str = "apple-voices";

/// Prefix of every Mac voice id.
const PREFIX: &str = "apple:";

/// How good a Mac voice sounds, as the system grades it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Quality {
    Default,
    Enhanced,
    Premium,
}

impl Quality {
    fn tag(self) -> &'static str {
        match self {
            Quality::Default => "default",
            Quality::Enhanced => "enhanced",
            Quality::Premium => "premium",
        }
    }

    fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "default" => Some(Quality::Default),
            "enhanced" => Some(Quality::Enhanced),
            "premium" => Some(Quality::Premium),
            _ => None,
        }
    }

    /// `AVSpeechSynthesisVoiceQuality` (1 default, 2 enhanced, 3 premium).
    pub fn from_raw(raw: isize) -> Self {
        match raw {
            3 => Quality::Premium,
            2 => Quality::Enhanced,
            _ => Quality::Default,
        }
    }
}

/// A Mac voice as the system describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemVoice {
    pub identifier: String,
    pub name: String,
    /// BCP-47 locale, such as `pt-BR`.
    pub locale: String,
    pub quality: Quality,
    /// A novelty voice (Bells, Zarvox) or the person's own Personal Voice.
    pub special: bool,
}

/// A Mac voice the app reads with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppleVoice {
    pub lang: Lang,
    pub quality: Quality,
    pub identifier: String,
    pub name: String,
}

impl AppleVoice {
    /// The voice id the settings and the voice lists carry.
    pub fn id(&self) -> String {
        format!(
            "{PREFIX}{}:{}:{}:{}",
            self.lang.tag(),
            self.quality.tag(),
            self.identifier,
            self.name
        )
    }

    pub fn parse(id: &str) -> Option<Self> {
        let rest = id.strip_prefix(PREFIX)?;
        let mut parts = rest.splitn(4, ':');
        let lang = Lang::from_tag(parts.next()?)?;
        let quality = Quality::from_tag(parts.next()?)?;
        let identifier = parts.next().filter(|s| !s.is_empty())?.to_string();
        let name = parts.next().unwrap_or_default().to_string();
        Some(Self {
            lang,
            quality,
            identifier,
            name,
        })
    }
}

/// The language of a Mac voice id, `None` for any other voice.
pub fn lang_of_voice(voice: &str) -> Option<Lang> {
    AppleVoice::parse(voice).map(|v| v.lang)
}

/// What identifies a voice across system languages: the identifier of a
/// Mac voice, the id itself of any other.
pub fn voice_key(voice: &str) -> &str {
    match voice.strip_prefix(PREFIX) {
        Some(rest) => rest.split(':').nth(2).unwrap_or(voice),
        None => voice,
    }
}

/// The read language of a Mac voice's locale, when the app reads it with
/// that accent: Portuguese only from Brazil, English from the United States
/// or Britain, Chinese only in Mandarin. Other regions of a language the
/// app reads (Spanish from Mexico, French from Canada) read it as well.
pub fn lang_of_locale(locale: &str) -> Option<Lang> {
    let locale = locale.trim().replace('_', "-");
    let mut parts = locale.split('-');
    let base = parts.next()?.to_ascii_lowercase();
    let region = parts.next().map(|r| r.to_ascii_uppercase());
    match (base.as_str(), region.as_deref()) {
        ("pt", Some("BR")) => Some(Lang::PtBr),
        ("en", Some("US")) => Some(Lang::EnUs),
        ("en", Some("GB")) => Some(Lang::EnGb),
        ("zh", Some("CN" | "TW")) => Some(Lang::Zh),
        ("pt" | "en" | "zh", _) => None,
        ("es" | "fr" | "it" | "ja" | "hi", _) => Lang::from_tag(&base),
        _ => None,
    }
}

/// Whether the app offers a system voice: the current voices
/// (`com.apple.voice.*`) and the Siri voices the system lends to apps, in a
/// language the app reads, never a novelty voice, the person's own voice,
/// a "super compact" copy of a voice listed in full, or the older robotic
/// families (Eloquence, the MacinTalk voices).
fn offered(voice: &SystemVoice) -> Option<Lang> {
    if voice.special {
        return None;
    }
    let id = voice.identifier.as_str();
    let current = id.starts_with("com.apple.voice.") || id.starts_with("com.apple.siri.");
    if !current || id.contains(".super-compact.") {
        return None;
    }
    lang_of_locale(&voice.locale)
}

/// The Mac voices the app offers among `system`, best first: by language
/// in [`Lang::ALL`] order, then by quality, then by name. A Siri voice is
/// named after Siri, since the system calls it just "Voice 2".
pub fn offered_voices(system: &[SystemVoice]) -> Vec<AppleVoice> {
    let mut voices: Vec<AppleVoice> = system
        .iter()
        .filter_map(|voice| {
            let lang = offered(voice)?;
            let name = if voice.identifier.starts_with("com.apple.siri.") {
                format!("Siri {}", voice.name)
            } else {
                voice.name.clone()
            };
            Some(AppleVoice {
                lang,
                quality: voice.quality,
                identifier: voice.identifier.clone(),
                name: name.replace(':', " "),
            })
        })
        .collect();
    let order = |lang: Lang| Lang::ALL.iter().position(|l| *l == lang);
    voices.sort_by(|a, b| {
        order(a.lang)
            .cmp(&order(b.lang))
            .then_with(|| b.quality.cmp(&a.quality))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.identifier.cmp(&b.identifier))
    });
    voices.dedup_by(|a, b| a.identifier == b.identifier);
    voices
}

/// The best voice of `lang` among `voices`, the first one otherwise.
pub fn best_voice_for(voices: &[AppleVoice], lang: Lang) -> Option<&AppleVoice> {
    voices.iter().find(|v| v.lang == lang)
}

/// The rates below this one sound the same as it, or, for the Siri voices,
/// as the normal rate: the slowest a Mac voice reads, about 0.8x.
const SLOWEST_RATE: f32 = 0.3;

/// `AVSpeechUtterance.rate` for the app's speed (1.0 is normal). The rate
/// is not linear: measured on Luciana and on a Siri voice, the speed for a
/// rate, between these points, is close to a straight line.
pub fn rate_for_speed(speed: f32) -> f32 {
    // (speed, rate), measured on 03/12/2026 (macOS 27).
    const POINTS: [(f32, f32); 8] = [
        (0.82, 0.3),
        (1.0, 0.5),
        (1.3, 0.55),
        (1.6, 0.6),
        (1.86, 0.65),
        (2.15, 0.7),
        (2.8, 0.8),
        (3.4, 0.9),
    ];
    if !speed.is_finite() {
        return 0.5;
    }
    if speed <= POINTS[0].0 {
        return SLOWEST_RATE;
    }
    for pair in POINTS.windows(2) {
        let ((s0, r0), (s1, r1)) = (pair[0], pair[1]);
        if speed <= s1 {
            return r0 + (speed - s0) / (s1 - s0) * (r1 - r0);
        }
    }
    POINTS[POINTS.len() - 1].1
}

/// The Mac voices model, as listed on macOS.
pub fn model_entry() -> ModelInfo {
    ModelInfo {
        id: MODEL_ID.to_string(),
        name: "Mac voices".to_string(),
        description: "The voices installed on this Mac, no download".to_string(),
        filename: MODEL_ID.to_string(),
        url: None,
        size_mb: 0,
        is_downloaded: true,
        is_downloading: false,
        partial_size: 0,
        is_directory: false,
        engine_type: EngineType::AppleSystem,
        accuracy_score: 0.0,
        speed_score: 0.0,
        is_recommended: false,
        supported_languages: installed_languages(),
        is_custom: false,
        components: Vec::new(),
    }
}

/// The Mac voices installed now, best first, as the engine lists them.
/// `None` off macOS.
pub fn installed_voice_ids() -> Option<Vec<String>> {
    #[cfg(target_os = "macos")]
    {
        Some(
            offered_voices(&macos::system_voices())
                .iter()
                .map(AppleVoice::id)
                .collect(),
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// The model card's language tag of a read language, as the other models
/// write them (see `managers::model::kokoro_languages`).
fn card_tag(lang: Lang) -> &'static str {
    match lang {
        Lang::EnUs => "en",
        Lang::EnGb => "en-gb",
        Lang::Es => "es",
        Lang::Fr => "fr",
        Lang::Hi => "hi",
        Lang::It => "it",
        Lang::Ja => "ja",
        Lang::PtBr => "pt",
        Lang::Zh => "zh-Hans",
    }
}

/// The languages of `voices`, as the model card lists them, in
/// [`Lang::ALL`] order.
pub fn languages_of(voices: &[AppleVoice]) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for voice in voices {
        let tag = card_tag(voice.lang).to_string();
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    tags
}

/// The languages the Mac has a voice for now: what the model card offers,
/// so the Models filter agrees with what reads.
pub fn installed_languages() -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        languages_of(&offered_voices(&macos::system_voices()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

/// What `AVSpeechSynthesisMarker.byteSampleOffset` counts: bytes of the
/// float32 mono audio the synthesizer writes, so 4 per sample. Measured on
/// macOS 27.3 (Luciana and Samantha at 22050 Hz, see tests/mac_voices.rs):
/// read as bytes over 4, each word lands within 10 ms of its onset, read as
/// samples or as bytes over 2 it lands seconds late.
pub const MARKER_OFFSET_DIVISOR: u64 = 4;

/// A word marker as the synthesizer gives it: a UTF-16 range in the
/// utterance's text and `byteSampleOffset`, cumulative since the start of
/// the utterance.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WordMark {
    location: usize,
    length: usize,
    byte_offset: u64,
}

/// What the synthesizer hands a read: a piece of audio, word markers, or
/// the end.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, PartialEq)]
enum Piece {
    Audio(Vec<f32>, u32),
    Words(Vec<WordMark>),
    Done,
}

/// Punctuation the synthesizer leaves in a word's range ("Dois.",
/// "mundo,"), which the highlight leaves out.
#[cfg(any(target_os = "macos", test))]
fn is_edge_punctuation(c: char) -> bool {
    c.is_whitespace()
        || ".,;:!?…\"'“”‘’«»()[]{}¿¡。、，．！？：；「」『』（）【】《》〈〉·।॥".contains(c)
}

/// Turns one read's word markers into [`EngineWord`]s, in the order and
/// domain the engine contract asks: byte ranges of the read's text, each
/// start after the previous one, in samples of the audio handed over. A
/// word is handed over once the audio it starts in has been, and the rest
/// at the end. A marker that does not move forward (an emoji read as
/// several words repeats its range) or covers only punctuation is dropped.
#[cfg(any(target_os = "macos", test))]
struct WordTimes {
    text: String,
    index: crate::timeline::Utf16Index,
    /// Words not handed over yet, with their start in samples.
    pending: std::collections::VecDeque<(std::ops::Range<usize>, u64)>,
    /// The last word taken: its start byte and its start in samples.
    last: Option<(usize, u64)>,
    /// Samples handed over so far, and their rate.
    delivered: u64,
    rate: Option<u32>,
}

#[cfg(any(target_os = "macos", test))]
impl WordTimes {
    fn new(text: &str) -> Self {
        Self {
            text: text.to_string(),
            index: crate::timeline::Utf16Index::new(text),
            pending: std::collections::VecDeque::new(),
            last: None,
            delivered: 0,
            rate: None,
        }
    }

    /// The byte range of a marker's UTF-16 range, without the punctuation
    /// around the word. None when nothing is left.
    fn byte_range(&self, mark: &WordMark) -> Option<std::ops::Range<usize>> {
        let start = u32::try_from(mark.location).ok()?;
        let end = u32::try_from(mark.location.saturating_add(mark.length)).unwrap_or(u32::MAX);
        let (start, end) = (self.index.to_byte(start), self.index.to_byte(end));
        let word = self.text.get(start..end)?;
        let trimmed = word.trim_start_matches(is_edge_punctuation);
        let start = start + (word.len() - trimmed.len());
        let trimmed = trimmed.trim_end_matches(is_edge_punctuation);
        (!trimmed.is_empty()).then(|| start..start + trimmed.len())
    }

    fn mark(&mut self, mark: WordMark) {
        let Some(range) = self.byte_range(&mark) else {
            return;
        };
        let start = mark.byte_offset / MARKER_OFFSET_DIVISOR;
        if let Some((byte, sample)) = self.last {
            if range.start <= byte || start < sample {
                return;
            }
        }
        self.last = Some((range.start, start));
        self.pending.push_back((range, start));
    }

    /// Audio handed over: the words that start in it are ready.
    fn audio(&mut self, samples: usize, rate: u32, out: &mut impl FnMut(EngineWord)) {
        self.delivered += samples as u64;
        self.rate = Some(rate);
        self.ready(out);
    }

    /// Hands over the words whose audio has been handed over already, as a
    /// marker that comes after its audio is.
    fn ready(&mut self, out: &mut impl FnMut(EngineWord)) {
        let Some(rate) = self.rate else {
            return;
        };
        while self
            .pending
            .front()
            .is_some_and(|(_, s)| *s < self.delivered)
        {
            if let Some((text, start)) = self.pending.pop_front() {
                out(EngineWord {
                    text,
                    start,
                    end: None,
                    sample_rate: rate,
                });
            }
        }
    }

    /// The end of the read: the words left, none past the audio.
    fn finish(&mut self, out: &mut impl FnMut(EngineWord)) {
        let Some(rate) = self.rate else {
            self.pending.clear();
            return;
        };
        for (text, start) in self.pending.drain(..) {
            out(EngineWord {
                text,
                start: start.min(self.delivered),
                end: None,
                sample_rate: rate,
            });
        }
    }
}

/// Where the synthesizer's audio and its end signals go. The first end
/// (an empty buffer, the delegate's finish or cancel) closes the read and
/// lets go of the channel. Whatever comes after it is dropped.
#[cfg(any(target_os = "macos", test))]
struct Feed {
    tx: std::sync::Mutex<Option<std::sync::mpsc::Sender<Piece>>>,
}

#[cfg(any(target_os = "macos", test))]
impl Feed {
    fn new(tx: std::sync::mpsc::Sender<Piece>) -> Self {
        Self {
            tx: std::sync::Mutex::new(Some(tx)),
        }
    }

    fn sender(&self) -> std::sync::MutexGuard<'_, Option<std::sync::mpsc::Sender<Piece>>> {
        self.tx.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A piece of audio, while the read is open. An empty one is the end.
    fn audio(&self, samples: Vec<f32>, rate: u32) {
        if samples.is_empty() {
            self.end();
        } else if let Some(tx) = self.sender().as_ref() {
            let _ = tx.send(Piece::Audio(samples, rate));
        }
    }

    /// Word markers, while the read is open.
    fn words(&self, marks: Vec<WordMark>) {
        if marks.is_empty() {
            return;
        }
        if let Some(tx) = self.sender().as_ref() {
            let _ = tx.send(Piece::Words(marks));
        }
    }

    /// The end of the read: true for the first one, which closes it.
    fn end(&self) -> bool {
        match self.sender().take() {
            Some(tx) => {
                let _ = tx.send(Piece::Done);
                true
            }
            None => false,
        }
    }

    /// Lets go of the channel without an end, once the read is over.
    fn close(&self) {
        self.sender().take();
    }
}

/// Whether this build lists the Mac voices.
pub fn offered_here() -> bool {
    cfg!(target_os = "macos")
}

pub struct AppleSystem;

impl ModelFamily for AppleSystem {
    fn engine_type(&self) -> EngineType {
        EngineType::AppleSystem
    }

    fn layout(&self) -> &'static str {
        "the voices installed on a Mac"
    }

    fn detect(&self, _repo: &HfRepo) -> Vec<ModelInfo> {
        Vec::new()
    }

    #[cfg(target_os = "macos")]
    fn load(&self, _ctx: &LoadContext) -> Result<Box<dyn SpeechEngine>, String> {
        Ok(Box::new(macos::AppleEngine::new()))
    }

    #[cfg(not(target_os = "macos"))]
    fn load(&self, _ctx: &LoadContext) -> Result<Box<dyn SpeechEngine>, String> {
        Err("the Mac voices exist only on macOS".into())
    }
}

#[cfg(target_os = "macos")]
pub mod macos {
    use std::ptr::NonNull;
    use std::sync::{mpsc, Arc};
    use std::time::{Duration, Instant};

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{define_class, msg_send, sel, AllocAnyThread, ClassType, DefinedClass};
    use objc2_avf_audio::{
        AVAudioBuffer, AVAudioPCMBuffer, AVSpeechBoundary, AVSpeechSynthesisMarker,
        AVSpeechSynthesisMarkerMark, AVSpeechSynthesisVoice, AVSpeechSynthesisVoiceTraits,
        AVSpeechSynthesizer, AVSpeechSynthesizerDelegate, AVSpeechUtterance,
    };
    use objc2_foundation::{NSArray, NSString};
    use tts_rs::SynthesisResult;

    use super::{
        best_voice_for, offered_voices, rate_for_speed, AppleVoice, Feed, Piece, Quality,
        SystemVoice, WordMark, WordTimes,
    };
    use crate::model_families::openai_compatible::AudioSink;
    use crate::model_families::{
        EngineWord, SpeechEngine, StreamControl, SynthesisRequest, WordSink, WordTimingSupport,
    };

    /// Whether this Mac's synthesizer gives word markers along with the
    /// audio. The SDK marks it as macOS 13, the app's oldest, and the
    /// check stays so a system without it still reads, untimed.
    pub fn markers_supported() -> bool {
        AVSpeechSynthesizer::class()
            .responds_to(sel!(writeUtterance:toBufferCallback:toMarkerCallback:))
    }

    /// Longest wait for the next piece of audio. The first one comes in
    /// well under a second; nothing for this long means the main run loop
    /// is not running (or the voice is gone).
    const STALL: Duration = Duration::from_secs(20);

    /// The voices installed on this Mac.
    pub fn system_voices() -> Vec<SystemVoice> {
        // SAFETY: class methods and getters of AVFoundation, called with
        // valid objects.
        unsafe {
            AVSpeechSynthesisVoice::speechVoices()
                .iter()
                .map(|voice| {
                    // voiceTraits came with macOS 14. On 13 the novelty voices
                    // are the MacinTalk ones, which `offered` leaves out by
                    // identifier, and Personal Voice does not exist.
                    let traits = if voice.respondsToSelector(sel!(voiceTraits)) {
                        voice.voiceTraits()
                    } else {
                        AVSpeechSynthesisVoiceTraits::None
                    };
                    SystemVoice {
                        identifier: voice.identifier().to_string(),
                        name: voice.name().to_string(),
                        locale: voice.language().to_string(),
                        quality: Quality::from_raw(voice.quality().0),
                        special: traits.contains(AVSpeechSynthesisVoiceTraits::IsNoveltyVoice)
                            || traits.contains(AVSpeechSynthesisVoiceTraits::IsPersonalVoice),
                    }
                })
                .collect()
        }
    }

    define_class!(
        /// The delegate of one read's synthesizer: its finish or cancel ends
        /// the read, since macOS 27.3 no longer sends the empty buffer.
        // SAFETY: NSObject has no subclassing requirements, and this class
        // does not implement Drop.
        #[unsafe(super(NSObject))]
        #[name = "FazerAiReaderSpeechEnd"]
        #[ivars = Arc<Feed>]
        struct SpeechEnd;

        unsafe impl NSObjectProtocol for SpeechEnd {}

        unsafe impl AVSpeechSynthesizerDelegate for SpeechEnd {
            #[unsafe(method(speechSynthesizer:didFinishSpeechUtterance:))]
            fn did_finish(
                &self,
                _synthesizer: &AVSpeechSynthesizer,
                _utterance: &AVSpeechUtterance,
            ) {
                self.ivars().end();
            }

            #[unsafe(method(speechSynthesizer:didCancelSpeechUtterance:))]
            fn did_cancel(
                &self,
                _synthesizer: &AVSpeechSynthesizer,
                _utterance: &AVSpeechUtterance,
            ) {
                self.ivars().end();
            }
        }
    );

    impl SpeechEnd {
        fn new(feed: Arc<Feed>) -> Retained<Self> {
            let this = Self::alloc().set_ivars(feed);
            // SAFETY: NSObject's init, on a freshly allocated object.
            unsafe { msg_send![super(this), init] }
        }
    }

    /// Mono samples of a buffer: channel 0 of float or 16-bit audio.
    fn samples_of(buffer: &AVAudioBuffer) -> Option<(Vec<f32>, u32)> {
        let pcm: &AVAudioPCMBuffer = buffer.downcast_ref()?;
        // SAFETY: the buffer is valid for the callback, and its channel
        // data holds `frameLength` frames, `stride` apart.
        unsafe {
            let frames = pcm.frameLength() as usize;
            let rate = pcm.format().sampleRate().round() as u32;
            let stride = pcm.stride().max(1);
            let float = pcm.floatChannelData();
            if !float.is_null() {
                let channel = (*float).as_ptr();
                return Some((
                    (0..frames).map(|i| *channel.add(i * stride)).collect(),
                    rate,
                ));
            }
            let int16 = pcm.int16ChannelData();
            if !int16.is_null() {
                let channel = (*int16).as_ptr();
                return Some((
                    (0..frames)
                        .map(|i| f32::from(*channel.add(i * stride)) / 32768.0)
                        .collect(),
                    rate,
                ));
            }
            Some((Vec::new(), rate))
        }
    }

    /// The word markers of a marker callback, the others left out.
    fn word_marks(markers: &NSArray<AVSpeechSynthesisMarker>) -> Vec<WordMark> {
        // SAFETY: the markers are valid for the callback, and their
        // properties are plain values.
        unsafe {
            markers
                .iter()
                .filter(|m| m.mark() == AVSpeechSynthesisMarkerMark::Word)
                .map(|m| {
                    let range = m.textRange();
                    WordMark {
                        location: range.location,
                        length: range.length,
                        byte_offset: m.byteSampleOffset() as u64,
                    }
                })
                .collect()
        }
    }

    /// Reads `text` with the voice `identifier`, handing each piece of
    /// audio to `on_audio` on this thread as the system makes it. With
    /// `on_word`, and when the synthesizer gives markers, the words go to
    /// it as well (see [`WordTimes`]).
    pub fn speak(
        text: &str,
        identifier: &str,
        speed: f32,
        on_audio: &mut AudioSink<'_>,
        on_word: Option<&mut WordSink<'_>>,
        control: &StreamControl<'_>,
    ) -> Result<(), String> {
        if objc2::MainThreadMarker::new().is_some() {
            return Err("the Mac voices do not read on the main thread".into());
        }
        let (tx, rx) = mpsc::channel::<Piece>();
        let feed = Arc::new(Feed::new(tx));
        // The synthesizer is this read's own, and so is its delegate: the
        // synthesizer holds it weakly, this function keeps it alive until
        // the read is over.
        let delegate = SpeechEnd::new(Arc::clone(&feed));
        // SAFETY: AVFoundation objects made and used here, with a block
        // that lives until the synthesizer releases it.
        let synthesizer = unsafe {
            let voice =
                AVSpeechSynthesisVoice::voiceWithIdentifier(&NSString::from_str(identifier))
                    .ok_or_else(|| format!("the Mac voice {identifier} is not installed"))?;
            let utterance = AVSpeechUtterance::speechUtteranceWithString(&NSString::from_str(text));
            utterance.setVoice(Some(&voice));
            utterance.setRate(rate_for_speed(speed));
            let synthesizer: Retained<AVSpeechSynthesizer> = AVSpeechSynthesizer::new();
            synthesizer.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            let sink = Arc::clone(&feed);
            let block = RcBlock::new(move |buffer: NonNull<AVAudioBuffer>| {
                if let Some((samples, rate)) = samples_of(buffer.as_ref()) {
                    sink.audio(samples, rate);
                }
            });
            if on_word.is_some() && markers_supported() {
                let marks = Arc::clone(&feed);
                let marker_block =
                    RcBlock::new(move |markers: NonNull<NSArray<AVSpeechSynthesisMarker>>| {
                        marks.words(word_marks(markers.as_ref()));
                    });
                synthesizer.writeUtterance_toBufferCallback_toMarkerCallback(
                    &utterance,
                    RcBlock::as_ptr(&block),
                    RcBlock::as_ptr(&marker_block),
                );
            } else {
                synthesizer.writeUtterance_toBufferCallback(&utterance, RcBlock::as_ptr(&block));
            }
            synthesizer
        };
        let mut words = on_word.map(|sink| (WordTimes::new(text), sink));
        let result = receive(&rx, on_audio, words.as_mut(), control, || {
            // SAFETY: stopping a synthesizer this thread made.
            unsafe {
                synthesizer.stopSpeakingAtBoundary(AVSpeechBoundary::Immediate);
            }
        });
        // The read is over: what the synthesizer sends from now on goes
        // nowhere, and the delegate goes with this function.
        // SAFETY: clearing the delegate of a synthesizer this thread made.
        unsafe { synthesizer.setDelegate(None) };
        feed.close();
        drop(delegate);
        result
    }

    /// Hands the audio that comes through `rx` to `on_audio`, and the words
    /// to `words` once the audio they start in is handed over, until the
    /// end, a stop asked by `control` (`stop` stops the synthesizer) or a
    /// stall.
    fn receive(
        rx: &mpsc::Receiver<Piece>,
        on_audio: &mut AudioSink<'_>,
        mut words: Option<&mut (WordTimes, &mut WordSink<'_>)>,
        control: &StreamControl<'_>,
        stop: impl Fn(),
    ) -> Result<(), String> {
        let mut last = Instant::now();
        loop {
            if !(control.keep_going)() {
                stop();
                return Ok(());
            }
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(Piece::Audio(samples, rate)) => {
                    while !(control.has_room)() {
                        if !(control.keep_going)() {
                            stop();
                            return Ok(());
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    let len = samples.len();
                    on_audio(samples, rate);
                    // A stop asked while the sink took the audio leaves the
                    // words of a read that is over unsaid.
                    if !(control.keep_going)() {
                        stop();
                        return Ok(());
                    }
                    if let Some((times, sink)) = words.as_deref_mut() {
                        times.audio(len, rate, &mut |word| sink(word));
                    }
                    last = Instant::now();
                }
                Ok(Piece::Words(marks)) => {
                    if let Some((times, sink)) =
                        words.as_deref_mut().filter(|_| (control.keep_going)())
                    {
                        marks.into_iter().for_each(|mark| times.mark(mark));
                        times.ready(&mut |word| sink(word));
                    }
                }
                Ok(Piece::Done) => {
                    if let Some((times, sink)) = words.as_deref_mut() {
                        times.finish(&mut |word| sink(word));
                    }
                    return Ok(());
                }
                Err(mpsc::RecvTimeoutError::Timeout) if last.elapsed() < STALL => {}
                Err(_) => {
                    stop();
                    return Err("the Mac voice stopped answering".into());
                }
            }
        }
    }

    /// What a read with a Mac voice gave (see [`probe`]).
    pub struct Probe {
        /// The canonical tag of the language asked for (`fr` for `fr-FR`),
        /// the one the voice id carries.
        pub lang: &'static str,
        pub voice: String,
        pub samples: Vec<f32>,
        pub sample_rate: u32,
        /// How many times audio came in: more than one means it streams.
        pub pieces: usize,
        /// The words the engine reported, empty for an untimed read.
        pub words: Vec<EngineWord>,
        /// What the engine said it would report.
        pub word_timing: WordTimingSupport,
        /// [`super::MARKER_OFFSET_DIVISOR`], which the test checks.
        pub marker_offset_divisor: u64,
    }

    /// Reads `text` with the best Mac voice of `lang` through the engine
    /// the app uses, for the test that runs the main run loop
    /// (tests/mac_voices.rs). `markers: false` reads as a Mac without word
    /// markers does. Never on the main thread.
    pub fn probe(lang: &str, text: &str, markers: bool) -> Result<Probe, String> {
        let lang = crate::language::Lang::from_tag(lang).ok_or("unknown language")?;
        let mut engine = AppleEngine::new();
        engine.markers &= markers;
        let voice = best_voice_for(&engine.voices, lang)
            .map(AppleVoice::id)
            .ok_or("no Mac voice of that language is installed")?;
        let mut samples = Vec::new();
        let mut sample_rate = 0;
        let mut pieces = 0;
        let mut words = Vec::new();
        engine.synthesize_timed(
            &SynthesisRequest {
                text,
                voice: &voice,
                lang: None,
                speed: 1.0,
            },
            &mut |piece, rate| {
                pieces += 1;
                sample_rate = rate;
                samples.extend_from_slice(&piece);
            },
            &mut |word| words.push(word),
            &StreamControl::unbounded(),
        )?;
        Ok(Probe {
            lang: lang.tag(),
            voice,
            samples,
            sample_rate,
            pieces,
            words,
            word_timing: engine.word_timing(),
            marker_offset_divisor: super::MARKER_OFFSET_DIVISOR,
        })
    }

    pub struct AppleEngine {
        voices: Vec<AppleVoice>,
        /// Whether reads ask for word markers.
        markers: bool,
    }

    impl AppleEngine {
        pub fn new() -> Self {
            Self {
                voices: offered_voices(&system_voices()),
                markers: markers_supported(),
            }
        }

        /// The voice to read with: `voice` when it is installed, else the
        /// best of its language, else the first voice.
        fn resolve(&self, voice: &str) -> Result<String, String> {
            let wanted = AppleVoice::parse(voice);
            if let Some(found) = wanted.as_ref().and_then(|w| {
                self.voices
                    .iter()
                    .find(|v| v.identifier == w.identifier)
                    .or_else(|| best_voice_for(&self.voices, w.lang))
            }) {
                return Ok(found.identifier.clone());
            }
            self.voices
                .first()
                .map(|v| v.identifier.clone())
                .ok_or_else(|| "no Mac voice is installed".to_string())
        }
    }

    impl Default for AppleEngine {
        fn default() -> Self {
            Self::new()
        }
    }

    impl SpeechEngine for AppleEngine {
        fn list_voices(&self) -> Vec<String> {
            self.voices.iter().map(AppleVoice::id).collect()
        }

        fn default_voice(&self) -> String {
            best_voice_for(&self.voices, crate::language::Lang::PtBr)
                .or(self.voices.first())
                .map(AppleVoice::id)
                .unwrap_or_default()
        }

        fn streams(&self) -> bool {
            true
        }

        /// The first read loads the voice: a short one now makes it fast.
        fn warmup(&mut self) {
            let voice = self.default_voice();
            if !voice.is_empty() {
                let _ = self.synthesize("Olá.", &voice, 1.0);
            }
        }

        fn synthesize(
            &mut self,
            text: &str,
            voice: &str,
            speed: f32,
        ) -> Result<SynthesisResult, String> {
            let mut samples = Vec::new();
            let mut sample_rate = 0;
            self.synthesize_streaming(
                text,
                voice,
                speed,
                &mut |piece, rate| {
                    sample_rate = rate;
                    samples.extend_from_slice(&piece);
                },
                &StreamControl::unbounded(),
            )?;
            Ok(SynthesisResult {
                samples,
                sample_rate,
            })
        }

        fn synthesize_streaming(
            &mut self,
            text: &str,
            voice: &str,
            speed: f32,
            on_audio: &mut AudioSink<'_>,
            control: &StreamControl<'_>,
        ) -> Result<(), String> {
            // The system's voices change while the app runs: a voice
            // downloaded after the load is one a read can choose.
            self.voices = offered_voices(&system_voices());
            let identifier = self.resolve(voice)?;
            speak(text, &identifier, speed, on_audio, None, control)
        }

        fn word_timing(&self) -> WordTimingSupport {
            if self.markers {
                WordTimingSupport::WithAudio
            } else {
                WordTimingSupport::None
            }
        }

        /// Reads with the word markers when the system gives them. A Mac
        /// voice does not phonemize, so `req.lang` changes nothing but the
        /// delivery: with it, the audio goes over at once at the end, as
        /// [`SpeechEngine::synthesize_in`] has always given it.
        fn synthesize_timed(
            &mut self,
            req: &SynthesisRequest<'_>,
            on_audio: &mut AudioSink<'_>,
            on_word: &mut WordSink<'_>,
            control: &StreamControl<'_>,
        ) -> Result<(), String> {
            self.voices = offered_voices(&system_voices());
            let identifier = self.resolve(req.voice)?;
            let on_word = self.markers.then_some(on_word);
            if req.lang.is_none() {
                return speak(req.text, &identifier, req.speed, on_audio, on_word, control);
            }
            let mut samples = Vec::new();
            let mut sample_rate = 0;
            let mut words = Vec::new();
            speak(
                req.text,
                &identifier,
                req.speed,
                &mut |piece, rate| {
                    sample_rate = rate;
                    samples.extend_from_slice(&piece);
                },
                on_word.is_some().then_some(&mut |word| words.push(word)),
                control,
            )?;
            // A stopped read hands over nothing it gathered.
            if !(control.keep_going)() {
                return Ok(());
            }
            if !samples.is_empty() {
                on_audio(samples, sample_rate);
            }
            if (control.keep_going)() {
                words.into_iter().for_each(on_word.unwrap_or(&mut |_| {}));
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system(identifier: &str, name: &str, locale: &str, quality: Quality) -> SystemVoice {
        SystemVoice {
            identifier: identifier.into(),
            name: name.into(),
            locale: locale.into(),
            quality,
            special: false,
        }
    }

    #[test]
    fn a_voice_id_round_trips_and_keeps_its_language() {
        let voice = AppleVoice {
            lang: Lang::PtBr,
            quality: Quality::Enhanced,
            identifier: "com.apple.voice.enhanced.pt-BR.Luciana".into(),
            name: "Luciana".into(),
        };
        let id = voice.id();
        assert_eq!(
            id,
            "apple:pt-BR:enhanced:com.apple.voice.enhanced.pt-BR.Luciana:Luciana"
        );
        assert_eq!(AppleVoice::parse(&id), Some(voice));
        assert_eq!(lang_of_voice(&id), Some(Lang::PtBr));
        assert_eq!(lang_of_voice("pf_dora"), None);
        assert_eq!(AppleVoice::parse("apple:pt-BR:enhanced::x"), None);
        assert_eq!(AppleVoice::parse("apple:xx:enhanced:id:x"), None);
    }

    #[test]
    fn a_voice_is_the_same_whatever_its_name() {
        let pt = "apple:pt-BR:enhanced:com.apple.siri.natural.Sandra:Siri Voz 2";
        let en = "apple:pt-BR:enhanced:com.apple.siri.natural.Sandra:Siri Voice 2";
        assert_eq!(voice_key(pt), voice_key(en));
        assert_eq!(voice_key(pt), "com.apple.siri.natural.Sandra");
        assert_eq!(voice_key("pf_dora"), "pf_dora");
    }

    #[test]
    fn only_the_accents_the_app_reads_are_placed() {
        assert_eq!(lang_of_locale("pt-BR"), Some(Lang::PtBr));
        assert_eq!(lang_of_locale("pt-PT"), None);
        assert_eq!(lang_of_locale("en-US"), Some(Lang::EnUs));
        assert_eq!(lang_of_locale("en_GB"), Some(Lang::EnGb));
        assert_eq!(lang_of_locale("en-IN"), None);
        assert_eq!(lang_of_locale("es-MX"), Some(Lang::Es));
        assert_eq!(lang_of_locale("fr-CA"), Some(Lang::Fr));
        assert_eq!(lang_of_locale("zh-CN"), Some(Lang::Zh));
        assert_eq!(lang_of_locale("zh-HK"), None);
        assert_eq!(lang_of_locale("ja-JP"), Some(Lang::Ja));
        assert_eq!(lang_of_locale("kk-KZ"), None);
    }

    #[test]
    fn novelty_old_and_super_compact_voices_are_left_out() {
        let mut novelty = system(
            "com.apple.voice.compact.en-US.Bells",
            "Bells",
            "en-US",
            Quality::Default,
        );
        novelty.special = true;
        let voices = offered_voices(&[
            system(
                "com.apple.eloquence.pt-BR.Eddy",
                "Eddy",
                "pt-BR",
                Quality::Default,
            ),
            system(
                "com.apple.speech.synthesis.voice.Fred",
                "Fred",
                "en-US",
                Quality::Default,
            ),
            system(
                "com.apple.voice.super-compact.pt-BR.Luciana",
                "Luciana",
                "pt-BR",
                Quality::Default,
            ),
            system("com.apple.voice.Aman", "Aman", "en-IN", Quality::Default),
            novelty,
            system(
                "com.apple.voice.compact.pt-BR.Luciana",
                "Luciana",
                "pt-BR",
                Quality::Default,
            ),
        ]);
        let ids: Vec<_> = voices.iter().map(|v| v.identifier.as_str()).collect();
        assert_eq!(ids, ["com.apple.voice.compact.pt-BR.Luciana"]);
    }

    #[test]
    fn voices_come_by_language_then_best_first() {
        let voices = offered_voices(&[
            system(
                "com.apple.voice.compact.en-US.Samantha",
                "Samantha",
                "en-US",
                Quality::Default,
            ),
            system(
                "com.apple.voice.compact.pt-BR.Luciana",
                "Luciana",
                "pt-BR",
                Quality::Default,
            ),
            system(
                "com.apple.siri.natural.Sandra",
                "Voz 2",
                "pt-BR",
                Quality::Enhanced,
            ),
            system(
                "com.apple.voice.premium.pt-BR.Luciana",
                "Luciana",
                "pt-BR",
                Quality::Premium,
            ),
        ]);
        let names: Vec<_> = voices
            .iter()
            .map(|v| (v.lang, v.quality, v.name.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                (Lang::PtBr, Quality::Premium, "Luciana"),
                (Lang::PtBr, Quality::Enhanced, "Siri Voz 2"),
                (Lang::PtBr, Quality::Default, "Luciana"),
                (Lang::EnUs, Quality::Default, "Samantha"),
            ]
        );
        assert_eq!(
            best_voice_for(&voices, Lang::EnUs).unwrap().name,
            "Samantha"
        );
        assert_eq!(
            best_voice_for(&voices, Lang::PtBr).unwrap().quality,
            Quality::Premium
        );
        assert!(best_voice_for(&voices, Lang::Ja).is_none());
    }

    #[test]
    fn the_card_lists_only_the_languages_with_a_voice() {
        let voices = offered_voices(&[
            system(
                "com.apple.voice.compact.en-US.Samantha",
                "Samantha",
                "en-US",
                Quality::Default,
            ),
            system(
                "com.apple.voice.compact.pt-BR.Luciana",
                "Luciana",
                "pt-BR",
                Quality::Default,
            ),
            system(
                "com.apple.voice.premium.pt-BR.Luciana",
                "Luciana",
                "pt-BR",
                Quality::Premium,
            ),
            system(
                "com.apple.voice.compact.zh-CN.Tingting",
                "Tingting",
                "zh-CN",
                Quality::Default,
            ),
        ]);
        assert_eq!(languages_of(&voices), ["pt", "en", "zh-Hans"]);
        assert!(languages_of(&[]).is_empty());
    }

    #[test]
    fn the_speed_maps_to_the_measured_rates() {
        assert_eq!(rate_for_speed(1.0), 0.5);
        assert_eq!(rate_for_speed(0.5), SLOWEST_RATE);
        assert_eq!(rate_for_speed(0.75), SLOWEST_RATE);
        assert!((rate_for_speed(1.6) - 0.6).abs() < 1e-6);
        let two = rate_for_speed(2.0);
        assert!(two > 0.65 && two < 0.7, "{two}");
        assert_eq!(rate_for_speed(10.0), 0.9);
        assert_eq!(rate_for_speed(f32::NAN), 0.5);
        let mut previous = 0.0;
        for step in 0..=40 {
            let rate = rate_for_speed(0.5 + step as f32 * 0.05);
            assert!(
                rate >= previous,
                "the rate never goes down as speed goes up"
            );
            previous = rate;
        }
    }

    #[test]
    fn the_first_end_closes_the_read_and_the_rest_is_dropped() {
        let (tx, rx) = std::sync::mpsc::channel();
        let feed = Feed::new(tx);
        feed.audio(vec![0.5, -0.5], 22_050);
        // macOS 27.3: the delegate's finish, then nothing.
        assert!(feed.end());
        // An older macOS would also send the empty buffer, and a cancel can
        // follow a finish: neither ends the read twice.
        feed.audio(Vec::new(), 22_050);
        assert!(!feed.end());
        feed.audio(vec![0.1], 22_050);
        let got: Vec<Piece> = rx.try_iter().collect();
        assert_eq!(got, [Piece::Audio(vec![0.5, -0.5], 22_050), Piece::Done]);
        assert!(
            matches!(
                rx.try_recv(),
                Err(std::sync::mpsc::TryRecvError::Disconnected)
            ),
            "the end lets go of the channel"
        );
    }

    #[test]
    fn the_empty_buffer_still_ends_a_read_on_older_macos() {
        let (tx, rx) = std::sync::mpsc::channel();
        let feed = Feed::new(tx);
        feed.audio(vec![0.25], 16_000);
        feed.audio(Vec::new(), 16_000);
        assert!(!feed.end(), "the delegate's finish after it is ignored");
        let got: Vec<Piece> = rx.try_iter().collect();
        assert_eq!(got, [Piece::Audio(vec![0.25], 16_000), Piece::Done]);
    }

    #[test]
    fn closing_a_read_lets_go_of_the_channel_without_an_end() {
        let (tx, rx) = std::sync::mpsc::channel();
        let feed = Feed::new(tx);
        feed.close();
        assert!(!feed.end());
        assert!(matches!(
            rx.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        ));
    }

    fn mark(location: usize, length: usize, byte_offset: u64) -> WordMark {
        WordMark {
            location,
            length,
            byte_offset,
        }
    }

    /// The words `marks` give, with the audio handed over in one piece of
    /// `samples` at 22050 Hz.
    fn words_of(text: &str, marks: &[WordMark], samples: usize) -> Vec<(String, u64)> {
        let mut times = WordTimes::new(text);
        marks.iter().for_each(|m| times.mark(*m));
        let mut got = Vec::new();
        times.audio(samples, 22_050, &mut |w| got.push(w));
        times.finish(&mut |w| got.push(w));
        got.into_iter()
            .map(|w| {
                assert_eq!(w.sample_rate, 22_050);
                assert_eq!(w.end, None, "a Mac voice only knows the start");
                (text[w.text].to_string(), w.start)
            })
            .collect()
    }

    #[test]
    fn utf16_ranges_become_byte_ranges_with_accents_and_emoji() {
        // As macOS 27.3 marks it: UTF-16 ranges with the punctuation, the
        // emoji twice (read as several words), byte offsets of float32.
        let text = "Olá 😀 mundo, ação é já.";
        let got = words_of(
            text,
            &[
                mark(0, 3, 0),
                mark(4, 2, 24_640),
                mark(4, 2, 62_480),
                mark(7, 6, 120_560),
                mark(14, 4, 172_480),
                mark(19, 1, 209_440),
                mark(21, 3, 220_000),
            ],
            60_000,
        );
        assert_eq!(
            got,
            [
                ("Olá".to_string(), 0),
                ("😀".to_string(), 6_160),
                ("mundo".to_string(), 30_140),
                ("ação".to_string(), 43_120),
                ("é".to_string(), 52_360),
                ("já".to_string(), 55_000),
            ]
        );
    }

    #[test]
    fn a_block_the_voice_reads_as_one_word_stays_whole() {
        // The voice gives a number with its unit (or a money amount) as one
        // word, spaces included.
        let text = "Corre a 10 km/h às 14h30, Dr. Silva.";
        let got = words_of(
            text,
            &[
                mark(0, 5, 0),
                mark(6, 1, 20_000),
                mark(8, 7, 34_320),
                mark(16, 2, 230_120),
                mark(19, 5, 244_200),
                // A lone comma, then a word at the same offset.
                mark(24, 1, 370_040),
                mark(26, 3, 370_040),
                mark(30, 6, 409_640),
            ],
            200_000,
        );
        let words: Vec<_> = got.iter().map(|(w, _)| w.as_str()).collect();
        assert_eq!(
            words,
            ["Corre", "a", "10 km/h", "às", "14h30", "Dr", "Silva"]
        );
        let starts: Vec<_> = got.iter().map(|(_, s)| *s).collect();
        assert!(starts.windows(2).all(|p| p[0] < p[1]), "{starts:?}");
    }

    #[test]
    fn cjk_and_hindi_punctuation_is_left_out() {
        // UTF-16: "世界。" is 0..3, "你好，" is 3..6, "。" alone at 6,
        // "नमस्ते।" is 7..14.
        let text = "世界。你好，。नमस्ते।";
        let got = words_of(
            text,
            &[
                mark(0, 3, 0),
                mark(3, 3, 4_000),
                mark(6, 1, 8_000),
                mark(7, 7, 12_000),
            ],
            10_000,
        );
        let words: Vec<_> = got.iter().map(|(w, _)| w.as_str()).collect();
        assert_eq!(words, ["世界", "你好", "नमस्ते"]);
    }

    #[test]
    fn a_word_waits_for_the_audio_it_starts_in() {
        let text = "Um. Dois. Três. Quatro.";
        let mut times = WordTimes::new(text);
        let mut got = Vec::new();
        // The markers come before the audio they cover.
        times.mark(mark(0, 3, 0));
        times.mark(mark(4, 5, 43_120));
        times.audio(10_000, 22_050, &mut |w| got.push(w));
        assert_eq!(got.len(), 1, "only the first word started");
        times.audio(1_000, 22_050, &mut |w| got.push(w));
        assert_eq!(got.len(), 2, "Dois starts at 10780");
        assert_eq!((got[1].text.clone(), got[1].start), (4..8, 10_780));
        // A marker for audio already handed over is ready at once, and a
        // lone period is no word.
        times.mark(mark(9, 1, 40_000));
        times.mark(mark(10, 5, 43_600));
        times.ready(&mut |w| got.push(w));
        assert_eq!(got.len(), 3);
        assert_eq!((got[2].text.clone(), got[2].start), (10..15, 10_900));
        // A marker past the audio, then the end: it closes on the audio.
        times.mark(mark(16, 7, 1_000_000));
        times.finish(&mut |w| got.push(w));
        assert_eq!((got[3].text.clone(), got[3].start), (17..23, 11_000));
    }

    #[test]
    fn markers_out_of_range_or_without_audio_give_no_word() {
        let text = "Um.";
        // Past the end, and a range that is only punctuation.
        assert!(words_of(text, &[mark(9, 3, 0), mark(2, 1, 0)], 100).is_empty());
        // An end past the text closes at the end of the text.
        assert_eq!(
            words_of(text, &[mark(0, 40, 0)], 100),
            [("Um".to_string(), 0)]
        );
        // No audio at all: no rate, no word.
        let mut times = WordTimes::new(text);
        times.mark(mark(0, 3, 0));
        let mut got = Vec::new();
        times.finish(&mut |w| got.push(w));
        assert!(got.is_empty());
    }

    #[test]
    fn word_markers_go_through_the_feed_until_the_end() {
        let (tx, rx) = std::sync::mpsc::channel();
        let feed = Feed::new(tx);
        feed.words(Vec::new());
        feed.words(vec![mark(0, 2, 0)]);
        feed.audio(vec![0.5], 22_050);
        assert!(feed.end());
        feed.words(vec![mark(3, 2, 8)]);
        let got: Vec<Piece> = rx.try_iter().collect();
        assert_eq!(
            got,
            [
                Piece::Words(vec![mark(0, 2, 0)]),
                Piece::Audio(vec![0.5], 22_050),
                Piece::Done
            ]
        );
    }

    #[test]
    fn the_model_is_offered_on_macos_only_and_never_downloads() {
        let entry = model_entry();
        assert_eq!(entry.engine_type, EngineType::AppleSystem);
        assert!(entry.is_downloaded && entry.components.is_empty() && entry.size_mb == 0);
        assert!(!entry.engine_type.is_remote());
        assert_eq!(offered_here(), cfg!(target_os = "macos"));
    }
}
