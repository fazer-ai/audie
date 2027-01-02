//! Reading in a process of its own, for one picture at a time. The networks take hundreds of
//! megabytes for a large one, and all of it goes back when the process ends.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use audie_platform::picture::Line;
use audie_user_text::UserText;
use audie_worker::process::{
    self, Job, Launcher, Limits, Message, Now, Reply, Supervisor, WorkerError,
};
use serde::{Deserialize, Serialize};

use crate::{OcrError, Picture, Reader};

/// A whole screen takes a few seconds on a slow computer.
const LONGEST: Duration = Duration::from_secs(60);

/// What to load.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Model {
    folder: PathBuf,
    threads: usize,
}

/// The points are the bytes of the message.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Size {
    width: usize,
    height: usize,
}

/// The texts are the bytes of the message, one for each of these in a line of its own.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Place {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

/// The process that reads. `build` has to be the one of the app that started it. Never returns.
pub fn serve(build: &str) -> ! {
    let mut reader = None;
    process::serve(build, move |message, reply| match &mut reader {
        None => {
            let loaded = message.read().map(|model| load(&model))?;
            Message::new(&loaded.map(|loaded| reader = Some(loaded)), Vec::new())
        }
        Some(reader) => answer(&read(reader, message, reply)?),
    })
}

fn load(Model { folder, threads }: &Model) -> Result<Reader, OcrError> {
    let runtime = ort::init()
        .with_name("audie")
        .with_telemetry(false)
        .build()?;
    Reader::load(&runtime, folder, *threads)
}

type Read = Result<Vec<Line>, OcrError>;

fn read(reader: &mut Reader, message: Message, reply: &Reply<'_>) -> Result<Read, WorkerError> {
    let Size { width, height } = message.read()?;
    let Some(picture) = Picture::new(width, height, message.into_body()) else {
        return Ok(Err(OcrError::Failed {
            detail: "the points do not fill the picture".to_owned(),
        }));
    };
    let is_cancelled = Arc::new(AtomicBool::new(false));
    let cancel = Arc::clone(&is_cancelled);
    reply.on_cancel(move || cancel.store(true, Ordering::Relaxed));
    Ok(reader.read(&picture, &|| is_cancelled.load(Ordering::Relaxed)))
}

fn answer(read: &Read) -> Result<Message, WorkerError> {
    let texts = read.iter().flatten().map(|line| line.text.expose());
    let body = texts.collect::<Vec<_>>().join("\n").into_bytes();
    let places = read.as_ref().map(|lines| {
        let place = |line: &Line| Place {
            left: line.left,
            top: line.top,
            width: line.width,
            height: line.height,
        };
        lines.iter().map(place).collect::<Vec<_>>()
    });
    Message::new(&places, body)
}

fn lines(answer: Message) -> Result<Vec<Line>, OcrError> {
    let places = answer.read::<Result<Vec<Place>, OcrError>>()??;
    let texts = String::from_utf8(answer.into_body()).map_err(|_| garbled())?;
    let mut texts = texts.split('\n');
    let lines = places.into_iter().map(|place| {
        Some(Line {
            text: UserText::new(texts.next()?),
            left: place.left,
            top: place.top,
            width: place.width,
            height: place.height,
            words: Vec::new(),
        })
    });
    lines.collect::<Option<_>>().ok_or_else(garbled)
}

fn garbled() -> OcrError {
    OcrError::Failed {
        detail: "the texts are not the ones of the lines".to_owned(),
    }
}

impl From<WorkerError> for OcrError {
    fn from(error: WorkerError) -> Self {
        match error {
            WorkerError::Cancelled => Self::Cancelled,
            error => Self::Failed {
                detail: error.to_string(),
            },
        }
    }
}

/// Reads a picture in a process that `launcher` starts and that runs [`serve`]. It ends with this.
pub fn read_apart(
    launcher: Box<dyn Launcher>,
    folder: &Path,
    threads: usize,
    (width, height): (usize, usize),
    points: Vec<u8>,
    is_cancelled: &dyn Fn() -> bool,
) -> Result<Vec<Line>, OcrError> {
    let folder = folder.to_owned();
    let opening = Message::new(&Model { folder, threads }, Vec::new())?;
    let now: Now = Arc::new(Instant::now);
    let mut worker = Supervisor::new(launcher, Limits::default(), now, opening);
    worker
        .open(is_cancelled)?
        .read::<Result<(), OcrError>>()??;
    let answer = worker.run(Job {
        message: &Message::new(&Size { width, height }, points)?,
        deadline: LONGEST,
        cancelled: is_cancelled,
        on_part: &mut |_| std::ops::ControlFlow::Continue(()),
    })?;
    lines(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, top: f64) -> Line {
        Line {
            text: UserText::new(text),
            left: 1.0,
            top,
            width: 30.0,
            height: 4.0,
            words: Vec::new(),
        }
    }

    #[test]
    fn the_lines_come_back_as_they_were_read() {
        for read in [
            vec![line("Bom dia, João.", 2.5), line("Até amanhã.", 8.0)],
            Vec::new(),
        ] {
            let answer = answer(&Ok(read.clone())).unwrap();
            assert_eq!(lines(answer), Ok(read));
        }
        let missing = answer(&Err(OcrError::ModelMissing)).unwrap();
        assert_eq!(lines(missing), Err(OcrError::ModelMissing));
    }

    #[test]
    fn a_line_with_no_text_is_an_error() {
        let two = answer(&Ok(vec![line("Um", 0.0), line("Dois", 5.0)])).unwrap();
        let places: Result<Vec<Place>, OcrError> = two.read().unwrap();
        let short = Message::new(&places, b"Um".to_vec()).unwrap();
        assert_eq!(lines(short), Err(garbled()));
    }
}
