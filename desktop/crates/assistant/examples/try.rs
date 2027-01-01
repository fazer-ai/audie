//! Asks a real service, with the prompts of the app and texts that belong to nobody. The key comes
//! in `AUDIE_KEY`, so that it stays out of the list of processes:
//!
//! `AUDIE_KEY=… cargo run -p audie-assistant --example try -- https://api.openai.com/v1 [model] [pt]`
//!
//! Without a model it lists the ones of the service. With `pt` it asks in Portuguese.
#![allow(clippy::print_stdout, reason = "it is a program for the terminal")]

use std::error::Error;
use std::time::{Duration, Instant};

use audie_assistant::{Address, Assistant, ENGLISH, Effort, PORTUGUESE, Service, models};
use audie_speech::Cancel;
use audie_user_text::UserText;

const READ: &str = "A reunião c/ o time de dev é dia 10/05 às 15h, aprox. 45 min. O CNPJ é 12.345.678/0001-90 e o link é https://exemplo.com/pauta.";
// Not the correction the prompts have for an example.
const DICTATED: &str = "hum o orçamento ficou em vinte mil não desculpa vinte e dois mil reais e e precisa ser aprovado até segunda você consegue ver isso ponto de interrogação";

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1);
    let address = arguments.next().ok_or("the address of the service")?;
    let model = arguments.next();
    let texts = if arguments.next().as_deref() == Some("pt") {
        PORTUGUESE
    } else {
        ENGLISH
    };
    let service = Service {
        address: Address::parse(&address)?,
        model: model.clone().unwrap_or_default(),
        key: std::env::var("AUDIE_KEY").ok(),
        effort: Effort::Automatic,
        wait: Duration::from_secs(15),
    };
    let cancel = Cancel::default();
    if model.is_none() {
        for name in models(&service, &cancel)? {
            println!("{name}");
        }
        return Ok(());
    }
    let assistant = Assistant::default();
    let show = |what: &str, start: Instant, answer: Result<UserText, _>| match answer {
        Ok(text) => println!("{what} ({:.1?}): {}", start.elapsed(), text.expose()),
        Err(error) => println!("{what} ({:.1?}): FAILED {error}", start.elapsed()),
    };
    let start = Instant::now();
    let read = UserText::new(READ.to_owned());
    show(
        "reading",
        start,
        assistant.for_reading(&service, texts.reading, &read, None, &cancel),
    );
    let dictated = UserText::new(DICTATED.to_owned());
    for (id, prompt) in texts.dictation {
        let start = Instant::now();
        show(
            id,
            start,
            assistant.for_dictation(&service, prompt, &dictated, &cancel),
        );
    }
    Ok(())
}
