//! Telegram tinyasr modeli bilan ishlash: fayllarni va jonli nutqni matnga aylantirish.
use crate::transcript::{Segment, Transcript, W};
use std::sync::Arc;

static ASR_MODEL: &[u8] = include_bytes!("../assets/models/uz.tzf");
static VAD_MODEL: &[u8] = include_bytes!("../assets/models/silero_vad.onnx");
static PARA_MODEL: &[u8] = include_bytes!("../assets/models/tinypar.tpar");

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum Script {
    #[default]
    Latin,
    Cyrillic,
    /// Lotin, ruscha so'zlar kirillda qoladi.
    Mixed,
}

impl Script {
    pub fn lang_code(self) -> &'static str {
        match self {
            Script::Latin => "uz-Latn",
            Script::Cyrillic => "uz-Cyrl",
            Script::Mixed => "uz-Latin-Russian",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum Apostrophe {
    /// o' g' (oddiy klaviatura belgisi)
    #[default]
    Ascii,
    /// oʻ gʻ (rasmiy imlo, U+02BB)
    Turned,
}

/// Model o'zbek lotinini turkcha harflar bilan chiqaradi (ş ç ö ğ). Ularni o'zbek imlosiga o'tkazamiz.
pub fn fix_letters(s: &str, ap: Apostrophe) -> String {
    let q = match ap {
        Apostrophe::Ascii => '\'',
        Apostrophe::Turned => '\u{02BB}',
    };
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 8);
    for (i, &c) in chars.iter().enumerate() {
        // Katta harfdan keyin ham katta harf kelsa (SHU), ikkinchi harf ham katta bo'ladi.
        let next_upper = chars.get(i + 1).is_some_and(|n| n.is_uppercase());
        let prev_upper = i > 0 && chars[i - 1].is_uppercase();
        let all_caps = next_upper || (prev_upper && !chars.get(i + 1).is_some_and(|n| n.is_lowercase()));
        match c {
            'ş' => out.push_str("sh"),
            'ç' => out.push_str("ch"),
            'Ş' => out.push_str(if all_caps { "SH" } else { "Sh" }),
            'Ç' => out.push_str(if all_caps { "CH" } else { "Ch" }),
            'ö' => {
                out.push('o');
                out.push(q)
            }
            'Ö' => {
                out.push('O');
                out.push(q)
            }
            'ğ' => {
                out.push('g');
                out.push(q)
            }
            'Ğ' => {
                out.push('G');
                out.push(q)
            }
            'ı' => out.push('i'),
            'ü' => out.push('u'),
            'Ü' => out.push('U'),
            '\'' | '\u{2019}' | '\u{02BC}' | '\u{02BB}' | '`' => out.push(match ap {
                // tutuq belgisi (ma'no, san'at) va o'/g' bir xil belgida bo'lsin
                Apostrophe::Ascii => '\'',
                Apostrophe::Turned => {
                    let prev = if i > 0 { chars[i - 1] } else { ' ' };
                    if matches!(prev, 'o' | 'O' | 'g' | 'G') { '\u{02BB}' } else { '\u{02BC}' }
                }
            }),
            _ => out.push(c),
        }
    }
    out
}

pub struct Engine {
    pub models: tinyasr::Models,
}

impl Engine {
    pub fn load(threads: usize) -> Result<Arc<Engine>, String> {
        let mut m = tinyasr::Models::load(tinyasr::Files { asr: ASR_MODEL, vad: VAD_MODEL }).map_err(|e| e.to_string())?;
        m.set_para(Some(PARA_MODEL)).map_err(|e| e.to_string())?;
        m.set_threads(threads.max(1));
        Ok(Arc::new(Engine { models: m }))
    }
}

pub fn conv_words(ws: Vec<tinyasr::Word>, ap: Apostrophe) -> Vec<W> {
    ws.into_iter()
        .map(|w| W { t: fix_letters(&w.text, ap), s: w.start, e: w.end, join: w.join })
        .collect()
}

/// Tayyor yozuvni bo'laklab matnga aylantirish. `next_audio` 16 kHz mono namunalarni qaytaradi (None: tugadi).
/// `progress(position_s)` har bo'lakdan keyin chaqiriladi; `cancel` true bo'lsa to'xtaydi.
pub fn transcribe_stream(
    eng: &Engine,
    script: Script,
    ap: Apostrophe,
    hotwords: &[String],
    mut next_audio: impl FnMut() -> Option<Vec<f32>>,
    mut progress: impl FnMut(f32, &[Segment]),
    cancel: &dyn Fn() -> bool,
) -> Result<Vec<Segment>, String> {
    let code = std::env::var("OVOZMATN_LANG").unwrap_or_else(|_| script.lang_code().to_string());
    let mut t = tinyasr::Transcription::new(&eng.models, &[code.as_str()], tinyasr::DEFAULT_BEAM);
    if !hotwords.is_empty() {
        let p: Vec<&str> = hotwords.iter().map(|s| s.as_str()).collect();
        t.set_context_phrases(&p, 0.0);
    }
    let mut segs: Vec<Segment> = Vec::new();
    let mut pending_para = false;
    let take = |ws: Vec<tinyasr::Word>, segs: &mut Vec<Segment>, pending_para: &mut bool| {
        let mut cur: Vec<W> = Vec::new();
        for w in conv_words(ws, ap) {
            if w.t == "\n" || w.t == "\n\n" {
                if !cur.is_empty() {
                    segs.push(Segment::from_words(std::mem::take(&mut cur), None, *pending_para));
                    *pending_para = false;
                }
                if w.t == "\n\n" {
                    *pending_para = true;
                }
                continue;
            }
            cur.push(w);
        }
        if !cur.is_empty() {
            segs.push(Segment::from_words(cur, None, *pending_para));
            *pending_para = false;
        }
    };
    loop {
        if cancel() {
            return Err("cancelled".into());
        }
        match next_audio() {
            Some(pcm) => {
                t.push(&pcm);
                while let Some(ws) = t.next() {
                    take(ws, &mut segs, &mut pending_para);
                }
                progress(t.position(), &segs);
            }
            None => break,
        }
    }
    t.finish();
    while let Some(ws) = t.next() {
        if cancel() {
            return Err("cancelled".into());
        }
        take(ws, &mut segs, &mut pending_para);
        progress(t.position(), &segs);
    }
    Ok(segs)
}

pub fn make_transcript(title: String, source: String, duration: f32, engine: &str, segments: Vec<Segment>) -> Transcript {
    Transcript {
        id: crate::transcript::new_id(),
        title,
        source,
        created: chrono::Local::now().to_rfc3339(),
        duration,
        engine: engine.to_string(),
        speakers: Vec::new(),
        segments,
    }
}

/// Jonli diktovka uchun holat: tasdiqlangan so'zlar + hali o'zgarishi mumkin bo'lgan qism.
#[derive(Default, Clone)]
pub struct LiveText {
    pub committed: Vec<W>,
    pub open: Vec<W>,
    pub tail: Vec<W>,
}

impl LiveText {
    pub fn apply(&mut self, e: tinyasr::Event, ap: Apostrophe) {
        match e {
            tinyasr::Event::Commit(ws) => {
                self.committed.extend(conv_words(ws, ap));
                self.open.clear();
                self.tail.clear();
            }
            tinyasr::Event::Replace(ws) => {
                self.committed = conv_words(ws, ap);
                self.open.clear();
                self.tail.clear();
            }
            tinyasr::Event::Partial { open, tail } => {
                self.open = conv_words(open, ap);
                self.tail = conv_words(tail, ap);
            }
            _ => {}
        }
    }

    pub fn final_text(&self) -> String {
        let mut out = String::new();
        let mut cur: Vec<W> = Vec::new();
        for w in &self.committed {
            if w.t == "\n" || w.t == "\n\n" {
                if !cur.is_empty() {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(&crate::transcript::join_words(&cur));
                    cur.clear();
                }
                if !out.is_empty() {
                    out.push_str(&w.t);
                    // keyingi so'z oldidan bo'sh joy qo'yilmasin
                    out.push('\u{0}');
                }
                continue;
            }
            cur.push(w.clone());
        }
        if !cur.is_empty() {
            if !out.is_empty() && !out.ends_with('\u{0}') {
                out.push(' ');
            }
            out.push_str(&crate::transcript::join_words(&cur));
        }
        out.replace('\u{0}', "").trim().to_string()
    }

    /// (tasdiqlangan, ishonchsiz) matn — oynada ko'rsatish uchun.
    pub fn display(&self) -> (String, String) {
        let c: Vec<W> = self.committed.iter().filter(|w| w.t != "\n" && w.t != "\n\n").cloned().collect();
        let mut o = self.open.clone();
        o.extend(self.tail.iter().cloned());
        (crate::transcript::join_words(&c), crate::transcript::join_words(&o))
    }
}
