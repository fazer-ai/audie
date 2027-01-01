use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::mpsc::Receiver;

use super::*;

struct Asked {
    head: String,
    body: Value,
}

/// A server on this computer that gives one answer to each question, in order, after `delay`.
fn server(answers: Vec<(u16, String)>, delay: Duration) -> (Address, Receiver<Asked>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let (tell, asked) = channel();
    std::thread::spawn(move || {
        for (status, answer) in answers {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                assert_ne!(reader.read_line(&mut head).unwrap(), 0);
            }
            let length = head
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse().unwrap())
                })
                .unwrap_or(0);
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
            tell.send(Asked { head, body }).ok();
            std::thread::sleep(delay);
            write!(
                stream,
                "HTTP/1.1 {status} X\r\nlocation: http://127.0.0.1:1/\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{answer}",
                answer.len()
            )
            .ok();
        }
    });
    (Address::parse(&address).unwrap(), asked)
}

fn says(text: &str) -> (u16, String) {
    let answer = json!({"choices": [{"finish_reason": "stop", "message": {"content": text}}]});
    (200, answer.to_string())
}

fn refuses(part: &str) -> (u16, String) {
    let message = format!("Unsupported parameter: '{part}'");
    (400, json!({"error": {"message": message}}).to_string())
}

fn service(address: Address, model: &str) -> Service {
    Service {
        address,
        model: model.to_owned(),
        key: Some("sk-secret".to_owned()),
        effort: Effort::Automatic,
        wait: Duration::from_secs(5),
    }
}

fn ask_now(service: &Service) -> Result<String, AssistantError> {
    ask(service, "Be brief.", "Bom dia.", &Cancel::new())
}

#[test]
fn asks_with_the_key_the_instructions_and_the_text() {
    let (address, asked) = server(vec![says("Oi.")], Duration::ZERO);
    assert_eq!(ask_now(&service(address, "m1")).unwrap(), "Oi.");
    let asked = asked.recv().unwrap();
    assert!(asked.head.starts_with("POST /v1/chat/completions "));
    assert!(
        asked
            .head
            .to_lowercase()
            .contains("authorization: bearer sk-secret")
    );
    assert_eq!(asked.body["model"], "m1");
    assert_eq!(asked.body["messages"][0]["content"], "Be brief.");
    assert_eq!(asked.body["messages"][1]["content"], "Bom dia.");
    // The server of the test is on this computer, where a model that thinks takes too long.
    assert_eq!(asked.body["reasoning_effort"], "none");
}

#[test]
fn a_service_elsewhere_is_asked_about_effort_only_when_the_model_is_new() {
    let service = service(Address::parse("https://example.com/v1").unwrap(), "m");
    let effort = |is_classic| {
        let dialect = Dialect {
            is_classic,
            takes_effort: true,
        };
        body(&service, "", "", dialect)["reasoning_effort"].clone()
    };
    assert_eq!((effort(true), effort(false)), (Value::Null, json!("low")));
}

#[test]
fn a_model_that_refuses_a_part_is_asked_without_it_and_only_once() {
    let answers = vec![
        refuses("max_tokens"),
        refuses("reasoning_effort"),
        says("Oi."),
        says("Oi de novo."),
    ];
    let (address, asked) = server(answers, Duration::ZERO);
    let service = service(address, "new-model");
    assert_eq!(ask_now(&service).unwrap(), "Oi.");
    assert_eq!(ask_now(&service).unwrap(), "Oi de novo.");
    let bodies: Vec<Value> = asked.iter().take(4).map(|asked| asked.body).collect();
    assert!(bodies[0].get("max_tokens").is_some());
    assert_eq!(bodies[1]["reasoning_effort"], "none");
    assert!(bodies[1].get("temperature").is_none());
    for body in &bodies[2..] {
        assert!(body.get("max_completion_tokens").is_some());
        assert!(body.get("reasoning_effort").is_none());
    }
}

