//! WAV va AIFF o'qish (PCM 16/24/32 bit, float32) va 16 kHz mono'ga o'tkazish — ffmpeg kerak emas.
//! After Effects ovozni AIFF qilib chiqaradi, Premiere esa WAV.
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

pub struct Reader {
    f: BufReader<File>,
    left: u64,
    ch: usize,
    bytes: usize,
    float: bool,
    /// AIFF baytlari teskari (big-endian)
    big: bool,
    rate: u32,
    frames: u64,
    rs: Resampler,
}

impl Reader {
    pub fn open(p: &Path) -> Result<Reader, String> {
        let e = |e: std::io::Error| format!("WAV: {e}");
        let mut f = BufReader::with_capacity(1 << 20, File::open(p).map_err(e)?);
        let size = f.get_ref().metadata().map_err(e)?.len();
        let mut h = [0u8; 12];
        f.read_exact(&mut h).map_err(e)?;
        if &h[..4] == b"FORM" && (&h[8..] == b"AIFF" || &h[8..] == b"AIFC") {
            return Self::open_aiff(f, size);
        }
        if !(&h[..4] == b"RIFF" || &h[..4] == b"RF64") || &h[8..] != b"WAVE" {
            return Err("WAV yoki AIFF fayl emas".into());
        }
        let mut fmt = None;
        loop {
            let mut c = [0u8; 8];
            f.read_exact(&mut c).map_err(|_| "WAV: ovoz qismi topilmadi".to_string())?;
            let n = u32::from_le_bytes([c[4], c[5], c[6], c[7]]) as u64;
            if &c[..4] == b"fmt " {
                let mut b = vec![0u8; n as usize];
                f.read_exact(&mut b).map_err(e)?;
                if b.len() < 16 {
                    return Err("WAV: noto'g'ri sarlavha".into());
                }
                let u16_ = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
                let mut tag = u16_(0);
                if tag == 0xFFFE && b.len() >= 26 {
                    tag = u16_(24);
                }
                fmt = Some((tag, u16_(2) as usize, u32::from_le_bytes([b[4], b[5], b[6], b[7]]), u16_(14) as usize));
            } else if &c[..4] == b"data" {
                let (tag, ch, rate, bits) = fmt.ok_or("WAV: format yo'q")?;
                let float = tag == 3;
                if !(tag == 1 && matches!(bits, 16 | 24 | 32) || float && bits == 32) || ch == 0 || rate == 0 {
                    return Err(format!("WAV formati qo'llanmaydi ({tag}, {bits} bit)"));
                }
                let avail = size - f.stream_position().map_err(e)?;
                let n = n.min(avail).max(if n == u32::MAX as u64 { avail } else { 0 });
                let bytes = bits / 8;
                let frames = n / (ch * bytes) as u64;
                return Ok(Reader { f, left: frames, ch, bytes, float, big: false, rate, frames, rs: Resampler::new(rate as f64) });
            } else {
                f.seek(SeekFrom::Current((n + (n & 1)) as i64)).map_err(e)?;
            }
            if &c[..4] == b"fmt " && n & 1 == 1 {
                f.seek(SeekFrom::Current(1)).map_err(e)?;
            }
        }
    }

    fn open_aiff(mut f: BufReader<File>, size: u64) -> Result<Reader, String> {
        let e = |e: std::io::Error| format!("AIFF: {e}");
        let mut comm: Option<(usize, u64, usize, u32, bool, bool)> = None;
        let mut data: Option<u64> = None;
        while comm.is_none() || data.is_none() {
            let mut c = [0u8; 8];
            f.read_exact(&mut c).map_err(|_| "AIFF: ovoz qismi topilmadi".to_string())?;
            let n = u32::from_be_bytes([c[4], c[5], c[6], c[7]]) as u64;
            let at = f.stream_position().map_err(e)?;
            if &c[..4] == b"COMM" && n >= 18 {
                let mut b = vec![0u8; n.min(1024) as usize];
                f.read_exact(&mut b).map_err(e)?;
                // 80 bitli kengaytirilgan son: namuna chastotasi
                let exp = (u16::from_be_bytes([b[8], b[9]]) & 0x7FFF) as i32 - 16383 - 63;
                let man = u64::from_be_bytes([b[10], b[11], b[12], b[13], b[14], b[15], b[16], b[17]]);
                let rate = (man as f64 * 2f64.powi(exp)).round() as u32;
                let (big, float) = match b.get(18..22) {
                    None | Some(b"NONE") | Some(b"twos") | Some(b"in24") | Some(b"in32") => (true, false),
                    Some(b"sowt") => (false, false),
                    Some(b"fl32") | Some(b"FL32") => (true, true),
                    Some(x) => return Err(format!("AIFF siqish turi qo'llanmaydi ({})", String::from_utf8_lossy(x))),
                };
                let bits = u16::from_be_bytes([b[6], b[7]]) as usize;
                comm = Some((u16::from_be_bytes([b[0], b[1]]) as usize, u32::from_be_bytes([b[2], b[3], b[4], b[5]]) as u64, bits, rate, big, float));
            } else if &c[..4] == b"SSND" {
                let mut b = [0u8; 8];
                f.read_exact(&mut b).map_err(e)?;
                data = Some(at + 8 + u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64);
            }
            f.seek(SeekFrom::Start(at + n + (n & 1))).map_err(e)?;
        }
        let ((ch, frames, bits, rate, big, float), at) = (comm.unwrap(), data.unwrap());
        if !matches!(bits, 16 | 24 | 32) || float && bits != 32 || ch == 0 || rate == 0 {
            return Err(format!("AIFF formati qo'llanmaydi ({bits} bit)"));
        }
        let bytes = bits / 8;
        let frames = frames.min(size.saturating_sub(at) / (ch * bytes) as u64);
        f.seek(SeekFrom::Start(at)).map_err(e)?;
        Ok(Reader { f, left: frames, ch, bytes, float, big, rate, frames, rs: Resampler::new(rate as f64) })
    }

