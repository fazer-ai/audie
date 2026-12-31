//! The keys of the AI servers, in the keychain of the system: Keychain on macOS, Credential Manager
//! on Windows, the Secret Service on Ubuntu. They never get to the settings file, to the log or to
//! the window.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Mutex, PoisonError};

use audie_assistant::Address;
use audie_contract::AppError;
use keyring::{Entry, Error};
use sha2::{Digest as _, Sha256};

pub(crate) struct Keys {
    /// The identifier of the app, so a test build does not see the keys of an installed one.
    service: String,
    /// Asked once: a locked keychain asks for a password every time.
    known: Mutex<HashMap<String, Option<String>>>,
}

impl Keys {
    pub(crate) fn new(service: String) -> Self {
        Self {
            service,
            known: Mutex::default(),
        }
    }

    /// Knows that `address` has no key, and so leaves the keychain alone.
    #[cfg(test)]
    pub(crate) fn none_for(address: &Address) -> Self {
        let keys = Self::new("test".to_owned());
        let known = HashMap::from([(account(address), None)]);
        *keys.known.lock().unwrap() = known;
        keys
    }

    pub(crate) fn get(&self, address: &Address) -> Result<Option<String>, AppError> {
        let account = account(address);
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(key) = known.get(&account) {
            return Ok(key.clone());
        }
        let key = match self.entry(&account)?.get_password() {
            Ok(key) => Some(key),
            Err(Error::NoEntry) => None,
            Err(error) => return Err(failed(&error)),
        };
        known.insert(account, key.clone());
        Ok(key)
    }

    /// None takes it away.
    pub(crate) fn set(&self, address: &Address, key: Option<String>) -> Result<(), AppError> {
        let account = account(address);
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = self.entry(&account)?;
        let done = match &key {
            Some(key) => entry.set_password(key),
            None => entry.delete_credential(),
        };
        match done {
            Ok(()) | Err(Error::NoEntry) => {}
            Err(error) => return Err(failed(&error)),
        }
        known.insert(account, key);
        Ok(())
    }

    fn entry(&self, account: &str) -> Result<Entry, AppError> {
        Entry::new(&self.service, account).map_err(|error| failed(&error))
    }
}

/// One for each server, so that a key never goes to another. Audie 0.4 kept its keys under the same
/// name, and they go on working.
fn account(address: &Address) -> String {
    let origin = address.origin();
    let usual_port = if origin.starts_with("https:") {
        ":443"
    } else {
        ":80"
    };
    let origin = origin.strip_suffix(usual_port).unwrap_or(origin);
    let digest = Sha256::digest(origin.as_bytes());
    let mut account = "llm_preprocess_api_key:".to_owned();
    for byte in &digest[..16] {
        // Writing to a string does not fail.
        write!(account, "{byte:02x}").unwrap_or_default();
    }
    account
}

fn failed(error: &Error) -> AppError {
    // The other kinds print no secret. This one has the bytes.
    let error = match error {
        Error::BadEncoding(_) => "it is not text".to_owned(),
        error => error.to_string(),
    };
    tracing::error!(%error, "the keychain of the system failed");
    AppError::new("keychain_failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_of_the_older_version_are_found() {
        let account = |address: &str| account(&Address::parse(address).unwrap());
        // printf 'https://api.openai.com' | shasum -a 256
        assert_eq!(
            account("https://API.openai.com/v1/"),
            "llm_preprocess_api_key:6836a1bf89b42ed7a325b83c7825e0ae"
        );
        assert_ne!(
            account("https://api.openai.com:8443/v1"),
            account("https://api.openai.com/v1")
        );
    }
}
