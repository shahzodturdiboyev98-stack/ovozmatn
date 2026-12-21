//! Eksport: TXT, SRT, VTT, DOCX, PDF, JSON, HTML, Markdown.
use crate::transcript::{Transcript, W, fmt_clock};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Format {
    Txt,
    Srt,
    Vtt,
    Docx,
    Pdf,
    Json,
    Html,
    Md,
}

impl Format {
    pub const ALL: [Format; 8] = [Format::Txt, Format::Srt, Format::Docx, Format::Pdf, Format::Vtt, Format::Json, Format::Html, Format::Md];
    pub fn ext(self) -> &'static str {
        match self {
            Format::Txt => "txt",
            Format::Srt => "srt",
            Format::Vtt => "vtt",
            Format::Docx => "docx",
            Format::Pdf => "pdf",
            Format::Json => "json",
            Format::Html => "html",
            Format::Md => "md",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Format::Txt => "TXT",
            Format::Srt => "SRT (Premiere Pro)",
            Format::Vtt => "VTT",
            Format::Docx => "DOCX (Word)",
            Format::Pdf => "PDF",
            Format::Json => "JSON",
            Format::Html => "HTML",
            Format::Md => "Markdown",
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Opts {
    pub timestamps: bool,
    pub speakers: bool,
    pub max_chars: usize,
    pub max_lines: usize,
    pub max_dur: f32,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { timestamps: false, speakers: true, max_chars: 42, max_lines: 2, max_dur: 6.0 }
    }
}

pub struct Cue {
    pub start: f32,
    pub end: f32,
    pub lines: Vec<String>,
    pub speaker: Option<usize>,
}

fn text_len(ws: &[W]) -> usize {
    crate::transcript::join_words(ws).chars().count()
}

fn ends_sentence(t: &str) -> bool {
    t.ends_with('.') || t.ends_with('?') || t.ends_with('!') || t.ends_with('…')
}

/// So'zlarni qatorlarga bo'ladi (har biri max_chars dan oshmasin), qatorlarni teng uzunlikka yaqinlashtiradi.
fn split_lines(ws: &[W], max_chars: usize, max_lines: usize) -> Vec<String> {
    let full = crate::transcript::join_words(ws);
    if full.chars().count() <= max_chars || max_lines <= 1 {
        return vec![full];
    }
    // ikki qatorga eng muvozanatli bo'linish
    let mut best: Option<(usize, usize)> = None;
    for i in 1..ws.len() {
        let a = text_len(&ws[..i]);
        let b = text_len(&ws[i..]);
        if a <= max_chars && b <= max_chars {
            let score = a.abs_diff(b);
            if best.is_none_or(|(_, s)| score < s) {
                best = Some((i, score));
            }
        }
    }
    match best {
        Some((i, _)) => vec![crate::transcript::join_words(&ws[..i]), crate::transcript::join_words(&ws[i..])],
        None => {
            // qatorlarni ochko'zlik bilan to'ldiramiz
            let mut lines = Vec::new();
            let mut cur: Vec<W> = Vec::new();
            for w in ws {
                cur.push(w.clone());
                if text_len(&cur) > max_chars && cur.len() > 1 {
                    let last = cur.pop().unwrap();
                    lines.push(crate::transcript::join_words(&cur));
                    cur = vec![last];
                }
            }
            if !cur.is_empty() {
                lines.push(crate::transcript::join_words(&cur));
            }
            lines
        }
    }
}

/// Bir segment so'zlarini subtitr bloklariga bo'lish: dinamik dasturlash bilan eng "chiroyli" bo'linishni tanlaydi
/// (bloklar sig'imdan oshmasin, tinish belgisida tugasin, juda qisqa bloklar bo'lmasin).
fn plan_breaks(ws: &[W], cap: usize, max_dur: f32) -> Vec<(usize, usize)> {
    let n = ws.len();
    let mut best = vec![f32::INFINITY; n + 1];
    let mut prev = vec![0usize; n + 1];
    best[0] = 0.0;
    for j in 1..=n {
        for i in (0..j).rev() {
            let len = text_len(&ws[i..j]);
            let dur = ws[j - 1].e - ws[i].s;
            let single = j - i == 1;
            if !single && (len > cap || dur > max_dur + 1.0) {
                break;
            }
            let last = ws[j - 1].t.trim();
            let mut c = 0.0f32;
            // tinish belgisi bilan tugash
            c += if ends_sentence(last) || j == n { 0.0 } else if last.ends_with(',') || last.ends_with(':') || last.ends_with(';') { 1.0 } else { 4.0 };
            // qisqa bloklar yoqmaydi
            if len < 16 && !(i == 0 && j == n) {
                c += 12.0 * (16 - len) as f32 / 16.0 + 4.0;
            }
            // sig'imni yaxshi to'ldirish
            c += ((cap - len.min(cap)) as f32 / cap as f32).powi(2) * 2.0;
            // blok ichidagi uzun pauzalar
            for k in i + 1..j {
                let g = ws[k].s - ws[k - 1].e;
                if g > 0.8 {
                    c += 6.0 * g;
                }
            }
            if dur > max_dur {
                c += 8.0 * (dur - max_dur);
            }
            let v = best[i] + c + 1.0;
            if v < best[j] {
                best[j] = v;
                prev[j] = i;
            }
        }
    }
    let mut out = Vec::new();
    let mut j = n;
    while j > 0 {
        let i = prev[j];
        out.push((i, j));
        j = i;
    }
    out.reverse();
    out
}

/// Subtitr bloklarini tuzadi.
pub fn cues(t: &Transcript, o: &Opts) -> Vec<Cue> {
    let cap = o.max_chars.max(10) * o.max_lines.max(1);
    let mut out = Vec::new();
    let diar = t.has_speakers() && o.speakers;
    for seg in &t.segments {
        let ws: Vec<W> = seg.timed_words().into_iter().filter(|w| !w.t.trim().is_empty()).collect();
        if ws.is_empty() {
            continue;
        }
        for (i, j) in plan_breaks(&ws, cap, o.max_dur) {
            let part = &ws[i..j];
            let lines = split_lines(part, o.max_chars.max(10), o.max_lines.max(1));
            out.push(Cue { start: part[0].s, end: part[part.len() - 1].e, lines, speaker: seg.speaker });
        }
    }
    // ketma-ket bloklar ustma-ust tushmasin; juda qisqa bloklar biroz uzaytiriladi
    for i in 0..out.len() {
        let next = out.get(i + 1).map(|c| c.start);
        let c = &mut out[i];
        if c.end - c.start < 0.7 {
            c.end = c.start + 0.7;
        }
        if let Some(n) = next {
            if c.end > n - 0.01 {
                c.end = (n - 0.01).max(c.start + 0.05);
            }
        }
        if diar {
            if let Some(sp) = c.speaker {
                let name = t.speaker_name(sp);
                c.lines[0] = format!("[{name}] {}", c.lines[0]);
            }
        }
    }
    out
}

fn ts(t: f32, sep: char) -> String {
    let ms = (t.max(0.0) * 1000.0).round() as u64;
    format!("{:02}:{:02}:{:02}{sep}{:03}", ms / 3_600_000, (ms / 60_000) % 60, (ms / 1000) % 60, ms % 1000)
}

pub fn srt(t: &Transcript, o: &Opts) -> String {
    let mut s = String::new();
    for (i, c) in cues(t, o).iter().enumerate() {
        s.push_str(&format!("{}\r\n{} --> {}\r\n{}\r\n\r\n", i + 1, ts(c.start, ','), ts(c.end, ','), c.lines.join("\r\n")));
    }
    s
}

pub fn vtt(t: &Transcript, o: &Opts) -> String {
    let mut s = String::from("WEBVTT\n\n");
    for c in cues(t, o) {
        s.push_str(&format!("{} --> {}\n{}\n\n", ts(c.start, '.'), ts(c.end, '.'), c.lines.join("\n")));
    }
    s
}

fn para_prefix(t: &Transcript, o: &Opts, sp: Option<usize>, start: f32) -> String {
    let mut p = String::new();
    if o.timestamps {
        p.push_str(&format!("[{}] ", fmt_clock(start)));
    }
    if o.speakers && t.has_speakers() {
        if let Some(k) = sp {
            p.push_str(&format!("{}: ", t.speaker_name(k)));
        }
    }
    p
}

pub fn txt(t: &Transcript, o: &Opts) -> String {
    t.paragraphs()
        .into_iter()
        .map(|(sp, st, txt)| format!("{}{}", para_prefix(t, o, sp, st), txt))
        .collect::<Vec<_>>()
        .join("\r\n\r\n")
}

pub fn md(t: &Transcript, o: &Opts) -> String {
    let mut s = format!("# {}\n\n", t.title);
    for (sp, st, txt) in t.paragraphs() {
        let mut pre = String::new();
        if o.timestamps {
            pre.push_str(&format!("`{}` ", fmt_clock(st)));
        }
        if o.speakers && t.has_speakers() {
            if let Some(k) = sp {
                pre.push_str(&format!("**{}:** ", t.speaker_name(k)));
            }
        }
        s.push_str(&format!("{pre}{txt}\n\n"));
    }
    s
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn html(t: &Transcript, o: &Opts) -> String {
    let mut body = String::new();
    for (sp, st, txt) in t.paragraphs() {
        body.push_str("<p>");
        if o.timestamps {
            body.push_str(&format!("<span class=\"ts\">{}</span> ", fmt_clock(st)));
        }
        if o.speakers && t.has_speakers() {
            if let Some(k) = sp {
                body.push_str(&format!("<b class=\"sp\">{}:</b> ", esc(&t.speaker_name(k))));
            }
        }
        body.push_str(&esc(&txt));
        body.push_str("</p>\n");
    }
    format!(
        "<!DOCTYPE html>\n<html lang=\"uz\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title>\
<style>body{{font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif;max-width:760px;margin:48px auto;padding:0 20px;line-height:1.65;color:#1d1d1f}}\
h1{{font-size:26px;margin-bottom:4px}}.meta{{color:#86868b;font-size:13px;margin-bottom:28px}}.ts{{color:#2a7de1;font-variant-numeric:tabular-nums;font-size:13px}}.sp{{color:#111}}</style></head>\
<body><h1>{title}</h1><div class=\"meta\">{dur} · {created}</div>\n{body}</body></html>",
        title = esc(&t.title),
        dur = fmt_clock(t.duration),
        created = esc(&t.created.chars().take(16).collect::<String>().replace('T', " ")),
    )
}

pub fn json(t: &Transcript) -> String {
    serde_json::to_string_pretty(t).unwrap_or_default()
}

pub fn docx(t: &Transcript, o: &Opts, path: &Path) -> Result<(), String> {
    use docx_rs::*;
    let mut doc = Docx::new().add_paragraph(Paragraph::new().add_run(Run::new().add_text(&t.title).bold().size(32)));
    doc = doc.add_paragraph(
        Paragraph::new().add_run(Run::new().add_text(format!("{} · {}", fmt_clock(t.duration), t.created.chars().take(16).collect::<String>().replace('T', " "))).color("888888").size(18)),
    );
    for (sp, st, txt) in t.paragraphs() {
        let mut p = Paragraph::new();
        if o.timestamps {
            p = p.add_run(Run::new().add_text(format!("[{}] ", fmt_clock(st))).color("2A7DE1").size(20));
        }
        if o.speakers && t.has_speakers() {
            if let Some(k) = sp {
                p = p.add_run(Run::new().add_text(format!("{}: ", t.speaker_name(k))).bold().size(22));
            }
        }
        p = p.add_run(Run::new().add_text(txt).size(22));
        doc = doc.add_paragraph(p);
    }
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    doc.build().pack(f).map_err(|e| e.to_string())?;
    Ok(())
}

static FONT_R: &[u8] = include_bytes!("../assets/fonts/DejaVuSans.ttf");
static FONT_B: &[u8] = include_bytes!("../assets/fonts/DejaVuSans-Bold.ttf");

pub fn pdf(t: &Transcript, o: &Opts, path: &Path) -> Result<(), String> {
    use genpdf::{Element, elements, fonts, style};
    let fd = |b: &'static [u8]| fonts::FontData::new(b.to_vec(), None).map_err(|e| e.to_string());
    let family = fonts::FontFamily { regular: fd(FONT_R)?, bold: fd(FONT_B)?, italic: fd(FONT_R)?, bold_italic: fd(FONT_B)? };
    let mut doc = genpdf::Document::new(family);
    doc.set_title(t.title.clone());
    let mut deco = genpdf::SimplePageDecorator::new();
    deco.set_margins(18);
    doc.set_page_decorator(deco);
    doc.set_font_size(11);
    doc.set_line_spacing(1.35);
    doc.push(elements::Paragraph::new(t.title.clone()).styled(style::Style::new().bold().with_font_size(18)));
    doc.push(
        elements::Paragraph::new(format!("{} · {}", fmt_clock(t.duration), t.created.chars().take(16).collect::<String>().replace('T', " ")))
            .styled(style::Style::new().with_font_size(9).with_color(style::Color::Rgb(130, 130, 130))),
    );
    doc.push(elements::Break::new(1));
    for (sp, st, txt) in t.paragraphs() {
        let mut p = elements::Paragraph::default();
        if o.timestamps {
            p.push_styled(format!("[{}] ", fmt_clock(st)), style::Style::new().with_color(style::Color::Rgb(42, 125, 225)).with_font_size(9));
        }
        if o.speakers && t.has_speakers() {
            if let Some(k) = sp {
                p.push_styled(format!("{}: ", t.speaker_name(k)), style::Style::new().bold());
            }
        }
        p.push(txt);
        doc.push(p);
        doc.push(elements::Break::new(0.6));
    }
    doc.render_to_file(path).map_err(|e| e.to_string())
}

pub fn write(t: &Transcript, f: Format, o: &Opts, path: &Path) -> Result<(), String> {
    let text = match f {
        Format::Docx => return docx(t, o, path),
        Format::Pdf => return pdf(t, o, path),
        Format::Txt => txt(t, o),
        Format::Srt => srt(t, o),
        Format::Vtt => vtt(t, o),
        Format::Json => json(t),
        Format::Html => html(t, o),
        Format::Md => md(t, o),
    };
    // TXT Bloknotda to'g'ri ochilishi uchun UTF-8 BOM bilan; SRT esa BOM siz (Premiere uchun)
    let mut bytes = Vec::new();
    if matches!(f, Format::Txt) {
        bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    bytes.extend_from_slice(text.as_bytes());
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

pub fn safe_name(s: &str) -> String {
    let mut o: String = s
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' || c == '.' { c } else { '_' })
        .collect();
    o = o.trim().trim_matches('.').to_string();
    if o.chars().count() > 80 {
        o = o.chars().take(80).collect();
    }
    if o.is_empty() { "transkript".into() } else { o }
}
