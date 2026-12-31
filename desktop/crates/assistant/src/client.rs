//! One question to a server that speaks OpenAI's API, as most do: the hosted ones, Ollama, LM Studio.
//!
//! Nothing of the question or of the answer reaches the log or an error. A server may repeat the text,
//! or the key, in what it says went wrong.

use std::collections::HashMap;
use std::io::Read as _;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use audie_speech::Cancel;
use serde_json::{Value, json};
use ureq::http::{Response, StatusCode};
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{Agent, Body, Proxy};

use crate::{Address, AssistantError, Effort};

const MOST_ANSWERED: u64 = 1024 * 1024;
/// How soon a request notices that nobody wants it any more.
const LOOK: Duration = Duration::from_millis(30);
/// Room for a model to think before it writes. The time limit is what ends one that goes on and on.
const ROOM_TO_THINK: usize = 8192;

/// Which model to ask, and how to get there.
#[derive(Clone, PartialEq, Eq)]
pub struct Service {
    pub address: Address,
    pub model: String,
    pub key: Option<String>,
    pub effort: Effort,
    /// For the whole question, whatever it takes to be understood.
    pub wait: Duration,
}

/// What a server understands of the parts of a question that not all take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Dialect {
    /// `max_tokens` and `temperature`, which newer models refuse for `max_completion_tokens`.
    is_classic: bool,
    takes_effort: bool,
}

/// What each server and model turned out to understand, so that only the first question pays for it.
static DIALECTS: Mutex<Option<HashMap<String, Dialect>>> = Mutex::new(None);

/// Asks `question` under `instructions`, and returns the answer.
pub(crate) fn ask(
    service: &Service,
    instructions: &str,
    question: &str,
    cancel: &Cancel,
) -> Result<String, AssistantError> {
    if service.model.trim().is_empty() {
        return Err(AssistantError::NotSetUp);
    }
    let deadline = Instant::now() + service.wait;
    let name = format!("{}\n{}", service.address.origin(), service.model);
    let mut dialect = known(&name).unwrap_or(Dialect {
        is_classic: true,
        takes_effort: true,
    });
    loop {
        let body = body(service, instructions, question, dialect);
        let address = service.address.join("chat/completions");
        let reply = send(service, address, Some(body), deadline, cancel)?;
        if reply.status == StatusCode::BAD_REQUEST
            && let Some(other) = simpler(dialect, &reply.body)
        {
            dialect = other;
            continue;
        }
        check(reply.status)?;
        remember(name, dialect);
        return answer(&reply.body);
    }
}

/// Where to ask whether the key is good, for a server that lists its models to anyone.
fn key_check(address: &Address) -> Option<&'static str> {
    address.is_at("openrouter.ai").then_some("key")
}

/// The models the server says it has, in its order. Fails when the key is not good.
pub fn models(service: &Service, cancel: &Cancel) -> Result<Vec<String>, AssistantError> {
    let deadline = Instant::now() + service.wait;
    if let Some(path) = key_check(&service.address) {
        let reply = send(service, service.address.join(path), None, deadline, cancel)?;
        check(reply.status)?;
    }
    let address = service.address.join("models");
    let reply = send(service, address, None, deadline, cancel)?;
    check(reply.status)?;
    let list: Value =
        serde_json::from_slice(&reply.body).map_err(|_| AssistantError::StrangeAnswer)?;
    let list = list["data"]
        .as_array()
        .ok_or(AssistantError::StrangeAnswer)?;
    Ok(list
        .iter()
        .filter_map(|model| Some(model["id"].as_str()?.to_owned()))
        .collect())
}

fn body(service: &Service, instructions: &str, question: &str, dialect: Dialect) -> Value {
    let mut body = json!({
        "model": service.model.trim(),
        "messages": [
            {"role": "system", "content": instructions},
            {"role": "user", "content": question},
        ],
        "stream": false,
    });
    let longest = question.chars().count() * 2 + ROOM_TO_THINK;
    if dialect.is_classic {
        body["temperature"] = json!(0);
        body["max_tokens"] = json!(longest);
    } else {
        body["max_completion_tokens"] = json!(longest);
    }
    // A model that takes these is one that thinks first, which costs time a reading does not have.
    let effort = match service.effort {
        // On this computer thinking takes longer than anyone waits: 8 s against half a second.
        Effort::Automatic if service.address.is_this_computer() => Some("none"),
        Effort::Automatic => (!dialect.is_classic).then_some("low"),
        Effort::None => Some("none"),
        Effort::Low => Some("low"),
        Effort::Medium => Some("medium"),
        Effort::High => Some("high"),
    };
    if let Some(effort) = effort.filter(|_| dialect.takes_effort) {
        body["reasoning_effort"] = json!(effort);
    }
    // OpenAI keeps what it is asked unless it is told not to. Others may not know the field.
    if service.address.is_at("api.openai.com") {
        body["store"] = json!(false);
    }
    body
}

/// How to ask again, when the refusal names a part that can go.
fn simpler(dialect: Dialect, refusal: &[u8]) -> Option<Dialect> {
    let refusal: Value = serde_json::from_slice(refusal).ok()?;
    let error = &refusal["error"];
    let names = |part: &str| {
        ["param", "message"].iter().any(|field| {
            error[field]
                .as_str()
                .is_some_and(|text| text.contains(part))
        })
    };
    if dialect.is_classic && (names("max_tokens") || names("temperature")) {
        Some(Dialect {
            is_classic: false,
            ..dialect
        })
    } else if dialect.takes_effort && names("reasoning") {
        Some(Dialect {
            takes_effort: false,
            ..dialect
        })
    } else {
        None
    }
}

