//! Navbat: fayllar va havolalar ketma-ket matnga aylantiriladi.
use crate::asr::{self, Engine};
use crate::settings::{EngineKind, Settings};
use crate::transcript::Transcript;
use crate::{audio, diar, eleven, history, tools};
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug)]
pub enum Source {
    File(PathBuf),
    Url(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Queued,
    Installing(String, f32),
    Downloading(f32),
    Transcribing(f32),
    Diarizing(f32),
    Uploading,
    Done(String),
    Failed(String),
    Cancelled,
}

impl Stage {
    pub fn active(&self) -> bool {
        matches!(self, Stage::Installing(..) | Stage::Downloading(_) | Stage::Transcribing(_) | Stage::Diarizing(_) | Stage::Uploading)
    }
    pub fn finished(&self) -> bool {
        matches!(self, Stage::Done(_) | Stage::Failed(_) | Stage::Cancelled)
    }
}

pub struct Job {
    pub id: u64,
    pub source: Source,
    pub title: String,
    pub stage: Stage,
    pub engine: EngineKind,
    pub diarize: bool,
    pub speakers: usize,
    pub preview: String,
    pub cancel: Arc<AtomicBool>,
}

pub struct Queue {
    pub jobs: Mutex<Vec<Job>>,
    next: Mutex<u64>,
    wake: crossbeam_channel::Sender<()>,
}

pub type Notify = Arc<dyn Fn(String) + Send + Sync>;

impl Queue {
    pub fn start(engine: Arc<std::sync::OnceLock<Arc<Engine>>>, settings: Arc<Mutex<Settings>>, notify: Notify) -> Arc<Queue> {
        let (tx, rx) = crossbeam_channel::unbounded::<()>();
        let q = Arc::new(Queue { jobs: Mutex::new(Vec::new()), next: Mutex::new(1), wake: tx });
        // Demo (skrinshotlar uchun): OVOZMATN_DEMO_QUEUE=fayl.json — navbatni tayyor holatlar bilan to'ldiradi, ishlov bermaydi
        if let Ok(f) = std::env::var("OVOZMATN_DEMO_QUEUE") {
            if let Ok(v) = std::fs::read_to_string(&f).map(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).unwrap_or_default()) {
                let mut jobs = q.jobs.lock();
                for (i, j) in v.iter().enumerate() {
                    let g = |k: &str| j.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let p = j.get("p").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                    let stage = match g("stage").as_str() {
                        "install" => Stage::Installing(g("what"), p),
                        "download" => Stage::Downloading(p),
                        "transcribe" => Stage::Transcribing(p),
                        "diar" => Stage::Diarizing(p),
                        "upload" => Stage::Uploading,
                        "done" => Stage::Done(g("tid")),
                        "failed" => Stage::Failed(g("err")),
                        "cancelled" => Stage::Cancelled,
                        _ => Stage::Queued,
                    };
                    let src = g("url");
                    jobs.push(Job {
                        id: 1000 + i as u64,
                        source: if src.is_empty() { Source::File(PathBuf::from(g("title"))) } else { Source::Url(src) },
                        title: g("title"),
                        stage,
                        engine: EngineKind::Local,
                        diarize: false,
                        speakers: 0,
                        preview: g("preview"),
                        cancel: Arc::new(AtomicBool::new(false)),
                    });
                }
            }
            return q;
        }
        let q2 = q.clone();
        std::thread::Builder::new()
            .name("queue".into())
            .spawn(move || {
                loop {
                    let pick = {
                        let jobs = q2.jobs.lock();
                        jobs.iter().find(|j| j.stage == Stage::Queued).map(|j| j.id)
                    };
                    match pick {
                        Some(id) => {
                            let st = settings.lock().clone();
                            let eng = loop {
                                if let Some(e) = engine.get() {
                                    break e.clone();
                                }
                                std::thread::sleep(std::time::Duration::from_millis(100));
                            };
                            let res = process(&q2, id, &eng, &st, &notify);
                            q2.set(id, |j| {
                                if j.cancel.load(Ordering::Relaxed) {
                                    j.stage = Stage::Cancelled;
                                } else {
                                    match &res {
                                        Ok(tid) => j.stage = Stage::Done(tid.clone()),
                                        Err(e) => j.stage = Stage::Failed(e.clone()),
                                    }
                                }
                            });
                            notify(match res {
                                Ok(tid) => format!("done:{tid}"),
                                Err(_) => "changed".into(),
                            });
                        }
                        None => {
                            let _ = rx.recv_timeout(std::time::Duration::from_millis(500));
                        }
                    }
                }
            })
            .expect("queue thread");
        q
    }

