//! Buyruq qatori rejimi (sinov va avtomatlashtirish uchun):
//!   ovozmatn --cli <fayl> [--out papka] [--speakers N|auto] [--script latin|cyrillic|mixed]
use crate::{asr, audio, diar, export, tools};
use std::path::PathBuf;

pub fn run(args: &[String]) -> i32 {
    let mut input = None;
    let mut out = PathBuf::from(".");
    let mut speakers: Option<usize> = None;
    let mut script = asr::Script::Latin;
    let mut fake = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => { i += 1; out = PathBuf::from(&args[i]); }
            "--speakers" => { i += 1; speakers = Some(args[i].parse().unwrap_or(0)); }
            "--script" => { i += 1; script = match args[i].as_str() { "cyrillic" => asr::Script::Cyrillic, "mixed" => asr::Script::Mixed, _ => asr::Script::Latin }; }
            "--fake-words" => fake = true,
            s => input = Some(PathBuf::from(s)),
        }
        i += 1;
    }
    let Some(mut input) = input else { eprintln!("fayl ko'rsatilmadi"); return 2; };
    let Some(ff) = tools::find("ffmpeg") else { eprintln!("ffmpeg topilmadi"); return 2; };
    let url = input.to_string_lossy().to_string();
    let mut url_title = None;
    let mut downloaded = false;
    if tools::is_url(&url) {
        let Some(y) = tools::find("yt-dlp") else { eprintln!("yt-dlp topilmadi"); return 2; };
        match tools::download_link(&y, &ff, tools::find("deno").as_deref(), &url, "", "", |p, t| eprint!("\r{:.0}% {t}   ", p * 100.0), &|| false) {
            Ok(d) => { eprintln!(); input = d.path; url_title = Some(d.title); downloaded = true; }
            Err(e) => { eprintln!("{e}"); return 1; }
        }
    }
    let t0 = std::time::Instant::now();
    let eng = asr::Engine::load(std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2)).unwrap();
    let mut dec = audio::Decoder::open(&ff, &input).unwrap();
    let mut pcm_all: Vec<f32> = Vec::new();
    let segs = asr::transcribe_stream(&eng, script, asr::Apostrophe::Ascii, &[], || { let c = dec.next_chunk(); if let Some(c) = &c { pcm_all.extend_from_slice(c); } c }, |_p, _s| {}, &|| false).unwrap();
    let dur = pcm_all.len() as f32 / 16000.0;
    let segs = if fake {
        // diarizatsiyani sinash uchun: butun yozuv bo'ylab 0.4 s lik soxta so'zlar, 5 s lik segmentlar
        let mut v = Vec::new();
        let mut t = 0.0f32;
        while t + 5.0 <= dur {
            let ws: Vec<crate::transcript::W> = (0..12).map(|k| crate::transcript::W { t: format!("{:.1}", t + k as f32 * 0.4), s: t + k as f32 * 0.4, e: t + k as f32 * 0.4 + 0.38, join: false }).collect();
            v.push(crate::transcript::Segment::from_words(ws, None, false));
            t += 4.8;
        }
        v
    } else { segs };
    eprintln!("ASR: {:.1}s ({:.1}s audio), {} segments", t0.elapsed().as_secs_f32(), dur, segs.len());
    let segs = if let Some(n) = speakers {
        let t1 = std::time::Instant::now();
        let p = diar::download_model(|_, _| {}).unwrap();
        let e = diar::Embedder::load(&p).unwrap();
        let s = diar::diarize(&e, &pcm_all, segs, n, &mut |_| {});
        eprintln!("diar: {:.1}s", t1.elapsed().as_secs_f32());
        s
    } else { segs };
    let title = url_title.unwrap_or_else(|| input.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
    let t = asr::make_transcript(title.clone(), input.display().to_string(), dur, "tinyasr", segs);
    let _ = std::fs::create_dir_all(&out);
    let o = export::Opts { timestamps: true, ..Default::default() };
    for f in export::Format::ALL {
        let p = out.join(format!("{}.{}", export::safe_name(&title), f.ext()));
        if let Err(e) = export::write(&t, f, &o, &p) { eprintln!("{:?}: {e}", f); }
    }
    let _ = crate::history::save(&t);
    if downloaded {
        if let Some(d) = input.parent() { let _ = std::fs::remove_dir_all(d); }
    }
    println!("{}", export::txt(&t, &o));
    0
}
