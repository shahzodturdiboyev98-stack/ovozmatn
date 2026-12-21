//! Ixtiyoriy: ElevenLabs Scribe API (o'z API kalitingiz bilan).
use crate::transcript::{Segment, W};
use std::path::Path;

#[derive(serde::Deserialize)]
struct Resp {
    #[serde(default)]
    words: Vec<RW>,
}

#[derive(serde::Deserialize)]
struct RW {
    text: String,
    #[serde(default)]
    start: Option<f32>,
    #[serde(default)]
    end: Option<f32>,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    speaker_id: Option<String>,
}

pub fn transcribe(key: &str, model: &str, audio: &Path, diarize: bool, ap: crate::asr::Apostrophe) -> Result<Vec<Segment>, String> {
    if key.trim().is_empty() {
        return Err("ElevenLabs API key is empty".into());
    }
    let data = std::fs::read(audio).map_err(|e| e.to_string())?;
    let boundary = format!("----ovozmatn{}", chrono::Local::now().timestamp_nanos_opt().unwrap_or(0));
    let mut body: Vec<u8> = Vec::with_capacity(data.len() + 1024);
    let mut field = |name: &str, val: &str| {
        body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{val}\r\n").as_bytes());
    };
    field("model_id", if model.trim().is_empty() { "scribe_v2" } else { model.trim() });
    field("language_code", "uz");
    field("diarize", if diarize { "true" } else { "false" });
    field("timestamps_granularity", "word");
    field("tag_audio_events", "false");
    body.extend_from_slice(
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.flac\"\r\nContent-Type: audio/flac\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(&data);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(3600)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut resp = agent
        .post("https://api.elevenlabs.io/v1/speech-to-text")
        .header("xi-api-key", key.trim())
        .header("Content-Type", &format!("multipart/form-data; boundary={boundary}"))
        .send(&body[..])
        .map_err(|e| format!("ElevenLabs: {e}"))?;
    let status = resp.status();
    let text = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
    if !status.is_success() {
        let short: String = text.chars().take(300).collect();
        return Err(format!("ElevenLabs {}: {short}", status.as_u16()));
    }
    let r: Resp = serde_json::from_str(&text).map_err(|e| format!("ElevenLabs JSON: {e}"))?;
    Ok(segment_words(r.words, ap))
}

fn segment_words(ws: Vec<RW>, ap: crate::asr::Apostrophe) -> Vec<Segment> {
    let mut map: Vec<String> = Vec::new();
    let mut segs: Vec<Segment> = Vec::new();
    let mut cur: Vec<W> = Vec::new();
    let mut cur_sp: Option<usize> = None;
    let push = |cur: &mut Vec<W>, sp: Option<usize>, segs: &mut Vec<Segment>| {
        if !cur.is_empty() {
            let para = segs.last().is_some_and(|l: &Segment| l.speaker != sp);
            segs.push(Segment::from_words(std::mem::take(cur), sp, para));
        }
    };
    for w in ws {
        if w.kind != "word" {
            continue;
        }
        let (Some(s), Some(e)) = (w.start, w.end) else { continue };
        let sp = w.speaker_id.map(|id| match map.iter().position(|m| *m == id) {
            Some(i) => i,
            None => {
                map.push(id);
                map.len() - 1
            }
        });
        let t = crate::asr::fix_letters(w.text.trim(), ap);
        let long = cur.first().is_some_and(|f| e - f.s > 20.0);
        let pause = cur.last().is_some_and(|l| s - l.e > 1.2);
        let after_sentence = cur.last().is_some_and(|l| {
            let lt = l.t.trim_end();
            (lt.ends_with('.') || lt.ends_with('?') || lt.ends_with('!')) && cur.len() > 6
        });
        if !cur.is_empty() && (sp != cur_sp || long || pause || after_sentence) {
            push(&mut cur, cur_sp, &mut segs);
        }
        cur_sp = sp;
        cur.push(W { t, s, e, join: false });
    }
    push(&mut cur, cur_sp, &mut segs);
    segs
}