    pub fn add(&self, source: Source, engine: EngineKind, diarize: bool, speakers: usize) -> u64 {
        let mut n = self.next.lock();
        let id = *n;
        *n += 1;
        let title = match &source {
            Source::File(p) => p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
            Source::Url(u) => format!("{} · {}", tools::platform_name(u), u.trim().trim_start_matches("https://").trim_start_matches("www.")),
        };
        self.jobs.lock().push(Job {
            id,
            source,
            title,
            stage: Stage::Queued,
            engine,
            diarize,
            speakers,
            preview: String::new(),
            cancel: Arc::new(AtomicBool::new(false)),
        });
        let _ = self.wake.send(());
        id
    }

    pub fn set(&self, id: u64, f: impl FnOnce(&mut Job)) {
        if let Some(j) = self.jobs.lock().iter_mut().find(|j| j.id == id) {
            f(j);
        }
    }

    pub fn cancel(&self, id: u64) {
        self.set(id, |j| {
            j.cancel.store(true, Ordering::Relaxed);
            if j.stage == Stage::Queued {
                j.stage = Stage::Cancelled;
            }
        });
    }

    pub fn retry(&self, id: u64) {
        self.set(id, |j| {
            j.cancel.store(false, Ordering::Relaxed);
            j.stage = Stage::Queued;
        });
        let _ = self.wake.send(());
    }

    pub fn remove_finished(&self) {
        self.jobs.lock().retain(|j| !j.stage.finished());
    }

    pub fn remove(&self, id: u64) {
        self.jobs.lock().retain(|j| j.id != id || j.stage.active());
    }

    pub fn pending(&self) -> usize {
        self.jobs.lock().iter().filter(|j| !j.stage.finished()).count()
    }
}

pub fn ensure_tool(q: &Queue, id: u64, tool: &tools::Tool, cancel: &dyn Fn() -> bool, notify: &Notify) -> Result<PathBuf, String> {
    if let Some(p) = tools::find(tool.name) {
        return Ok(p);
    }
    q.set(id, |j| j.stage = Stage::Installing(tool.name.to_string(), 0.0));
    notify("changed".into());
    let mut last = std::time::Instant::now();
    tools::install(
        tool,
        |got, total| {
            if last.elapsed().as_millis() > 150 {
                last = std::time::Instant::now();
                let p = if total > 0 { got as f32 / total as f32 } else { 0.0 };
                q.set(id, |j| j.stage = Stage::Installing(tool.name.to_string(), p));
                notify("progress".into());
            }
        },
        cancel,
    )
}

