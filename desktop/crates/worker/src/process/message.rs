use std::fmt;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::WorkerError;

/// JSON plus raw bytes. Sound and text of the user go in the bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct Message {
    pub(super) payload: Value,
    pub(super) body: Vec<u8>,
}

impl Message {
    pub fn new(payload: &impl Serialize, body: Vec<u8>) -> Result<Self, WorkerError> {
        let payload = serde_json::to_value(payload).map_err(|error| WorkerError::Unsendable {
            detail: error.to_string(),
        })?;
        Ok(Self { payload, body })
    }

    /// The JSON half as a type.
    pub fn read<T: DeserializeOwned>(&self) -> Result<T, WorkerError> {
        T::deserialize(&self.payload).map_err(|error| WorkerError::Garbled {
            detail: error.to_string(),
        })
    }

    #[must_use]
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    #[must_use]
    pub fn into_body(self) -> Vec<u8> {
        self.body
    }
}

impl fmt::Debug for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Message({} bytes)", self.body.len())
    }
}
