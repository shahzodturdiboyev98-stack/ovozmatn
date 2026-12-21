//! Audio: fayllarni ffmpeg bilan 16 kHz mono ga o'girish va mikrofondan yozib olish.
use crossbeam_channel::{Receiver, Sender};
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};

#[cfg(windows)]
pub fn hide_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}
#[cfg(not(windows))]
pub fn hide_console(_cmd: &mut Command) {}

/// ffmpeg orqali dekodlash jarayoni. `next_chunk` 16 kHz mono f32 qaytaradi.
pub struct Decoder {
    child: Child,
    out: std::process::ChildStdout,
    pub duration: std::sync::Arc<parking_lot::Mutex<f32>>,
    err_text: std::sync::Arc<parking_lot::Mutex<String>>,
    pub samples: usize,
}

impl Decoder {
    pub fn open(ffmpeg: &Path, input: &Path) -> Result<Decoder, String> {
        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-nostdin", "-hide_banner", "-i"])
            .arg(input)
            .args(["-vn", "-sn", "-dn", "-ac", "1", "-ar", "16000", "-f", "f32le", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        hide_console(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| format!("ffmpeg: {e}"))?;
        let out = child.stdout.take().unwrap();
        let mut err = child.stderr.take().unwrap();
        let duration = std::sync::Arc::new(parking_lot::Mutex::new(0.0f32));
        let err_text = std::sync::Arc::new(parking_lot::Mutex::new(String::new()));
        let (d2, e2) = (duration.clone(), err_text.clone());
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut acc = String::new();
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                acc.push_str(&String::from_utf8_lossy(&buf[..n]));
                if *d2.lock() == 0.0 {
                    if let Some(d) = parse_duration(&acc) {
                        *d2.lock() = d;
                    }
                }
                if acc.len() > 64_000 {
                    let cut = acc.len() - 32_000;
                    acc = acc[acc.ceil_char_boundary(cut)..].to_string();
                }
            }
            *e2.lock() = acc;
        });
        Ok(Decoder { child, out, duration, err_text, samples: 0 })
    }

    pub fn next_chunk(&mut self) -> Option<Vec<f32>> {
        let mut buf = vec![0u8; 16000 * 4];
        let mut got = 0;
        while got < buf.len() {
            match self.out.read(&mut buf[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(_) => break,
            }
        }
        if got < 4 {
            return None;
        }
        got -= got % 4;
        let v: Vec<f32> = buf[..got].chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        self.samples += v.len();
        Some(v)
    }

    pub fn finish(mut self) -> Result<(), String> {
        let st = self.child.wait().map_err(|e| e.to_string())?;
        if !st.success() && self.samples == 0 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let e = self.err_text.lock().clone();
            let last: Vec<&str> = e.lines().rev().take(3).collect();
            return Err(format!("ffmpeg: {}", last.into_iter().rev().collect::<Vec<_>>().join(" | ")));
        }
        if self.samples == 0 {
            return Err("no_audio".into());
        }
        Ok(())
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }
}

fn parse_duration(s: &str) -> Option<f32> {
    let i = s.find("Duration: ")?;
    let t = &s[i + 10..];
    let t = t.split(',').next()?.trim();
    let p: Vec<&str> = t.split(':').collect();
    if p.len() != 3 {
        return None;
    }
    let h: f32 = p[0].parse().ok()?;
    let m: f32 = p[1].parse().ok()?;
    let sec: f32 = p[2].parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// Faylni ElevenLabs'ga yuborish uchun ixcham FLAC ga o'girish.
pub fn to_flac(ffmpeg: &Path, input: &Path, out: &Path) -> Result<(), String> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-nostdin", "-hide_banner", "-y", "-i"])
        .arg(input)
        .args(["-vn", "-ac", "1", "-ar", "16000", "-c:a", "flac"])
        .arg(out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    hide_console(&mut cmd);
    let st = cmd.status().map_err(|e| format!("ffmpeg: {e}"))?;
    if st.success() { Ok(()) } else { Err("ffmpeg: audio conversion failed".into()) }
}

/// Oqimli rezampler (windowed-sinc), istalgan chastotadan 16 kHz ga.
pub struct Resampler {
    ratio: f64, // in/out
    pos: f64,
    hist: Vec<f32>,
    cutoff: f64,
}

const TAPS: i64 = 16;

impl Resampler {
    pub fn new(in_rate: u32) -> Resampler {
        let ratio = in_rate as f64 / 16000.0;
        Resampler { ratio, pos: 0.0, hist: vec![0.0; TAPS as usize], cutoff: (1.0 / ratio).min(1.0) * 0.95 }
    }

    pub fn process(&mut self, input: &[f32]) -> Vec<f32> {
        if (self.ratio - 1.0).abs() < 1e-9 {
            return input.to_vec();
        }
        // hist: oxirgi TAPS ta namuna + yangi kirish
        let base = self.hist.len();
        self.hist.extend_from_slice(input);
        let x = &self.hist;
        let mut out = Vec::with_capacity((input.len() as f64 / self.ratio) as usize + 2);
        // pos — hist ichidagi indeks (TAPS dan boshlab haqiqiy namunalar)
        let mut p = self.pos + TAPS as f64;
        let limit = (x.len() as i64 - TAPS) as f64;
        while p < limit {
            let c = p.floor() as i64;
            let frac = p - c as f64;
            let mut acc = 0.0f64;
            let mut norm = 0.0f64;
            for k in -TAPS + 1..=TAPS {
                let idx = c + k;
                let d = k as f64 - frac;
                let w = 0.5 + 0.5 * (std::f64::consts::PI * d / TAPS as f64).cos();
                let a = std::f64::consts::PI * d * self.cutoff;
                let sinc = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a };
                let h = sinc * w;
                acc += x[idx as usize] as f64 * h;
                norm += h;
            }
            out.push((acc / norm) as f32);
            p += self.ratio;
        }
        // keyingi chaqiriq uchun: oxirgi 2*TAPS namunani saqlaymiz
        let keep_from = (x.len() as i64 - 2 * TAPS).max(0) as usize;
        let consumed = keep_from as f64;
        self.pos = p - TAPS as f64 - consumed;
        self.hist = x[keep_from..].to_vec();
        let _ = base;
        // hist endi 2*TAPS uzunlikda: birinchi TAPS - "o'tgan" kontekst
        self.pos += 0.0;
        out
    }
}

