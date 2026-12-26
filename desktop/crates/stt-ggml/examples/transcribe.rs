//! Transcribes a 16 kHz mono WAV file and says how long each step took, to compare models and
//! processors: `cargo run --release -p audie-stt-ggml --example transcribe -- MODEL WAV [cpu] [LANGUAGE]`.

#![allow(clippy::print_stdout, reason = "a command line program")]

use std::error::Error;
use std::path::Path;
use std::time::Instant;

use audie_speech::{Cancel, SttOptions, Transcriber};
use audie_stt_ggml::{Compute, Runtime};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(model), Some(wav)) = (args.next(), args.next()) else {
        return Err("usage: transcribe MODEL WAV [cpu] [LANGUAGE]".into());
    };
    let (mut compute, mut language) = (Compute::Gpu, None);
    for arg in args {
        if arg == "cpu" {
            compute = Compute::Cpu;
        } else {
            language = Some(arg);
        }
    }

    let mut wav = hound::WavReader::open(wav)?;
    let spec = wav.spec();
    if (spec.sample_rate, spec.channels, spec.bits_per_sample) != (16_000, 1, 16) {
        return Err(format!("not 16 kHz, mono and 16 bits: {spec:?}").into());
    }
    let pcm = wav
        .samples::<i16>()
        .map(|sample| Ok(f32::from(sample?) / 32_768.0))
        .collect::<Result<Vec<f32>, hound::Error>>()?;

    let started = Instant::now();
    let runtime = Runtime::start(compute)?;
    println!("start  {:>8.0?}", started.elapsed());
    let started = Instant::now();
    let mut engine = runtime.load_transcriber(Path::new(&model), compute)?;
    println!("load   {:>8.0?}", started.elapsed());

    let options = SttOptions { language };
    // The first run also pays for what the engine prepares once.
    for run in 1..=2 {
        let started = Instant::now();
        let heard = engine.transcribe(&pcm, &options, &Cancel::new())?;
        println!(
            "run {run}  {:>8.0?} for {:.1} s of sound, {:?}\n{}",
            started.elapsed(),
            pcm.len() as f64 / 16_000.0,
            heard.language,
            heard.text.expose()
        );
    }
    Ok(())
}
