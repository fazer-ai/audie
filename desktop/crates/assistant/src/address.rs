//! Where the model answers, and what may be sent there.

use ureq::http::Uri;

use crate::AssistantError;

/// The address of a server that speaks OpenAI's `/chat/completions`, up to and without that part:
/// `https://api.openai.com/v1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    base: String,
    origin: String,
    is_encrypted: bool,
    is_this_computer: bool,
}

impl Address {
    pub fn parse(text: &str) -> Result<Self, AssistantError> {
        let base = text.trim().trim_end_matches('/');
        let uri: Uri = base.parse().map_err(|_| AssistantError::BadAddress)?;
        let (Some(scheme), Some(authority)) = (uri.scheme_str(), uri.authority()) else {
            return Err(AssistantError::BadAddress);
        };
        let is_encrypted = scheme == "https";
        // A name and a password in the address would sit in the settings file. The key does not.
        if !(is_encrypted || scheme == "http")
            || authority.as_str().contains('@')
            || uri.query().is_some()
        {
            return Err(AssistantError::BadAddress);
        }
        let host = authority.host().to_ascii_lowercase();
        let usual_port = if is_encrypted { 443 } else { 80 };
        let port = authority.port_u16().unwrap_or(usual_port);
        Ok(Self {
            base: base.to_owned(),
            origin: format!("{scheme}://{host}:{port}"),
            is_encrypted,
            is_this_computer: is_this_computer(&host),
        })
    }

    /// What a key belongs to. A key saved for one server never goes to another.
    #[must_use]
    pub fn origin(&self) -> &str {
        &self.origin
    }

    /// Nothing leaves the computer.
    #[must_use]
    pub fn is_this_computer(&self) -> bool {
        self.is_this_computer
    }

    pub(crate) fn may_take_key(&self) -> bool {
        self.is_encrypted || self.is_this_computer
    }

    pub(crate) fn is_encrypted(&self) -> bool {
        self.is_encrypted
    }

    pub(crate) fn is_at(&self, host: &str) -> bool {
        self.origin == format!("https://{host}:443")
    }

    pub(crate) fn join(&self, path: &str) -> String {
        format!("{}/{path}", self.base)
    }
}

fn is_this_computer(host: &str) -> bool {
    host == "localhost"
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_belongs_to_the_server_and_not_to_the_path() {
        let origin = |text: &str| Address::parse(text).unwrap().origin().to_owned();
        assert_eq!(
            origin("https://API.example.com/v1/"),
            origin("https://api.example.com:443/other")
        );
        assert_ne!(
            origin("https://api.example.com/v1"),
            origin("https://api.example.com:8443/v1")
        );
        assert_ne!(
            origin("http://api.example.com/v1"),
            origin("https://api.example.com/v1")
        );
    }

    #[test]
    fn an_address_that_cannot_be_used_is_refused() {
        for text in [
            "",
            "api.example.com/v1",
            "file:///etc/passwd",
            "https://me:secret@api.example.com/v1",
            "https://api.example.com/v1?key=secret",
        ] {
            assert_eq!(
                Address::parse(text),
                Err(AssistantError::BadAddress),
                "{text}"
            );
        }
    }

    #[test]
    fn a_key_goes_without_encryption_only_inside_this_computer() {
        let may = |text: &str| Address::parse(text).unwrap().may_take_key();
        assert!(may("http://localhost:11434/v1"));
        assert!(may("http://127.0.0.1:1234/v1"));
        assert!(may("http://[::1]:1234/v1"));
        assert!(may("https://api.example.com/v1"));
        assert!(!may("http://192.168.0.10:11434/v1"));
        assert!(!may("http://localhost.example.com/v1"));
    }
}
