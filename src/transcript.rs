//! Transkript ma'lumotlari: segmentlar, so'zlar va ularning vaqtlari.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct W {
    pub t: String,
    pub s: f32,
    pub e: f32,
    #[serde(default)]
    pub join: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Segment {
    pub start: f32,
    pub end: f32,
    #[serde(default)]
    pub speaker: Option<usize>,
    pub text: String,
    #[serde(default)]
    pub words: Vec<W>,
    /// Matn qo'lda o'zgartirilgan: so'z vaqtlari matndan qayta taqsimlanadi.
    #[serde(default)]
    pub edited: bool,
    /// Shu segmentdan yangi xatboshi boshlanadi.
    #[serde(default)]
    pub para: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Transcript {
    pub id: String,
    pub title: String,
    pub source: String,
    pub created: String,
    pub duration: f32,
    pub engine: String,
    #[serde(default)]
    pub speakers: Vec<String>,
    pub segments: Vec<Segment>,
}

pub fn join_words(ws: &[W]) -> String {
    let mut out = String::new();
    for w in ws {
        let t = w.t.trim();
        if t.is_empty() {
            continue;
        }
        if !out.is_empty() && !w.join && !starts_with_closing(t) {
            out.push(' ');
        }
        out.push_str(t);
    }
    out
}

fn starts_with_closing(t: &str) -> bool {
    matches!(t.chars().next(), Some(',' | '.' | '!' | '?' | ':' | ';' | ')' | '»'))
}

impl Segment {
    pub fn from_words(words: Vec<W>, speaker: Option<usize>, para: bool) -> Segment {
        let start = words.first().map(|w| w.s).unwrap_or(0.0);
        let end = words.last().map(|w| w.e).unwrap_or(start);
        Segment { start, end, speaker, text: join_words(&words), words, edited: false, para }
    }

    /// So'zlar va vaqtlari. Matn tahrirlangan bo'lsa, vaqt segment ichida harf soniga qarab taqsimlanadi.
    pub fn timed_words(&self) -> Vec<W> {
        if !self.edited && !self.words.is_empty() {
            return self.words.clone();
        }
        let toks: Vec<&str> = self.text.split_whitespace().collect();
        if toks.is_empty() {
            return Vec::new();
        }
        let total: usize = toks.iter().map(|t| t.chars().count().max(1)).sum();
        let dur = (self.end - self.start).max(0.01);
        let mut t = self.start;
        toks.iter()
            .map(|tok| {
                let d = dur * tok.chars().count().max(1) as f32 / total as f32;
                let w = W { t: tok.to_string(), s: t, e: t + d, join: false };
                t += d;
                w
            })
            .collect()
    }
}

impl Transcript {
    pub fn speaker_name(&self, i: usize) -> String {
        self.speakers.get(i).cloned().unwrap_or_else(|| format!("Speaker {}", i + 1))
    }

    pub fn has_speakers(&self) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        for s in &self.segments {
            if let Some(k) = s.speaker {
                seen.insert(k);
            }
        }
        seen.len() > 1
    }

    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for (i, s) in self.segments.iter().enumerate() {
            if i > 0 {
                out.push_str(if s.para { "\n\n" } else { " " });
            }
            out.push_str(s.text.trim());
        }
        out
    }

    /// Bir xil spikerning ketma-ket segmentlarini bitta xatboshi sifatida beradi.
    pub fn paragraphs(&self) -> Vec<(Option<usize>, f32, String)> {
        let mut out: Vec<(Option<usize>, f32, String)> = Vec::new();
        let diar = self.has_speakers();
        for s in &self.segments {
            let t = s.text.trim();
            if t.is_empty() {
                continue;
            }
            let new = match out.last() {
                None => true,
                Some(last) => s.para || (diar && last.0 != s.speaker),
            };
            if new {
                out.push((s.speaker, s.start, t.to_string()));
            } else if let Some(last) = out.last_mut() {
                last.2.push(' ');
                last.2.push_str(t);
            }
        }
        out
    }
}

pub fn fmt_clock(t: f32) -> String {
    let t = t.max(0.0) as u64;
    let (h, m, s) = (t / 3600, (t / 60) % 60, t % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

pub fn new_id() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string()
}