    pub fn duration(&self) -> f64 {
        self.frames as f64 / self.rate as f64
    }

    /// Taxminan 1 soniyalik bo'lak.
    pub fn next_chunk(&mut self) -> Result<Option<Vec<f32>>, String> {
        if self.left == 0 {
            return Ok(self.rs.finish());
        }
        let n = self.left.min(self.rate as u64) as usize;
        let mut b = vec![0u8; n * self.ch * self.bytes];
        self.f.read_exact(&mut b).map_err(|e| format!("WAV: {e}"))?;
        if self.big {
            b.chunks_exact_mut(self.bytes).for_each(|s| s.reverse());
        }
        self.left -= n as u64;
        let k = 1.0 / self.ch as f32;
        let mono: Vec<f32> = b
            .chunks_exact(self.ch * self.bytes)
            .map(|fr| {
                fr.chunks_exact(self.bytes)
                    .map(|s| match (self.bytes, self.float) {
                        (2, _) => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
                        (3, _) => i32::from_le_bytes([0, s[0], s[1], s[2]]) as f32 / 2147483648.0,
                        (_, true) => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                        _ => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2147483648.0,
                    })
                    .sum::<f32>()
                    * k
            })
            .collect();
        Ok(Some(self.rs.push(&mono)))
    }
}

/// Oynali sinc filtri bilan 16 kHz ga o'tkazish (aliasing bo'lmasin).
struct Resampler {
    step: f64,
    cut: f64,
    half: usize,
    buf: Vec<f32>,
    base: i64,
    pos: f64,
    done: bool,
}

impl Resampler {
    fn new(rate: f64) -> Self {
        let step = rate / 16000.0;
        let cut = (1.0 / step).min(1.0) * 0.95;
        let half = (24.0 * step.max(1.0)).ceil() as usize;
        Resampler { step, cut, half, buf: vec![0.0; half], base: -(half as i64), pos: 0.0, done: false }
    }
    fn push(&mut self, x: &[f32]) -> Vec<f32> {
        self.buf.extend_from_slice(x);
        let h = self.half as i64;
        let mut out = Vec::with_capacity((x.len() as f64 / self.step) as usize + 2);
        loop {
            let c = self.pos.floor() as i64;
            if c + h >= self.base + self.buf.len() as i64 {
                break;
            }
            let mut acc = 0.0f64;
            for i in c - h + 1..=c + h {
                let d = self.pos - i as f64;
                let s = if d.abs() < 1e-9 { 1.0 } else { let a = std::f64::consts::PI * d * self.cut; a.sin() / a };
                let w = 0.5 + 0.5 * (std::f64::consts::PI * d / h as f64).cos();
                acc += self.buf[(i - self.base) as usize] as f64 * s * w;
            }
            out.push((acc * self.cut) as f32);
            self.pos += self.step;
        }
        let keep = self.pos.floor() as i64 - h - 1;
        if keep > self.base {
            let n = ((keep - self.base) as usize).min(self.buf.len());
            self.buf.drain(..n);
            self.base += n as i64;
        }
        out
    }
    fn finish(&mut self) -> Option<Vec<f32>> {
        if self.done {
            return None;
        }
        self.done = true;
        let z = vec![0.0; self.half + 1];
        Some(self.push(&z))
    }
}
