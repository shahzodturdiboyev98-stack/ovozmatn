//! Spikerlarni internetsiz ajratish: CAM++ ovoz-izi modeli (3D-Speaker, sherpa-onnx orqali tarqatiladi)
//! va agglomerativ klasterlash. Model birinchi kerak bo'lganda yuklab olinadi (~29 MB).
use crate::transcript::{Segment, W};
use std::path::{Path, PathBuf};
use tract_onnx::prelude::*;

pub const MODEL_URL: &str =
    "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx";
pub const MODEL_FILE: &str = "campplus_sv_16k.onnx";

pub fn model_path() -> PathBuf {
    crate::tools::bin_dir().join(MODEL_FILE)
}

pub fn download_model(mut progress: impl FnMut(u64, u64)) -> Result<PathBuf, String> {
    use std::io::{Read, Write};
    let dest = model_path();
    if dest.is_file() {
        return Ok(dest);
    }
    let resp = ureq::get(MODEL_URL).call().map_err(|e| format!("speaker model: {e}"))?;
    let total: u64 = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut body = resp.into_body();
    let mut rd = body.as_reader();
    let tmp = dest.with_extension("download");
    let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 1 << 16];
    let mut got = 0;
    loop {
        let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        progress(got, total);
    }
    drop(f);
    std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    Ok(dest)
}

// ---------- Kaldi-uslubidagi fbank (80 mel) ----------

pub struct Fbank {
    fft: std::sync::Arc<dyn rustfft::Fft<f32>>,
    window: Vec<f32>,
    mel: Vec<(usize, Vec<f32>)>, // (boshlang'ich bin, og'irliklar)
}

const FLEN: usize = 400;
const FSHIFT: usize = 160;
const NFFT: usize = 512;
const NMEL: usize = 80;

impl Fbank {
    pub fn new() -> Fbank {
        let mut planner = rustfft::FftPlanner::new();
        let fft = planner.plan_fft_forward(NFFT);
        let window: Vec<f32> = (0..FLEN)
            .map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / (FLEN - 1) as f64).cos()).powf(0.85) as f32)
            .collect();
        let mel_f = |f: f64| 1127.0 * (1.0 + f / 700.0).ln();
        let (lo, hi) = (mel_f(20.0), mel_f(8000.0));
        let delta = (hi - lo) / (NMEL + 1) as f64;
        let fft_bin_w = 16000.0 / NFFT as f64;
        let mut mel = Vec::new();
        for m in 0..NMEL {
            let (l, c, r) = (lo + m as f64 * delta, lo + (m + 1) as f64 * delta, lo + (m + 2) as f64 * delta);
            let mut first = None;
            let mut w = Vec::new();
            for i in 0..NFFT / 2 {
                let mf = mel_f(fft_bin_w * i as f64);
                if mf > l && mf < r {
                    let v = if mf <= c { (mf - l) / (c - l) } else { (r - mf) / (r - c) };
                    if first.is_none() {
                        first = Some(i);
                    }
                    w.push(v as f32);
                } else if first.is_some() {
                    break;
                }
            }
            mel.push((first.unwrap_or(0), w));
        }
        Fbank { fft, window, mel }
    }

    /// x: 16 kHz, [-1, 1]. Qaytaradi: [kadrlar][80]
    pub fn compute(&self, x: &[f32]) -> Vec<[f32; NMEL]> {
        if x.len() < FLEN {
            return Vec::new();
        }
        let n = 1 + (x.len() - FLEN) / FSHIFT;
        let mut out = Vec::with_capacity(n);
        let mut buf = vec![rustfft::num_complex::Complex32::new(0.0, 0.0); NFFT];
        let mut fr = [0f32; FLEN];
        for k in 0..n {
            let s = &x[k * FSHIFT..k * FSHIFT + FLEN];
            let mean = s.iter().sum::<f32>() / FLEN as f32;
            for i in 0..FLEN {
                fr[i] = s[i] - mean;
            }
            for i in (1..FLEN).rev() {
                fr[i] -= 0.97 * fr[i - 1];
            }
            fr[0] -= 0.97 * fr[0];
            for i in 0..NFFT {
                buf[i] = rustfft::num_complex::Complex32::new(if i < FLEN { fr[i] * self.window[i] } else { 0.0 }, 0.0);
            }
            self.fft.process(&mut buf);
            let pw: Vec<f32> = buf[..NFFT / 2 + 1].iter().map(|c| c.norm_sqr()).collect();
            let mut f = [0f32; NMEL];
            for (m, (st, w)) in self.mel.iter().enumerate() {
                let e: f32 = w.iter().enumerate().map(|(j, &wj)| wj * pw[st + j]).sum();
                f[m] = e.max(f32::EPSILON).ln();
            }
            out.push(f);
        }
        out
    }
}

