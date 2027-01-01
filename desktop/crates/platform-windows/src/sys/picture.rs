//! The text recognition of Windows, which works on this computer and needs no package.

use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use audie_platform::PlatformError;
use audie_platform::picture::Line;
use audie_user_text::UserText;
use windows::Foundation::Rect;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::{OcrEngine, OcrLine};
use windows::Storage::Streams::DataWriter;
use windows::core::Result;

use super::com::Apartment;
use super::failed;
use crate::missed::{self, Word};
use crate::picture::{Picture, Readings};

/// How soon a stop is noticed.
const LOOK: Duration = Duration::from_millis(30);

/// The lines written in `picture`, in the order Windows reads them, which knows about columns.
/// `None` after a stop.
pub(crate) fn lines(
    picture: &Picture,
    is_cancelled: &dyn Fn() -> bool,
) -> std::result::Result<Option<Vec<Line>>, PlatformError> {
    let failed = |error| failed("the picture was not read", &error);
    let _com = Apartment::multithreaded();
    let picture = picture.with_margin();
    let drawn = bitmap(&picture).map_err(failed)?;
    let mut doubted = None;
    let mut readings = Readings::default();
    for engine in engines().map_err(failed)? {
        let Some(found) = read(&engine, &drawn, is_cancelled).map_err(failed)? else {
            return Ok(None);
        };
        let lines = found.iter().map(line).collect::<Result<_>>();
        let lines = lines.map_err(failed)?;
        let tag = engine
            .RecognizerLanguage()
            .and_then(|language| language.LanguageTag())
            .map_err(failed)?;
        if let Some(lines) = readings.settle(&tag.to_string_lossy(), lines) {
            return Ok(Some(with_missed(&engine, &picture, lines, is_cancelled)));
        }
        tracing::info!(%tag, "the text may be in another language");
        // The reading that is kept is the first one in doubt.
        if readings.has_doubtful() {
            doubted.get_or_insert(engine);
        }
    }
    let (Some(engine), Some(lines)) = (doubted, readings.into_doubtful()) else {
        return Err(PlatformError::NoLanguage);
    };
    Ok(Some(with_missed(&engine, &picture, lines, is_cancelled)))
}

/// With the cells of a table that were left out. When that fails there is still the rest.
fn with_missed(
    engine: &OcrEngine,
    picture: &Picture,
    mut lines: Vec<Line>,
    is_cancelled: &dyn Fn() -> bool,
) -> Vec<Line> {
    let Some(packed) = missed::packed(picture, &lines) else {
        return lines;
    };
    let words = bitmap(&packed.picture)
        .and_then(|drawn| read(engine, &drawn, is_cancelled))
        .and_then(|found| words(&found.unwrap_or_default()));
    match words {
        Ok(words) => packed.fill(&mut lines, &words),
        Err(error) => tracing::warn!(%error, "what was missed in a table stays out"),
    }
    lines
}

/// One for each language Windows can read here, the ones of the person first. A Windows in English
/// may well have a second language, and be used to read it.
fn engines() -> Result<Vec<OcrEngine>> {
    // With none of the languages of the person it gives nothing, which is no failure.
    let mut engines: Vec<_> = OcrEngine::TryCreateFromUserProfileLanguages()
        .ok()
        .into_iter()
        .collect();
    let first = match engines.first() {
        Some(engine) => Some(engine.RecognizerLanguage()?.LanguageTag()?),
        None => None,
    };
    for language in OcrEngine::AvailableRecognizerLanguages()? {
        if Some(language.LanguageTag()?) != first {
            engines.push(OcrEngine::TryCreateFromLanguage(&language)?);
        }
    }
    Ok(engines)
}

fn bitmap(picture: &Picture) -> Result<SoftwareBitmap> {
    // GDI leaves the transparency at zero, and a picture that cannot be seen has no text.
    let bytes: Vec<u8> = picture
        .pixels
        .iter()
        .flat_map(|pixel| (pixel | 0xFF00_0000).to_le_bytes())
        .collect();
    let writer = DataWriter::new()?;
    writer.WriteBytes(&bytes)?;
    SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer()?,
        BitmapPixelFormat::Bgra8,
        picture.width as i32,
        picture.height as i32,
    )
}

fn read(
    engine: &OcrEngine,
    bitmap: &SoftwareBitmap,
    is_cancelled: &dyn Fn() -> bool,
) -> Result<Option<Vec<OcrLine>>> {
    let reading = engine.RecognizeAsync(bitmap)?;
    let (tell, read) = channel();
    reading.when(move |found| {
        // Nobody waits for it after a stop.
        let _unheard = tell.send(found);
    })?;
    loop {
        match read.recv_timeout(LOOK) {
            Ok(found) => {
                return Ok(Some(found?.Lines()?.into_iter().collect()));
            }
            Err(RecvTimeoutError::Timeout) if is_cancelled() => {
                reading.Cancel()?;
                return Ok(None);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(windows::Win32::Foundation::E_ABORT.into());
            }
        }
    }
}

fn words(found: &[OcrLine]) -> Result<Vec<Word>> {
    let mut words = Vec::new();
    for line in found {
        for word in line.Words()? {
            let place = word.BoundingRect()?;
            words.push(Word {
                text: word.Text()?.to_string_lossy(),
                left: place.X.into(),
                top: place.Y.into(),
                width: place.Width.into(),
                height: place.Height.into(),
            });
        }
    }
    Ok(words)
}

/// Windows says where each word is, and not the line.
fn line(found: &OcrLine) -> Result<Line> {
    let (mut left, mut top) = (f32::MAX, f32::MAX);
    let (mut right, mut bottom) = (0.0_f32, 0.0_f32);
    for word in found.Words()? {
        let Rect {
            X,
            Y,
            Width,
            Height,
        } = word.BoundingRect()?;
        (left, top) = (left.min(X), top.min(Y));
        (right, bottom) = (right.max(X + Width), bottom.max(Y + Height));
    }
    Ok(Line {
        text: UserText::new(found.Text()?.to_string_lossy()),
        left: left.into(),
        top: top.into(),
        width: (right - left).into(),
        height: (bottom - top).into(),
    })
}
