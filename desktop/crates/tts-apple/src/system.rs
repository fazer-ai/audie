//! `AVSpeechSynthesizer`, with nothing decided here.
#![allow(
    unsafe_code,
    reason = "AVFAudio is Objective-C, and objc2 marks every call to it as unsafe"
)]

use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use audie_speech::SpeechError;
use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{
    AllocAnyThread, ClassType, DefinedClass, MainThreadMarker, define_class, msg_send, sel,
};
use objc2_avf_audio::{
    AVAudioBuffer, AVAudioPCMBuffer, AVSpeechBoundary, AVSpeechSynthesisMarker,
    AVSpeechSynthesisMarkerMark, AVSpeechSynthesisVoice, AVSpeechSynthesisVoiceQuality,
    AVSpeechSynthesisVoiceTraits, AVSpeechSynthesizer, AVSpeechSynthesizerDelegate,
    AVSpeechUtterance,
};
use objc2_foundation::{NSArray, NSString};

use crate::feed::{Feed, Marker, Piece};
use crate::voices::{Listed, Quality, Voice};

/// Every voice installed, as the system lists them.
pub(crate) fn voices() -> Vec<Listed> {
    // A thread of ours has no pool, and what the system autoreleases would stay until it ends.
    autoreleasepool(|_| {
        // SAFETY: a class method without arguments, that any thread may call.
        let voices = unsafe { AVSpeechSynthesisVoice::speechVoices() };
        voices.iter().map(|voice| listed(&voice)).collect()
    })
}

fn listed(voice: &AVSpeechSynthesisVoice) -> Listed {
    // SAFETY: a getter of a value that does not change.
    let id = unsafe { voice.identifier() };
    // SAFETY: as above.
    let name = unsafe { voice.name() };
    // SAFETY: as above.
    let language = unsafe { voice.language() };
    // SAFETY: as above.
    let quality = match unsafe { voice.quality() } {
        AVSpeechSynthesisVoiceQuality::Premium => Quality::Premium,
        AVSpeechSynthesisVoiceQuality::Enhanced => Quality::Enhanced,
        _ => Quality::Basic,
    };
    Listed {
        voice: Voice {
            id: id.to_string(),
            name: name.to_string(),
            language: language.to_string(),
            quality,
        },
        special: is_special(voice),
    }
}

fn is_special(voice: &AVSpeechSynthesisVoice) -> bool {
    // The traits came with macOS 14. Before it there is no Personal Voice, and the identifier alone
    // tells the novelty voices.
    if !voice.respondsToSelector(sel!(voiceTraits)) {
        return false;
    }
    // SAFETY: the getter exists, as checked above.
    let traits = unsafe { voice.voiceTraits() };
    traits.intersects(
        AVSpeechSynthesisVoiceTraits::IsNoveltyVoice
            | AVSpeechSynthesisVoiceTraits::IsPersonalVoice,
    )
}

/// Whether the system says when each word is spoken. It came with macOS 13, and a system without it
/// still reads.
pub(crate) fn gives_markers() -> bool {
    AVSpeechSynthesizer::class()
        .responds_to(sel!(writeUtterance:toBufferCallback:toMarkerCallback:))
}

/// One read being written. Dropping it stops the voice.
pub(crate) struct Reading {
    synthesizer: Retained<AVSpeechSynthesizer>,
    /// The synthesizer holds its delegate weakly.
    _delegate: Retained<EndListener>,
    pieces: Receiver<Piece>,
}