pub struct Embedder {
    model: std::sync::Arc<TypedSimplePlan>,
    fbank: Fbank,
}

impl Embedder {
    pub fn load(path: &Path) -> Result<Embedder, String> {
        let model = tract_onnx::onnx()
            .model_for_path(path)
            .and_then(|m| {
                let t = m.symbols.sym("T");
                m.with_input_fact(0, f32::fact(&[1.to_dim(), TDim::Sym(t), 80.to_dim()]).into())
            })
            .and_then(|m| m.into_optimized())
            .and_then(|m| m.into_runnable())
            .map_err(|e| format!("speaker model: {e}"))?;
        Ok(Embedder { model, fbank: Fbank::new() })
    }

    pub fn embed(&self, pcm: &[f32]) -> Option<Vec<f32>> {
        let mut feats = self.fbank.compute(pcm);
        if feats.len() < 20 {
            return None;
        }
        let t = feats.len();
        let mut mean = [0f32; NMEL];
        for f in &feats {
            for i in 0..NMEL {
                mean[i] += f[i];
            }
        }
        for m in mean.iter_mut() {
            *m /= t as f32;
        }
        for f in feats.iter_mut() {
            for i in 0..NMEL {
                f[i] -= mean[i];
            }
        }
        let flat: Vec<f32> = feats.iter().flat_map(|f| f.iter().copied()).collect();
        let input = tract_ndarray::Array3::from_shape_vec((1, t, NMEL), flat).ok()?;
        let r = self.model.run(tvec!(Tensor::from(input).into())).ok()?;
        let v: Vec<f32> = r[0].to_plain_array_view::<f32>().ok()?.iter().copied().collect();
        let n = v.iter().map(|a| a * a).sum::<f32>().sqrt().max(1e-9);
        Some(v.into_iter().map(|a| a / n).collect())
    }
}

fn cos(a: &[f32], b: &[f32]) -> f32 {
    let (mut d, mut na, mut nb) = (0f32, 0f32, 0f32);
    for i in 0..a.len() {
        d += a[i] * b[i];
        na += a[i] * a[i];
        nb += b[i] * b[i];
    }
    d / (na.sqrt() * nb.sqrt()).max(1e-9)
}

/// Agglomerativ klasterlash (o'rtacha bog'lanish). `n`: aniq spikerlar soni (0: avtomatik, `thr` chegarasi bilan).
pub fn cluster(embs: &[Vec<f32>], n: usize, thr: f32) -> Vec<usize> {
    let m = embs.len();
    if m == 0 {
        return Vec::new();
    }
    let mut groups: Vec<Vec<usize>> = (0..m).map(|i| vec![i]).collect();
    let mut cents: Vec<Vec<f32>> = embs.to_vec();
    loop {
        if groups.len() <= 1 || (n > 0 && groups.len() <= n) {
            break;
        }
        let mut best = (-2.0f32, 0, 0);
        for i in 0..groups.len() {
            for j in i + 1..groups.len() {
                let s = cos(&cents[i], &cents[j]);
                if s > best.0 {
                    best = (s, i, j);
                }
            }
        }
        if n == 0 && best.0 < thr {
            break;
        }
        let (_, i, j) = best;
        let gj = groups.remove(j);
        let cj = cents.remove(j);
        let (li, lj) = (groups[i].len() as f32, gj.len() as f32);
        for k in 0..cents[i].len() {
            cents[i][k] = (cents[i][k] * li + cj[k] * lj) / (li + lj);
        }
        groups[i].extend(gj);
    }
    // kichik guruhlarni (jami vaqtning <3%) eng yaqin katta guruhga qo'shamiz
    let mut label = vec![0usize; m];
    let mut order: Vec<usize> = (0..groups.len()).collect();
    order.sort_by_key(|&g| groups[g].iter().min().copied().unwrap_or(0));
    let min_size = (m as f32 * 0.03).ceil() as usize;
    let big: Vec<usize> = order.iter().copied().filter(|&g| groups[g].len() >= min_size.max(2) || groups.len() <= 2).collect();
    let big = if big.is_empty() { order.clone() } else { big };
    for &g in &order {
        let tgt = if big.contains(&g) {
            g
        } else {
            *big.iter().max_by(|&&a, &&b| cos(&cents[g], &cents[a]).total_cmp(&cos(&cents[g], &cents[b]))).unwrap()
        };
        let lab = big.iter().position(|&b| b == tgt).unwrap();
        for &i in &groups[g] {
            label[i] = lab;
        }
    }
    label
}