fn known(name: &str) -> Option<Dialect> {
    let dialects = DIALECTS.lock().unwrap_or_else(PoisonError::into_inner);
    dialects.as_ref()?.get(name).copied()
}

fn remember(name: String, dialect: Dialect) {
    let mut dialects = DIALECTS.lock().unwrap_or_else(PoisonError::into_inner);
    dialects.get_or_insert_default().insert(name, dialect);
}

fn check(status: StatusCode) -> Result<(), AssistantError> {
    match status {
        _ if status.is_success() => Ok(()),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(AssistantError::BadKey),
        StatusCode::NOT_FOUND => Err(AssistantError::NoSuchModel),
        StatusCode::TOO_MANY_REQUESTS | StatusCode::PAYMENT_REQUIRED => {
            Err(AssistantError::NoCredit)
        }
        _ => Err(AssistantError::Refused {
            status: status.as_u16(),
        }),
    }
}

fn answer(body: &[u8]) -> Result<String, AssistantError> {
    let body: Value = serde_json::from_slice(body).map_err(|_| AssistantError::StrangeAnswer)?;
    let choice = &body["choices"][0];
    // Only a natural end is a whole answer. Some servers do not say.
    match choice["finish_reason"].as_str() {
        None | Some("stop") => {}
        Some(_) => return Err(AssistantError::Unfinished),
    }
    choice["message"]["content"]
        .as_str()
        .map(str::to_owned)
        .ok_or(AssistantError::StrangeAnswer)
}

struct Reply {
    status: StatusCode,
    body: Vec<u8>,
}

/// Sends on a thread of its own, so that a stop does not wait for the server.
fn send(
    service: &Service,
    address: String,
    body: Option<Value>,
    deadline: Instant,
    cancel: &Cancel,
) -> Result<Reply, AssistantError> {
    if service.key.is_some() && !service.address.may_take_key() {
        return Err(AssistantError::KeyInTheOpen);
    }
    let agent = agent(service, deadline.saturating_duration_since(Instant::now()));
    let key = service.key.clone();
    let is_anthropic = service.address.is_at("api.anthropic.com");
    let (done, reply) = channel();
    let asking = agent.clone();
    std::thread::Builder::new()
        .name("assistant".to_owned())
        .spawn(move || {
            let sent = request(
                &asking,
                &address,
                key.as_deref(),
                is_anthropic,
                body.as_ref(),
            );
            if done.send(sent.and_then(read)).is_err() {
                tracing::debug!("nobody waits for the answer of the assistant");
            }
        })
        .map_err(|_| AssistantError::Unreachable)?;
    loop {
        match reply.recv_timeout(LOOK) {
            Ok(reply) => return reply,
            Err(RecvTimeoutError::Disconnected) => return Err(AssistantError::Unreachable),
            Err(RecvTimeoutError::Timeout) if cancel.is_cancelled() => {
                agent.shutdown();
                return Err(AssistantError::Cancelled);
            }
            Err(RecvTimeoutError::Timeout) if Instant::now() >= deadline => {
                agent.shutdown();
                return Err(AssistantError::TooSlow);
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn agent(service: &Service, wait: Duration) -> Agent {
    let proxy = if service.address.is_this_computer() {
        None
    } else {
        Proxy::try_from_env()
    };
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Agent::config_builder()
        .http_status_as_error(false)
        .https_only(service.address.is_encrypted())
        // The text and the key go to the address the person wrote, and nowhere else.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .user_agent("audie")
        .proxy(proxy)
        .tls_config(tls)
        .timeout_global(Some(wait))
        .build()
        .into()
}

fn request(
    agent: &Agent,
    address: &str,
    key: Option<&str>,
    is_anthropic: bool,
    body: Option<&Value>,
) -> Result<Response<Body>, AssistantError> {
    let key = key.map(|key| format!("Bearer {key}"));
    let sent = match body {
        Some(body) => {
            let mut request = agent.post(address);
            if let Some(key) = &key {
                request = request.header("authorization", key);
            }
            request.send_json(body)
        }
        None => {
            let mut request = agent.get(address);
            if is_anthropic {
                // The list of models is not in the part of its API that follows OpenAI's.
                request = request.header("anthropic-version", "2023-06-01");
                if let Some(key) = key.as_deref().and_then(|key| key.strip_prefix("Bearer ")) {
                    request = request.header("x-api-key", key);
                }
            } else if let Some(key) = &key {
                request = request.header("authorization", key);
            }
            request.call()
        }
    };
    sent.map_err(|error| failed(&error))
}

fn read(response: Response<Body>) -> Result<Reply, AssistantError> {
    let status = response.status();
    let mut body = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(MOST_ANSWERED + 1)
        .read_to_end(&mut body)
        .map_err(|error| failed(&ureq::Error::from(error)))?;
    if body.len() as u64 > MOST_ANSWERED {
        return Err(AssistantError::StrangeAnswer);
    }
    Ok(Reply { status, body })
}

fn failed(error: &ureq::Error) -> AssistantError {
    match error {
        ureq::Error::Timeout(_) => AssistantError::TooSlow,
        _ => AssistantError::Unreachable,
    }
}

#[cfg(test)]
mod tests;