fn process(q: &Queue, id: u64, eng: &Engine, st: &Settings, notify: &Notify) -> Result<String, String> {
    let (source, engine_kind, diarize, speakers, cancel_flag) = {
        let jobs = q.jobs.lock();
        let j = jobs.iter().find(|j| j.id == id).ok_or("job missing")?;
        (j.source.clone(), j.engine, j.diarize, j.speakers, j.cancel.clone())
    };
    let cancel = move || cancel_flag.load(Ordering::Relaxed);
    let ffmpeg = ensure_tool(q, id, &tools::FFMPEG, &cancel, notify)?;

    // 1) audio fayl
    let (path, title, source_str, cleanup) = match &source {
        Source::File(p) => (p.clone(), p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), p.display().to_string(), false),
        Source::Url(u) => {
            let ytdlp = ensure_tool(q, id, &tools::YTDLP, &cancel, notify)?;
            let deno = if tools::platform_name(u) == "YouTube" { ensure_tool(q, id, &tools::DENO, &cancel, notify).ok() } else { tools::find("deno") };
            q.set(id, |j| j.stage = Stage::Downloading(0.0));
            notify("changed".into());
            let mut last = std::time::Instant::now();
            let d = tools::download_link(
                &ytdlp,
                &ffmpeg,
                deno.as_deref(),
                u,
                &st.cookies_browser,
                &st.cookies_file,
                |p, t| {
                    if last.elapsed().as_millis() > 150 {
                        last = std::time::Instant::now();
                        let t = t.to_string();
                        q.set(id, |j| {
                            j.stage = Stage::Downloading(p);
                            if !t.is_empty() {
                                j.title = t;
                            }
                        });
                        notify("progress".into());
                    }
                },
                &cancel,
            )?;
            let t = d.title.clone();
            q.set(id, |j| j.title = t);
            (d.path, d.title, u.trim().to_string(), true)
        }
    };
    if cancel() {
        return Err("cancelled".into());
    }

    let result = (|| -> Result<Transcript, String> {
        match engine_kind {
            EngineKind::Eleven => {
                q.set(id, |j| j.stage = Stage::Uploading);
                notify("changed".into());
                let flac = tools::temp_dir().join(format!("{}.flac", crate::transcript::new_id()));
                audio::to_flac(&ffmpeg, &path, &flac)?;
                let segs = eleven::transcribe(&st.eleven_key, &st.eleven_model, &flac, diarize, st.apostrophe);
                let _ = std::fs::remove_file(&flac);
                let segs = segs?;
                let dur = segs.last().map(|s| s.end).unwrap_or(0.0);
                let mut t = asr::make_transcript(title.clone(), source_str.clone(), dur, "ElevenLabs Scribe", segs);
                name_speakers(&mut t, st);
                Ok(t)
            }
            EngineKind::Local => {
                q.set(id, |j| j.stage = Stage::Transcribing(0.0));
                notify("changed".into());
                let mut dec = audio::Decoder::open(&ffmpeg, &path)?;
                let dur_cell = dec.duration.clone();
                let mut keep: Vec<f32> = Vec::new();
                let mut last = std::time::Instant::now();
                let hw = st.hotword_list();
                let segs = asr::transcribe_stream(
                    eng,
                    st.script,
                    st.apostrophe,
                    &hw,
                    || {
                        let c = dec.next_chunk();
                        if diarize {
                            if let Some(c) = &c {
                                keep.extend_from_slice(c);
                            }
                        }
                        c
                    },
                    |pos, segs| {
                        if last.elapsed().as_millis() > 200 {
                            last = std::time::Instant::now();
                            let d = *dur_cell.lock();
                            let p = if d > 0.0 { (pos / d).min(1.0) } else { 0.0 };
                            let prev: String = segs.iter().rev().take(2).rev().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
                            q.set(id, |j| {
                                j.stage = Stage::Transcribing(p);
                                j.preview = prev;
                            });
                            notify("progress".into());
                        }
                    },
                    &cancel,
                );
                let samples = dec.samples;
                if segs.is_err() {
                    dec.kill();
                }
                let segs = segs?;
                dec.finish()?;
                let dur = samples as f32 / 16000.0;
                let segs = if diarize && !segs.is_empty() {
                    q.set(id, |j| j.stage = Stage::Diarizing(0.0));
                    notify("changed".into());
                    let mp = if diar::model_path().is_file() {
                        diar::model_path()
                    } else {
                        q.set(id, |j| j.stage = Stage::Installing("speaker model".into(), 0.0));
                        diar::download_model(|g, t| {
                            q.set(id, |j| j.stage = Stage::Installing("speaker model".into(), if t > 0 { g as f32 / t as f32 } else { 0.0 }));
                            notify("progress".into());
                        })?
                    };
                    let emb = diar::Embedder::load(&mp)?;
                    let mut last = std::time::Instant::now();
                    diar::diarize(&emb, &keep, segs, speakers, &mut |p| {
                        if last.elapsed().as_millis() > 200 {
                            last = std::time::Instant::now();
                            q.set(id, |j| j.stage = Stage::Diarizing(p));
                            notify("progress".into());
                        }
                    })
                } else {
                    segs
                };
                let mut t = asr::make_transcript(title.clone(), source_str.clone(), dur, "Telegram tinyasr (offline)", segs);
                name_speakers(&mut t, st);
                Ok(t)
            }
        }
    })();
    if cleanup {
        if let Some(d) = path.parent() {
            let _ = std::fs::remove_dir_all(d);
        }
    }
    let t = result?;
    if t.segments.is_empty() {
        return Err("no_speech".into());
    }
    history::save(&t)?;
    Ok(t.id)
}

fn name_speakers(t: &mut Transcript, st: &Settings) {
    let n = t.segments.iter().filter_map(|s| s.speaker).max().map(|m| m + 1).unwrap_or(0);
    let base = match st.lang {
        crate::settings::Lang::Uz => "Spiker",
        crate::settings::Lang::Ru => "Спикер",
        crate::settings::Lang::En => "Speaker",
    };
    t.speakers = (0..n).map(|i| format!("{base} {}", i + 1)).collect();
}
