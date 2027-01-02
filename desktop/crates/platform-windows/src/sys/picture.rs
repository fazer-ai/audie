//! The text recognition of Windows, which works on this computer and needs no package.

use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use audie_platform::PlatformError;
use audie_platform::picture::Line;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::{OcrEngine, OcrResult};
use windows::Storage::Streams::DataWriter;
use windows::core::{Error, Result};

use super::com::Apartment;
use super::failed;
use crate::missed::{self, Word};
use crate::picture::{Picture, Readings, put_back};
use crate::slant::Reading;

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
        let (lines, angle) = found.placed(&picture);
        let tag = engine
            .RecognizerLanguage()
            .and_then(|language| language.LanguageTag())
            .map_err(failed)?;
        if let Some(lines) = readings.settle(&tag.to_string_lossy(), lines) {
            return Ok(with_missed(&engine, picture, angle, lines, is_cancelled));
        }
        tracing::info!(%tag, "the text may be in another language");
        // The reading that is kept is the first one in doubt.
        if readings.has_doubtful() {
            doubted.get_or_insert((engine, angle));
        }
    }
    let (Some((engine, angle)), Some(lines)) = (doubted, readings.into_doubtful()) else {
        return Err(PlatformError::NoLanguage);
    };
    Ok(with_missed(&engine, picture, angle, lines, is_cancelled))
}

/// With the cells of a table that were left out, and where all is in the picture without its margin.
/// `None` after a stop.
fn with_missed(
    engine: &OcrEngine,
    picture: Picture,
    angle: f64,
    lines: Vec<Line>,
    is_cancelled: &dyn Fn() -> bool,
) -> Option<Vec<Line>> {
    let picture = picture.put_straight(angle);
    let lines = missed::with_missed(&picture, lines, |packed| {
        let found = read(engine, &bitmap(packed)?, is_cancelled)?;
        Ok::<_, Error>(found.map(|found| found.straight(packed)))
    });
    lines.map(|lines| put_back(lines, angle))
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
) -> Result<Option<Reading>> {
    let reading = engine.RecognizeAsync(bitmap)?;
    let (tell, read) = channel();
    reading.when(move |found| {
        // Nobody waits for it after a stop.
        let _unheard = tell.send(found);
    })?;
    loop {
        match read.recv_timeout(LOOK) {
            Ok(found) => {
                return reading_of(&found?).map(Some);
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

fn reading_of(found: &OcrResult) -> Result<Reading> {
    let lines = found.Lines()?.into_iter().map(|line| {
        let words = line.Words()?.into_iter().map(|word| {
            let place = word.BoundingRect()?;
            Ok(Word {
                text: word.Text()?.to_string_lossy(),
                left: place.X.into(),
                top: place.Y.into(),
                width: place.Width.into(),
                height: place.Height.into(),
            })
        });
        Ok((
            line.Text()?.to_string_lossy(),
            words.collect::<Result<_>>()?,
        ))
    });
    Ok(Reading {
        lines: lines.collect::<Result<_>>()?,
        // There is none when nothing was read.
        angle: found
            .TextAngle()
            .and_then(|angle| angle.Value())
            .unwrap_or_default(),
    })
}