pub fn input_device_names() -> Vec<String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let mut v = Vec::new();
    if let Ok(devs) = host.input_devices() {
        for d in devs {
            if let Ok(desc) = d.description() {
                v.push(desc.name().to_string());
            }
        }
    }
    v
}

pub struct Mic {
    _stream: Option<cpal::Stream>,
    pub rx: Receiver<Vec<f32>>,
    pub level: std::sync::Arc<std::sync::atomic::AtomicU32>,
}

/// Mikrofonni ochadi; 16 kHz mono bo'laklarni kanal orqali beradi.
pub fn open_mic(name: Option<&str>) -> Result<Mic, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    // Sinov uchun: OVOZMATN_FAKE_MIC=fayl.f32 (16 kHz mono f32le) real vaqtda uzatiladi
    if let Ok(f) = std::env::var("OVOZMATN_FAKE_MIC") {
        let data = std::fs::read(&f).map_err(|e| e.to_string())?;
        let pcm: Vec<f32> = data.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let (tx, rx) = crossbeam_channel::unbounded();
        let level = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let lv = level.clone();
        std::thread::spawn(move || {
            for c in pcm.chunks(640) {
                let peak = c.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
                lv.store(peak.to_bits(), std::sync::atomic::Ordering::Relaxed);
                if tx.send(c.to_vec()).is_err() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            loop {
                if tx.send(vec![0.0; 640]).is_err() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
        });
        return Ok(Mic { _stream: None, rx, level });
    }
    let host = cpal::default_host();
    let mut dev = None;
    if let Some(n) = name.filter(|n| !n.is_empty()) {
        if let Ok(devs) = host.input_devices() {
            for d in devs {
                if d.description().map(|x| x.name() == n).unwrap_or(false) {
                    dev = Some(d);
                    break;
                }
            }
        }
    }
    let dev = match dev {
        Some(d) => d,
        None => host.default_input_device().ok_or("mic_not_found")?,
    };
    let cfg = dev.default_input_config().map_err(|e| e.to_string())?;
    let ch = cfg.channels() as usize;
    let rate = cfg.sample_rate();
    let (tx, rx): (Sender<Vec<f32>>, Receiver<Vec<f32>>) = crossbeam_channel::unbounded();
    let level = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let lv = level.clone();
    let rs = std::sync::Arc::new(parking_lot::Mutex::new(Resampler::new(rate)));
    let push = move |mono: Vec<f32>| {
        let peak = mono.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
        lv.store(peak.to_bits(), std::sync::atomic::Ordering::Relaxed);
        let out = rs.lock().process(&mono);
        if !out.is_empty() {
            let _ = tx.send(out);
        }
    };
    let err_fn = |e: cpal::Error| eprintln!("mic error: {e}");
    let sc: cpal::StreamConfig = cfg.clone().into();
    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => dev.build_input_stream(
            sc,
            move |d: &[f32], _: &_| push(d.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect()),
            err_fn,
            None,
        ),
        cpal::SampleFormat::I16 => dev.build_input_stream(
            sc,
            move |d: &[i16], _: &_| {
                push(d.chunks(ch).map(|f| f.iter().map(|&s| s as f32 / 32768.0).sum::<f32>() / ch as f32).collect())
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::I32 => dev.build_input_stream(
            sc,
            move |d: &[i32], _: &_| {
                push(d.chunks(ch).map(|f| f.iter().map(|&s| s as f32 / 2147483648.0).sum::<f32>() / ch as f32).collect())
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::U16 => dev.build_input_stream(
            sc,
            move |d: &[u16], _: &_| {
                push(d.chunks(ch).map(|f| f.iter().map(|&s| (s as f32 - 32768.0) / 32768.0).sum::<f32>() / ch as f32).collect())
            },
            err_fn,
            None,
        ),
        f => return Err(format!("unsupported sample format {f:?}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(Mic { _stream: Some(stream), rx, level })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resample_sine() {
        let mut r = Resampler::new(48000);
        let x: Vec<f32> = (0..48000).map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48000.0).sin()).collect();
        let mut y = Vec::new();
        for c in x.chunks(480) {
            y.extend(r.process(c));
        }
        assert!((y.len() as i64 - 16000).abs() < 40, "len {}", y.len());
        // 440 Hz sinus amplitudasi saqlanishi kerak
        let peak = y[1000..15000].iter().fold(0.0f32, |a, &b| a.max(b.abs()));
        assert!(peak > 0.95 && peak < 1.05, "peak {peak}");
        // uzluksizlik: qo'shni namunalar orasida sakrash yo'q
        let maxd = y[100..15900].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        let ideal = 2.0 * std::f32::consts::PI * 440.0 / 16000.0;
        assert!(maxd < ideal * 1.1, "jump {maxd} vs {ideal}");
    }
}