#[test]
fn a_stop_does_not_wait_for_the_server() {
    let (address, asked) = server(vec![says("Tarde.")], Duration::from_secs(3));
    let cancel = Cancel::new();
    let stop = cancel.clone();
    std::thread::spawn(move || {
        asked.recv().unwrap();
        stop.cancel();
    });
    let started = Instant::now();
    let answer = ask(&service(address, "slow"), "", "Oi.", &cancel);
    assert_eq!(answer, Err(AssistantError::Cancelled));
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn a_server_slower_than_the_wait_is_left() {
    let (address, _asked) = server(vec![says("Tarde.")], Duration::from_secs(3));
    let service = Service {
        wait: Duration::from_millis(200),
        ..service(address, "slow")
    };
    assert_eq!(ask_now(&service), Err(AssistantError::TooSlow));
}

#[test]
fn the_text_does_not_follow_a_redirect() {
    let (address, _asked) = server(vec![(307, String::new())], Duration::ZERO);
    assert_eq!(
        ask_now(&service(address, "m")),
        Err(AssistantError::Refused { status: 307 })
    );
}

#[test]
fn a_key_never_goes_out_without_encryption() {
    let address = Address::parse("http://192.0.2.1/v1").unwrap();
    assert_eq!(
        ask_now(&service(address, "m")),
        Err(AssistantError::KeyInTheOpen)
    );
}

#[test]
fn an_answer_that_was_cut_is_no_answer() {
    let cut = json!({"choices": [{"finish_reason": "length", "message": {"content": "Bom"}}]});
    let (address, _asked) = server(vec![(200, cut.to_string())], Duration::ZERO);
    assert_eq!(
        ask_now(&service(address, "m")),
        Err(AssistantError::Unfinished)
    );
}

#[test]
fn each_refusal_says_what_the_person_can_do() {
    for (status, error) in [
        (401, AssistantError::BadKey),
        (404, AssistantError::NoSuchModel),
        (429, AssistantError::NoCredit),
        (500, AssistantError::Refused { status: 500 }),
    ] {
        let (address, _asked) = server(vec![(status, "{}".to_owned())], Duration::ZERO);
        assert_eq!(ask_now(&service(address, "m")), Err(error));
    }
}

#[test]
fn lists_the_models() {
    let list = json!({"data": [{"id": "b"}, {"id": "a"}, {"other": 1}]}).to_string();
    let (address, asked) = server(vec![(200, list)], Duration::ZERO);
    let models = models(&service(address, ""), &Cancel::new()).unwrap();
    assert_eq!(models, ["b", "a"]);
    assert!(asked.recv().unwrap().head.starts_with("GET /v1/models "));
}

#[test]
fn a_server_that_lists_its_models_to_anyone_is_asked_about_the_key() {
    let check = |address| key_check(&Address::parse(address).unwrap());
    assert_eq!(check("https://openrouter.ai/api/v1"), Some("key"));
    assert_eq!(check("https://api.openai.com/v1"), None);
    assert_eq!(check("http://127.0.0.1:1234/v1"), None);
}

/// What a reading of "Deu certo." gives, and whether a server had to be asked about it.
struct Reader {
    assistant: crate::Assistant,
    service: Service,
}

impl Reader {
    fn new(answers: &[&str]) -> (Self, Receiver<Asked>) {
        let answers = answers.iter().map(|answer| says(answer)).collect();
        let (address, asked) = server(answers, Duration::ZERO);
        let reader = Self {
            assistant: crate::Assistant::default(),
            service: service(address, "m"),
        };
        (reader, asked)
    }

    fn read(&self) -> Result<String, AssistantError> {
        let text = audie_user_text::UserText::new("Deu certo.");
        self.assistant
            .for_reading(&self.service, "Prepare.", &text, None, &Cancel::new())
            .map(|text| text.expose().to_owned())
    }

    fn test(&self) -> Result<String, AssistantError> {
        let text = audie_user_text::UserText::new("Deu certo.");
        self.assistant
            .for_reading_anew(&self.service, "Prepare.", &text, None, &Cancel::new())
            .map(|text| text.expose().to_owned())
    }
}

const CHATTY: &str =
    "Que bom! Quando quiser, envie o trecho que deseja preparar para leitura em voz alta.";
const REFUSED: Result<String, AssistantError> =
    Err(AssistantError::Unfaithful { reason: "too long" });

#[test]
fn another_effort_is_another_question() {
    let (mut reader, _asked) = Reader::new(&[CHATTY, "Deu certo."]);
    assert_eq!(reader.read(), REFUSED);
    reader.service.effort = Effort::High;
    assert_eq!(reader.read().as_deref(), Ok("Deu certo."));
    reader.service.effort = Effort::Automatic;
    assert_eq!(reader.read(), REFUSED);
}

#[test]
fn a_part_of_a_table_is_asked_with_the_names_of_its_columns_and_remembered_by_them() {
    let (reader, asked) = Reader::new(&["Nome: Rio. Área: 455.", "Serra: Rio. Cota: 455."]);
    let read = |columns: Option<&str>| {
        let columns = columns.map(audie_user_text::UserText::new);
        let text = audie_user_text::UserText::new("Rio, 455.");
        reader
            .assistant
            .for_reading(
                &reader.service,
                "Prepare.",
                &text,
                columns.as_ref(),
                &Cancel::new(),
            )
            .map(|text| text.expose().to_owned())
    };
    for _ in 0..2 {
        assert_eq!(
            read(Some("Nome, Área")).as_deref(),
            Ok("Nome: Rio. Área: 455.")
        );
        assert_eq!(
            read(Some("Serra, Cota")).as_deref(),
            Ok("Serra: Rio. Cota: 455.")
        );
    }
    let body = asked.recv().unwrap().body.to_string();
    assert!(
        body.contains(r"<columns>\nNome, Área\n</columns>"),
        "{body}"
    );
}

#[test]
fn a_test_always_asks_and_the_reading_after_it_gets_what_it_showed() {
    let (reader, asked) = Reader::new(&[CHATTY, CHATTY, "Deu certo."]);
    assert_eq!(reader.read(), REFUSED);
    assert_eq!(reader.test(), REFUSED);
    assert_eq!(reader.test().as_deref(), Ok("Deu certo."));
    assert_eq!(reader.read().as_deref(), Ok("Deu certo."));
    assert_eq!(asked.iter().count(), 3);
}

/// The server has one answer: a second question would find nobody there.
#[test]
fn a_text_read_again_is_not_asked_again_whatever_the_answer_was() {
    let again = |answer: &str| {
        let (reader, asked) = Reader::new(&[answer]);
        let answers = (reader.read(), reader.read());
        assert_eq!(asked.iter().count(), 1);
        answers
    };
    let good = Ok("Deu certo.".to_owned());
    assert_eq!(again("Deu certo."), (good.clone(), good));
    assert_eq!(again(CHATTY), (REFUSED, REFUSED));
}
