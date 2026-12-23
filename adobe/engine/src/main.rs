//! ovozmatn-engine <fayl.wav> --out <natija.json> [--script latin|cyrillic|mixed]
//! stdout: har qatorda bitta JSON — {"progress":0.42} ... {"done":true} yoki {"error":"..."}
#![allow(dead_code)]
#[path = "../../../src/asr.rs"]
mod asr;
#[path = "../../../src/transcript.rs"]
mod transcript;
mod wav;

use std::io::Write;

fn say(v: serde_json::Value) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{v}");
    let _ = o.flush();
}

fn run() -> Result<(), String> {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let (mut input, mut out, mut script) = (None, None, asr::Script::Latin);
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.to_str() {
            Some("--out") => out = it.next(),
            Some("--script") => {
                script = match it.next().as_deref().and_then(|s| s.to_str()) {
                    Some("cyrillic") => asr::Script::Cyrillic,
                    Some("mixed") => asr::Script::Mixed,
                    _ => asr::Script::Latin,
                }
            }
            _ => input = Some(a),
        }
    }
    let input = input.ok_or("fayl ko'rsatilmadi")?;
    let out = out.ok_or("--out ko'rsatilmadi")?;
    let mut rd = wav::Reader::open(input.as_ref())?;
    let total = rd.duration();
    let eng = asr::Engine::load(std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2))?;
    let mut err = None;
    let segs = asr::transcribe_stream(
        &eng,
        script,
        asr::Apostrophe::Ascii,
        &[],
        || match rd.next_chunk() {
            Ok(c) => c,
            Err(e) => {
                err = Some(e);
                None
            }
        },
        |p, _| say(serde_json::json!({"progress": if total > 0.0 { (p as f64 / total).min(1.0) } else { 0.0 }})),
        &|| false,
    )?;
    if let Some(e) = err {
        return Err(e);
    }
    let words: Vec<_> = segs
        .iter()
        .enumerate()
        .flat_map(|(i, s)| s.words.iter().map(move |w| serde_json::json!({"t": w.t.trim(), "s": w.s, "e": w.e, "j": w.join, "g": i})))
        .filter(|w| w["t"] != "")
        .collect();
    std::fs::write(&out, serde_json::json!({"duration": total, "words": words}).to_string()).map_err(|e| e.to_string())?;
    say(serde_json::json!({"done": true}));
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        say(serde_json::json!({"error": e}));
        std::process::exit(1);
    }
}