impl Reading {
    pub(crate) fn start(text: &str, voice: &str, rate: f32) -> Result<Self, SpeechError> {
        if MainThreadMarker::new().is_some() {
            return Err(SpeechError::Failed {
                detail: "a Mac voice cannot read on the main thread, where its sound arrives"
                    .into(),
            });
        }
        autoreleasepool(|_| {
            let utterance = utterance(text, voice, rate)?;
            let (feed, pieces) = Feed::new();
            let feed = Arc::new(feed);
            let delegate = EndListener::new(Arc::clone(&feed));
            // SAFETY: a plain constructor.
            let synthesizer = unsafe { AVSpeechSynthesizer::new() };
            // SAFETY: the delegate lives as long as the reading, which clears it at the end.
            unsafe { synthesizer.setDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
            write(&synthesizer, &utterance, &feed);
            Ok(Self {
                synthesizer,
                _delegate: delegate,
                pieces,
            })
        })
    }

    pub(crate) fn next(&self, limit: Duration) -> Result<Piece, RecvTimeoutError> {
        self.pieces.recv_timeout(limit)
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        // SAFETY: the synthesizer is alive, and no delegate is a value it takes.
        unsafe { self.synthesizer.setDelegate(None) };
        // SAFETY: the synthesizer is alive. After the end of the read it does nothing.
        unsafe {
            self.synthesizer
                .stopSpeakingAtBoundary(AVSpeechBoundary::Immediate)
        };
    }
}

fn utterance(
    text: &str,
    voice: &str,
    rate: f32,
) -> Result<Retained<AVSpeechUtterance>, SpeechError> {
    // SAFETY: a lookup by identifier, which gives none for an unknown one.
    let found = unsafe { AVSpeechSynthesisVoice::voiceWithIdentifier(&NSString::from_str(voice)) }
        .ok_or_else(|| SpeechError::UnknownVoice {
            voice: voice.to_owned(),
        })?;
    // SAFETY: a plain constructor, which copies the text.
    let utterance =
        unsafe { AVSpeechUtterance::speechUtteranceWithString(&NSString::from_str(text)) };
    // SAFETY: the utterance is not in use yet.
    unsafe { utterance.setVoice(Some(&found)) };
    // SAFETY: as above, and the rate is within the limits of the system.
    unsafe { utterance.setRate(rate) };
    Ok(utterance)
}

/// Starts writing into buffers, which never plays. The callbacks run on the main thread.
fn write(synthesizer: &AVSpeechSynthesizer, utterance: &AVSpeechUtterance, feed: &Arc<Feed>) {
    let sound = {
        let feed = Arc::clone(feed);
        RcBlock::new(move |buffer: NonNull<AVAudioBuffer>| {
            // SAFETY: the system keeps the buffer valid during the callback.
            forward_sound(unsafe { buffer.as_ref() }, &feed);
        })
    };
    if !gives_markers() {
        // SAFETY: the block holds an `Arc` to a `Sync` value, so it may run on another thread, and
        // the synthesizer copies it.
        unsafe { synthesizer.writeUtterance_toBufferCallback(utterance, RcBlock::as_ptr(&sound)) };
        return;
    }
    let words = {
        let feed = Arc::clone(feed);
        RcBlock::new(move |markers: NonNull<NSArray<AVSpeechSynthesisMarker>>| {
            // SAFETY: the system keeps the array valid during the callback.
            let markers = unsafe { markers.as_ref() };
            feed.words(markers.iter().filter_map(|m| word_marker(&m)).collect());
        })
    };
    // SAFETY: as for the write without markers, for both blocks.
    unsafe {
        synthesizer.writeUtterance_toBufferCallback_toMarkerCallback(
            utterance,
            RcBlock::as_ptr(&sound),
            RcBlock::as_ptr(&words),
        );
    }
}

fn forward_sound(buffer: &AVAudioBuffer, feed: &Feed) {
    let Some(pcm) = buffer.downcast_ref::<AVAudioPCMBuffer>() else {
        return feed.unknown_format();
    };
    // SAFETY: a getter of a value that does not change during the callback.
    let format = unsafe { pcm.format() };
    // SAFETY: as above.
    let rate = unsafe { format.sampleRate() }.round() as u32;
    // SAFETY: as above.
    let frames = unsafe { pcm.frameLength() } as usize;
    // SAFETY: as above.
    let stride = unsafe { pcm.stride() };
    // SAFETY: as above.
    let float = unsafe { pcm.floatChannelData() };
    // SAFETY: as above.
    let int16 = unsafe { pcm.int16ChannelData() };
    // SAFETY: the pointer comes from a live buffer, with its own frame count and stride.
    if let Some(samples) = unsafe { first_channel(float, frames, stride) } {
        feed.sound(samples, rate);
    // SAFETY: as above.
    } else if let Some(samples) = unsafe { first_channel::<i16>(int16, frames, stride) } {
        let samples = samples.into_iter().map(|s| f32::from(s) / 32_768.0);
        feed.sound(samples.collect(), rate);
    } else if frames == 0 {
        feed.end();
    } else {
        feed.unknown_format();
    }
}

/// The samples of the first channel, or none when the buffer holds another type of sample.
///
/// # Safety
///
/// `channels` is null or points to the channels of a live buffer, each with `frames` samples `stride`
/// apart.
unsafe fn first_channel<T: Copy>(
    channels: *mut NonNull<T>,
    frames: usize,
    stride: usize,
) -> Option<Vec<T>> {
    let channels = NonNull::new(channels)?;
    if frames == 0 {
        return Some(Vec::new());
    }
    // SAFETY: a buffer has at least one channel.
    let first = unsafe { channels.read() };
    let stride = stride.max(1);
    // SAFETY: the first and the last of `frames` samples are in the channel, `stride` apart.
    let samples = unsafe { std::slice::from_raw_parts(first.as_ptr(), (frames - 1) * stride + 1) };
    Some(samples.iter().step_by(stride).copied().collect())
}

/// None for a marker of something else, such as a sentence.
fn word_marker(marker: &AVSpeechSynthesisMarker) -> Option<Marker> {
    // SAFETY: a getter of a value that does not change.
    if unsafe { marker.mark() } != AVSpeechSynthesisMarkerMark::Word {
        return None;
    }
    // SAFETY: as above.
    let range = unsafe { marker.textRange() };
    // SAFETY: as above.
    let byte_offset = unsafe { marker.byteSampleOffset() } as u64;
    Some(Marker {
        start: range.location,
        len: range.length,
        byte_offset,
    })
}

define_class!(
    /// The delegate of one read: macOS 27.3 says the end only here.
    // SAFETY: NSObject asks nothing of a subclass, and this one does not implement Drop.
    #[unsafe(super(NSObject))]
    #[name = "FazerAiAudieSpeechEnd"]
    #[ivars = Arc<Feed>]
    struct EndListener;

    // SAFETY: NSObject implements it.
    unsafe impl NSObjectProtocol for EndListener {}

    // SAFETY: the signatures are the ones of the protocol.
    unsafe impl AVSpeechSynthesizerDelegate for EndListener {
        #[unsafe(method(speechSynthesizer:didFinishSpeechUtterance:))]
        fn did_finish(&self, _: &AVSpeechSynthesizer, _: &AVSpeechUtterance) {
            self.ivars().end();
        }

        #[unsafe(method(speechSynthesizer:didCancelSpeechUtterance:))]
        fn did_cancel(&self, _: &AVSpeechSynthesizer, _: &AVSpeechUtterance) {
            self.ivars().end();
        }
    }
);

impl EndListener {
    fn new(feed: Arc<Feed>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(feed);
        // SAFETY: the `init` of NSObject, on an object just allocated.
        unsafe { msg_send![super(this), init] }
    }
}
