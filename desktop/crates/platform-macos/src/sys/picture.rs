#![allow(unsafe_code, reason = "Vision is generated without safety notes")]

use std::ops::Range;

use audie_platform::PlatformError;
use audie_platform::picture::{Line, Word};
use audie_user_text::UserText;
use objc2::AnyThread as _;
use objc2::available;
use objc2::msg_send;
use objc2::rc::{Retained, autoreleasepool};
use objc2_core_foundation::CGRect;
use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSLocale, NSRange, NSString};
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRecognizedText, VNRectangleObservation,
    VNRequest, VNRequestTextRecognitionLevel,
};

/// The lines written in a PNG, in the order Vision reads them, which knows about columns. It works on
/// this Mac, with no network.
pub(crate) fn lines(png: &[u8]) -> Result<Vec<Line>, PlatformError> {
    let (width, height) = size(png).ok_or_else(|| PlatformError::Failed {
        detail: "the picture is not a PNG".to_owned(),
    })?;
    // macOS 27 reads the whole picture well, and there the crop can lose a cell near the edge.
    let cropped = if available!(macos = 27.0) {
        None
    } else {
        crate::crop::cropped(png)
    };
    let (png, left, top) = match &cropped {
        Some(part) => (part.png.as_slice(), part.left as f64, part.top as f64),
        None => (png, 0.0, 0.0),
    };
    let (width, height) = size(png).unwrap_or((width, height));
    autoreleasepool(|_| {
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        request.setUsesLanguageCorrection(true);
        // The text may be in any language, whatever the ones of the person are.
        request.setAutomaticallyDetectsLanguage(true);
        let languages = languages(&request)?;
        request.setRecognitionLanguages(&languages);
        let handler = VNImageRequestHandler::initWithData_options(
            VNImageRequestHandler::alloc(),
            &NSData::with_bytes(png),
            &NSDictionary::new(),
        );
        let asked: &VNRequest = &request;
        handler
            .performRequests_error(&NSArray::from_slice(&[asked]))
            .map_err(|error| failed(&error))?;
        let found = request.results().map(|found| found.to_vec());
        let lines = found.unwrap_or_default().into_iter().filter_map(|line| {
            let read = line.topCandidates(1).firstObject()?;
            let text = read.string().to_string();
            // SAFETY: it only reads where the line is.
            let place = unsafe { line.boundingBox() };
            let mut line = Line {
                text: UserText::default(),
                left: left + place.origin.x * width,
                // Vision counts from the bottom.
                top: top + (1.0 - place.origin.y - place.size.height) * height,
                width: place.size.width * width,
                height: place.size.height * height,
                words: Vec::new(),
            };
            let words = ranges(&text).filter_map(|(range, units)| {
                let place = place_of(&read, units)?;
                Some(Word {
                    range,
                    left: left + place.origin.x * width,
                    top: top + (1.0 - place.origin.y - place.size.height) * height,
                    width: place.size.width * width,
                    height: place.size.height * height,
                })
            });
            line.words = crate::words::sure(words.collect(), &line, &text);
            line.text = UserText::new(text);
            Some(line)
        });
        Ok(lines.collect())
    })
}

/// Where a part of a line is, in parts of the picture from its bottom left. The bindings leave this
/// call of Vision out.
fn place_of(read: &VNRecognizedText, units: NSRange) -> Option<CGRect> {
    // SAFETY: the signature is the one in the header, and the range is one of the text of `read`.
    let place: Result<Retained<VNRectangleObservation>, Retained<NSError>> =
        unsafe { msg_send![read, boundingBoxForRange: units, error: _] };
    // SAFETY: it only reads where the word is.
    place.ok().map(|place| unsafe { place.boundingBox() })
}

/// Each word of a line, in bytes and as Vision takes it.
fn ranges(text: &str) -> impl Iterator<Item = (Range<usize>, NSRange)> {
    text.split_whitespace().map(|word| {
        let start = word.as_ptr() as usize - text.as_ptr() as usize;
        let units = |text: &str| text.encode_utf16().count();
        let range = NSRange::new(units(&text[..start]), units(word));
        (start..start + word.len(), range)
    })
}

/// The languages of the person that Vision knows, in their order, and then English.
fn languages(
    request: &VNRecognizeTextRequest,
) -> Result<Retained<NSArray<NSString>>, PlatformError> {
    // SAFETY: it only reads what this version of macOS knows.
    let known = unsafe { request.supportedRecognitionLanguagesAndReturnError() }
        .map_err(|error| failed(&error))?;
    let known: Vec<String> = known.iter().map(|tag| tag.to_string()).collect();
    let mut wanted: Vec<&str> = Vec::new();
    let own: Vec<String> = NSLocale::preferredLanguages()
        .iter()
        .map(|tag| tag.to_string())
        .collect();
    for tag in own.iter().map(String::as_str).chain(["en-US"]) {
        let language = |tag: &str| tag.split('-').next().map(str::to_owned);
        let same = known
            .iter()
            .filter(|known| {
                tag.strip_prefix(known.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
            })
            .max_by_key(|known| known.len())
            .or_else(|| known.iter().find(|known| language(known) == language(tag)));
        if let Some(same) = same.filter(|same| !wanted.contains(&same.as_str())) {
            wanted.push(same);
        }
    }
    let wanted: Vec<_> = wanted.into_iter().map(NSString::from_str).collect();
    Ok(NSArray::from_retained_slice(&wanted))
}

/// The first part of a PNG has its size.
fn size(png: &[u8]) -> Option<(f64, f64)> {
    let part = |at: usize| Some(u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?));
    let is_png = png.starts_with(b"\x89PNG\r\n\x1a\n");
    is_png.then_some(())?;
    Some((part(16)?.into(), part(20)?.into()))
}

fn failed(error: &NSError) -> PlatformError {
    PlatformError::Failed {
        detail: format!("Vision failed with code {}", error.code()),
    }
}