/// Segmentlardagi har bir so'zga spiker belgilaydi va segmentlarni spiker almashganda bo'ladi.
pub fn diarize(emb: &Embedder, pcm: &[f32], segs: Vec<Segment>, n_speakers: usize, progress: &mut dyn FnMut(f32)) -> Vec<Segment> {
    const WIN: f32 = 1.5;
    const STEP: f32 = 0.75;
    // nutq bo'lgan oraliqlar: so'zlar vaqtlari asosida
    let mut spans: Vec<(f32, f32)> = Vec::new();
    for s in &segs {
        for w in s.timed_words() {
            match spans.last_mut() {
                Some(l) if w.s - l.1 < 0.5 => l.1 = l.1.max(w.e),
                _ => spans.push((w.s, w.e)),
            }
        }
    }
    let mut wins: Vec<(f32, f32)> = Vec::new();
    for &(a, b) in &spans {
        if b - a <= WIN {
            wins.push((a, b));
            continue;
        }
        let mut t = a;
        while t + WIN <= b + 0.01 {
            wins.push((t, t + WIN));
            t += STEP;
        }
        if wins.last().is_some_and(|l| b - l.1 > 0.3) {
            wins.push((b - WIN, b));
        }
    }
    let mut embs = Vec::new();
    let mut keep = Vec::new();
    for (k, &(a, b)) in wins.iter().enumerate() {
        let (i, j) = (((a * 16000.0) as usize).min(pcm.len()), ((b * 16000.0) as usize).min(pcm.len()));
        // juda qisqa bo'laklarni kontekst bilan kengaytiramiz
        let (i, j) = if j - i < 12000 { (i.saturating_sub((12000 - (j - i)) / 2), (j + (12000 - (j - i)) / 2).min(pcm.len())) } else { (i, j) };
        if let Some(e) = emb.embed(&pcm[i..j]) {
            embs.push(e);
            keep.push(wins[k]);
        }
        progress(k as f32 / wins.len().max(1) as f32);
    }
    let labels = cluster(&embs, n_speakers, 0.5);
    // so'z o'rtasini qoplagan oynalar ovozi
    let label_at = |t: f32| -> Option<usize> {
        let mut votes: std::collections::BTreeMap<usize, f32> = Default::default();
        for (k, &(a, b)) in keep.iter().enumerate() {
            if t >= a && t <= b {
                let c = (a + b) / 2.0;
                *votes.entry(labels[k]).or_default() += 1.0 / (0.2 + (t - c).abs());
            }
        }
        if votes.is_empty() {
            // eng yaqin oyna
            keep.iter().enumerate().min_by(|x, y| ((x.1.0 + x.1.1) / 2.0 - t).abs().total_cmp(&((y.1.0 + y.1.1) / 2.0 - t).abs())).map(|(k, _)| labels[k])
        } else {
            votes.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|v| v.0)
        }
    };
    let mut out: Vec<Segment> = Vec::new();
    for s in segs {
        let ws = s.timed_words();
        let mut lab: Vec<Option<usize>> = ws.iter().map(|w| label_at((w.s + w.e) / 2.0)).collect();
        // bitta-ikkita so'zlik "orolchalar"ni tekislaymiz
        for i in 1..lab.len().saturating_sub(1) {
            if lab[i] != lab[i - 1] && lab[i - 1] == lab[i + 1] {
                lab[i] = lab[i - 1];
            }
        }
        let mut cur: Vec<W> = Vec::new();
        let mut cur_l = lab.first().copied().flatten();
        let mut first = true;
        for (w, l) in ws.into_iter().zip(lab) {
            if l != cur_l && !cur.is_empty() && cur.len() >= 2 {
                let para = first && s.para || out.last().is_some_and(|p| p.speaker != cur_l);
                out.push(Segment::from_words(std::mem::take(&mut cur), cur_l, para));
                first = false;
            }
            if cur.is_empty() {
                cur_l = l;
            }
            cur.push(w);
        }
        if !cur.is_empty() {
            let para = (first && s.para) || out.last().is_some_and(|p| p.speaker != cur_l);
            let mut seg = Segment::from_words(cur, cur_l, para);
            if s.edited && first {
                seg.text = s.text.clone();
            }
            out.push(seg);
        }
    }
    out
}
