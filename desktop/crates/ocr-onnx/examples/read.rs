//! `read <folder of the model> <threads> <picture.png>...`: the text of each picture, the time and
//! the memory, as lines of JSON.
#![allow(
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "a tool for who works on this"
)]

use std::time::Instant;

use audie_ocr_onnx::{Picture, Reader};
use audie_platform::picture::text_of;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let runtime = ort::init().with_telemetry(false).build().unwrap();
    for file in &args[2..] {
        let picture = open(file);
        let start = Instant::now();
        let mut reader =
            Reader::load(&runtime, args[0].as_ref(), args[1].parse().unwrap()).unwrap();
        let loaded = start.elapsed();
        let lines = reader.read(&picture, &|| false).unwrap();
        let text = text_of(&lines).into_exposed();
        println!(
            "{{\"file\":{file:?},\"load\":{:.2},\"read\":{:.2},\"peak\":{:?},\"text\":{}}}",
            loaded.as_secs_f32(),
            (start.elapsed() - loaded).as_secs_f32(),
            peak(),
            json(&text)
        );
    }
}

fn json(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", escaped.replace('\n', "\\n").replace('\t', "\\t"))
}

/// The most memory it had at once, on Linux.
fn peak() -> String {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find_map(|line| line.strip_prefix("VmHWM:"));
    line.unwrap_or_default().trim().to_owned()
}

fn open(file: &str) -> Picture {
    let mut decoder =
        png::Decoder::new(std::io::BufReader::new(std::fs::File::open(file).unwrap()));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().unwrap();
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
    let samples = info.color_type.samples();
    assert!(samples >= 3, "{file} has no colors");
    let points = bytes[..info.buffer_size()].chunks(samples);
    let points = points.flat_map(|point| point[..3].to_vec()).collect();
    Picture::new(info.width as usize, info.height as usize, points).unwrap()
}
