//! One request for the rest of a file. The only place that knows the HTTP client.

use std::io::{self, Read};
use std::time::Duration;

use ureq::http::{HeaderMap, StatusCode, header};
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{Agent, Body, Proxy};

use crate::{ModelFile, StoreError};

/// How the store reaches a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpOptions {
    pub user_agent: String,
    /// For finding the server and shaking hands with it, each.
    pub connect_timeout: Duration,
    /// How long a connection may stay open and send nothing.
    pub stall_timeout: Duration,
    /// `http://user:password@host:port`. `None` uses the one of the environment, or of Windows.
    pub proxy: Option<String>,
}

impl HttpOptions {
    /// `user_agent` is the name and version of the app.
    #[must_use]
    pub fn new(user_agent: impl Into<String>) -> Self {
        Self {
            user_agent: user_agent.into(),
            connect_timeout: Duration::from_secs(10),
            stall_timeout: Duration::from_secs(30),
            proxy: None,
        }
    }
}

/// The connections of one job.
#[derive(Debug, Clone)]
pub(crate) struct Http {
    agent: Agent,
}

/// What a server did with a request for the rest of a file.
pub(crate) enum Reply {
    /// The bytes of the file from `from` to its end.
    Bytes { from: u64, body: Box<dyn Read> },
    /// The server does not have the range asked for.
    NoSuchRange,
}

/// A failed try.
#[derive(Debug)]
pub(crate) enum Failure {
    /// Trying again may work. `after` is how long the server asked to wait.
    Passing {
        error: StoreError,
        after: Option<Duration>,
    },
    Lasting(StoreError),
}

impl From<StoreError> for Failure {
    fn from(error: StoreError) -> Self {
        Self::Lasting(error)
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Lasting(error.into())
    }
}

impl Http {
    pub fn new(options: &HttpOptions) -> Result<Self, StoreError> {
        let proxy = match &options.proxy {
            Some(address) => Some(Proxy::new(address).map_err(|e| connection(&e))?),
            None => Proxy::try_from_env(),
        };
        let tls = TlsConfig::builder()
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let config = Agent::config_builder()
            .http_status_as_error(false)
            .user_agent(options.user_agent.as_str())
            // The size of the answer is checked, so it has to be the size of the file.
            .accept_encoding("identity")
            .proxy(proxy)
            .tls_config(tls)
            .timeout_resolve(Some(options.connect_timeout))
            .timeout_connect(Some(options.connect_timeout))
            .timeout_recv_response(Some(options.stall_timeout))
            .timeout_per_read(Some(options.stall_timeout))
            .build();
        Ok(Self {
            agent: config.into(),
        })
    }

    /// Ends whatever request is waiting, and every later one.
    pub fn shut_down(self) {
        self.agent.shutdown();
    }

    /// Asks for `file` from byte `from`.
    pub fn get(&self, file: &ModelFile, from: u64) -> Result<Reply, Failure> {
        let mut request = self.agent.get(&file.url);
        if from > 0 {
            request = request.header(header::RANGE, format!("bytes={from}-"));
        }
        let response = request
            .config()
            // A redirect may not leave encryption either.
            .https_only(file.url.starts_with("https:"))
            .build()
            .call()
            .map_err(|e| failed(&e))?;
        let status = response.status();
        let starts_at = match status {
            StatusCode::OK => 0,
            StatusCode::PARTIAL_CONTENT => match range_start(response.headers()) {
                Some(start) => start,
                None => return Ok(Reply::NoSuchRange),
            },
            StatusCode::RANGE_NOT_SATISFIABLE => return Ok(Reply::NoSuchRange),
            _ => return Err(refused(status, response.headers())),
        };
        let body = response.into_body();
        if body
            .content_length()
            .is_some_and(|length| starts_at.checked_add(length) != Some(file.size))
        {
            let file = file.name.clone();
            return Err(StoreError::WrongContent { file }.into());
        }
        Ok(Reply::Bytes {
            from: starts_at,
            body: reader(body),
        })
    }
}

/// The reason a body stopped arriving.
pub(crate) fn cut(error: io::Error) -> Failure {
    failed(&ureq::Error::from(error))
}

fn reader(body: Body) -> Box<dyn Read> {
    Box::new(body.into_reader())
}

fn failed(error: &ureq::Error) -> Failure {
    let error = match error {
        ureq::Error::Timeout(_) => StoreError::Stalled,
        ureq::Error::BadUri(_)
        | ureq::Error::Http(_)
        | ureq::Error::RequireHttpsOnly(_)
        | ureq::Error::TooManyRedirects => return Failure::Lasting(connection(error)),
        _ => connection(error),
    };
    Failure::Passing { error, after: None }
}

fn connection(error: &ureq::Error) -> StoreError {
    StoreError::Connection {
        detail: error.to_string(),
    }
}

fn refused(status: StatusCode, headers: &HeaderMap) -> Failure {
    let error = StoreError::Refused {
        status: status.as_u16(),
    };
    let passing = status.is_server_error()
        || matches!(
            status,
            StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_MANY_REQUESTS
        );
    if !passing {
        return Failure::Lasting(error);
    }
    let seconds = headers
        .get(header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok()?.trim().parse().ok());
    Failure::Passing {
        error,
        after: seconds.map(Duration::from_secs),
    }
}

/// Where the answer begins, from `Content-Range: bytes 100-199/200`.
fn range_start(headers: &HeaderMap) -> Option<u64> {
    let range = headers.get(header::CONTENT_RANGE)?.to_str().ok()?;
    let (start, _) = range.trim().strip_prefix("bytes")?.split_once('-')?;
    start.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_where_a_range_begins() {
        let start = |value: &'static str| {
            let mut headers = HeaderMap::new();
            headers.insert(header::CONTENT_RANGE, value.parse().unwrap());
            range_start(&headers)
        };
        assert_eq!(start("bytes 100-199/200"), Some(100));
        assert_eq!(start("bytes 0-9/*"), Some(0));
        assert_eq!(start("bytes */200"), None);
        assert_eq!(start("pages 1-2/3"), None);
        assert_eq!(range_start(&HeaderMap::new()), None);
    }

    #[test]
    fn only_some_refusals_are_worth_another_try() {
        let mut headers = HeaderMap::new();
        headers.insert(header::RETRY_AFTER, "7".parse().unwrap());
        for status in [408, 429, 500, 503] {
            let failure = refused(StatusCode::from_u16(status).unwrap(), &headers);
            assert!(
                matches!(failure, Failure::Passing { after: Some(wait), .. } if wait.as_secs() == 7),
                "{status}"
            );
        }
        for status in [401, 403, 404, 410] {
            let failure = refused(StatusCode::from_u16(status).unwrap(), &headers);
            assert!(matches!(failure, Failure::Lasting(_)), "{status}");
        }
    }

    #[test]
    fn a_proxy_that_is_no_address_is_an_error() {
        let mut options = HttpOptions::new("test/1");
        options.proxy = Some("not a proxy".into());
        assert!(matches!(
            Http::new(&options),
            Err(StoreError::Connection { .. })
        ));
    }
}
