//! What goes through the pipes: `[u32 length][JSON][u32 length][bytes]`, lengths in little endian.

use std::io::{self, Read};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Any four printable characters read as a length are above this, so stray text is refused at once.
const MAX_JSON: usize = 16 << 20;
/// More than two hours of dictation as 32-bit samples at 16 kHz.
const MAX_BODY: usize = 512 << 20;

/// From the app to the worker.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToWorker {
    /// Answered by any number of [`FromWorker::Part`] and one [`FromWorker::End`].
    Job { id: u64, payload: Value },
    /// Asks a job to end early. It still answers with its `End`.
    Cancel { id: u64 },
}

/// From the worker to the app.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FromWorker {
    /// The first message, before any answer.
    Ready {
        build: String,
    },
    Part {
        id: u64,
        payload: Value,
    },
    End {
        id: u64,
        payload: Value,
    },
}

pub(super) fn encode(envelope: &impl Serialize, body: &[u8]) -> io::Result<Vec<u8>> {
    let json = serde_json::to_vec(envelope).map_err(io::Error::other)?;
    let mut frame = Vec::with_capacity(8 + json.len() + body.len());
    for (section, limit) in [(json.as_slice(), MAX_JSON), (body, MAX_BODY)] {
        let length = u32::try_from(section.len())
            .ok()
            .filter(|_| section.len() <= limit)
            .ok_or_else(|| too_long(section.len(), limit))?;
        frame.extend_from_slice(&length.to_le_bytes());
        frame.extend_from_slice(section);
    }
    Ok(frame)
}

/// Reads one frame. `None` is the other side closing between two of them.
pub(super) fn read<T: DeserializeOwned>(from: &mut impl Read) -> io::Result<Option<(T, Vec<u8>)>> {
    let mut length = Vec::with_capacity(4);
    if from.by_ref().take(4).read_to_end(&mut length)? == 0 {
        return Ok(None);
    }
    let json = read_section(from, &length, MAX_JSON)?;
    let envelope = serde_json::from_slice(&json).map_err(io::Error::other)?;
    let mut length = [0; 4];
    from.read_exact(&mut length)?;
    let body = read_section(from, &length, MAX_BODY)?;
    Ok(Some((envelope, body)))
}

fn read_section(from: &mut impl Read, length: &[u8], limit: usize) -> io::Result<Vec<u8>> {
    let length: [u8; 4] = length
        .try_into()
        .map_err(|_| io::Error::from(io::ErrorKind::UnexpectedEof))?;
    let length = u32::from_le_bytes(length);
    let wanted = usize::try_from(length).unwrap_or(usize::MAX);
    if wanted > limit {
        return Err(too_long(wanted, limit));
    }
    // Grows as the bytes arrive: a wrong length must not reserve half a gigabyte.
    let mut section = Vec::new();
    if from.take(length.into()).read_to_end(&mut section)? < wanted {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(section)
}

fn too_long(length: usize, limit: usize) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{length} bytes, and the limit is {limit}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> FromWorker {
        FromWorker::Ready { build: "1".into() }
    }

    #[test]
    fn frames_come_back_in_order_and_then_the_end() {
        let mut bytes = encode(&ready(), &[0, 255, 7]).unwrap();
        bytes.extend(
            encode(
                &FromWorker::End {
                    id: 3,
                    payload: Value::Null,
                },
                &[],
            )
            .unwrap(),
        );
        let mut from = bytes.as_slice();
        assert!(read(&mut from).unwrap() == Some((ready(), vec![0, 255, 7])));
        let end = FromWorker::End {
            id: 3,
            payload: Value::Null,
        };
        assert!(read(&mut from).unwrap() == Some((end, vec![])));
        assert!(read::<FromWorker>(&mut from).unwrap().is_none());
    }

    #[test]
    fn a_frame_cut_anywhere_is_an_error() {
        let bytes = encode(&ready(), &[1, 2, 3]).unwrap();
        for cut in 1..bytes.len() {
            let error = read::<FromWorker>(&mut &bytes[..cut]).err().unwrap();
            assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof, "cut at {cut}");
        }
    }

    #[test]
    fn stray_text_is_refused_by_its_length() {
        let mut stray = "loading model...\n".as_bytes();
        let error = read::<FromWorker>(&mut stray).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }
}
