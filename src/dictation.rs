//! Diktovka: tugma bosilganda mikrofondan jonli matn, tugaganda faol oynaga joylash.
use crate::asr::{Engine, LiveText};
use crate::settings::Settings;
use parking_lot::Mutex;
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    Recording,
    Finishing,
}

pub struct State {
    pub phase: Phase,
    pub started: Option<Instant>,
    pub committed: String,
    pub open: String,
    pub level: f32,
    pub error: Option<String>,
    pub history: Vec<(String, String)>, // (vaqt, matn)
    /// Ichki oynaga yozish (dasturning o'zidagi sinov maydoni)
    pub to_internal: bool,
    pub internal_result: Option<String>,
}

pub enum Cmd {
    Start { target: isize, internal: bool },
    Stop,
    Cancel,
}

pub struct Dictation {
    pub state: Arc<Mutex<State>>,
    tx: crossbeam_channel::Sender<Cmd>,
}

fn hist_path() -> std::path::PathBuf {
    crate::tools::data_dir().join("dictations.json")
}

impl Dictation {
    pub fn start(
        engine: Arc<std::sync::OnceLock<Arc<Engine>>>,
        settings: Arc<Mutex<Settings>>,
        repaint: Arc<dyn Fn() + Send + Sync>,
    ) -> Dictation {
        let history: Vec<(String, String)> =
            std::fs::read_to_string(hist_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let state = Arc::new(Mutex::new(State {
            phase: Phase::Idle,
            started: None,
            committed: String::new(),
            open: String::new(),
            level: 0.0,
            error: None,
            history,
            to_internal: false,
            internal_result: None,
        }));
        let (tx, rx) = crossbeam_channel::unbounded::<Cmd>();
        let st = state.clone();
        std::thread::Builder::new()
            .name("dictation".into())
            .spawn(move || {
                while let Ok(cmd) = rx.recv() {
                    let Cmd::Start { target, internal } = cmd else { continue };
                    let s = settings.lock().clone();
                    {
                        let mut g = st.lock();
                        g.phase = Phase::Recording;
                        g.started = Some(Instant::now());
                        g.committed.clear();
                        g.open.clear();
                        g.error = None;
                        g.to_internal = internal;
                    }
                    repaint();
                    let r = session(&engine, &s, &rx, &st, &*repaint);
                    let text = match r {
                        Ok(Some(t)) => t,
                        Ok(None) => String::new(),
                        Err(e) => {
                            st.lock().error = Some(e);
                            String::new()
                        }
                    };
                    let text = text.trim().to_string();
                    if !text.is_empty() {
                        if internal {
                            st.lock().internal_result = Some(text.clone());
                        } else if let Err(e) = crate::platform::insert_text(target, &text, s.insert_mode, s.restore_clipboard) {
                            st.lock().error = Some(e);
                        }
                        let mut g = st.lock();
                        g.history.insert(0, (chrono::Local::now().format("%d.%m %H:%M").to_string(), text));
                        g.history.truncate(50);
                        let _ = std::fs::write(hist_path(), serde_json::to_string(&g.history).unwrap_or_default());
                    }
                    {
                        let mut g = st.lock();
                        g.phase = Phase::Idle;
                        g.started = None;
                    }
                    repaint();
                }
            })
            .expect("dictation thread");
        Dictation { state, tx }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    pub fn phase(&self) -> Phase {
        self.state.lock().phase.clone()
    }
}

/// Bitta yozish seansi. Ok(Some(matn)) — tugatildi, Ok(None) — bekor qilindi.
fn session(
    engine: &std::sync::OnceLock<Arc<Engine>>,
    s: &Settings,
    rx: &crossbeam_channel::Receiver<Cmd>,
    st: &Mutex<State>,
    repaint: &dyn Fn(),
) -> Result<Option<String>, String> {
    let mic = crate::audio::open_mic(Some(&s.mic))?;
    // model hali yuklanmagan bo'lsa ovozni yig'ib turamiz
    let mut early: Vec<f32> = Vec::new();
    let eng = loop {
        if let Some(e) = engine.get() {
            break e.clone();
        }
        while let Ok(c) = mic.rx.try_recv() {
            early.extend(c);
        }
        if let Ok(Cmd::Cancel) = rx.try_recv() {
            return Ok(None);
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    };
    let mut sess = tinyasr::Session::new(&eng.models, &[s.script.lang_code()], tinyasr::Options::default());
    let hw = s.hotword_list();
    if !hw.is_empty() {
        let p: Vec<&str> = hw.iter().map(|x| x.as_str()).collect();
        sess.set_context_phrases(&p, 0.0);
    }
    let mut live = LiveText::default();
    let publish = |live: &LiveText, level: f32| {
        let (c, o) = live.display();
        let mut g = st.lock();
        g.committed = c;
        g.open = o;
        g.level = level;
    };
    if !early.is_empty() {
        for e in sess.push(&early) {
            live.apply(e, s.apostrophe);
        }
    }
    let mut stop = false;
    loop {
        match rx.try_recv() {
            Ok(Cmd::Stop) => stop = true,
            Ok(Cmd::Cancel) => {
                drop(mic);
                return Ok(None);
            }
            _ => {}
        }
        // mikrofon bufferidagi hamma narsani olamiz
        let mut buf: Vec<f32> = Vec::new();
        match mic.rx.recv_timeout(std::time::Duration::from_millis(40)) {
            Ok(c) => buf.extend(c),
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(_) => return Err("mic_closed".into()),
        }
        while let Ok(c) = mic.rx.try_recv() {
            buf.extend(c);
        }
        if !buf.is_empty() {
            for e in sess.push(&buf) {
                live.apply(e, s.apostrophe);
            }
        }
        let level = f32::from_bits(mic.level.load(std::sync::atomic::Ordering::Relaxed));
        publish(&live, level);
        repaint();
        if stop {
            break;
        }
    }
    st.lock().phase = Phase::Finishing;
    repaint();
    // oxirgi so'zlar yo'qolmasligi uchun mikrofonni biroz ushlab turamiz
    std::thread::sleep(std::time::Duration::from_millis(150));
    let mut tail: Vec<f32> = Vec::new();
    while let Ok(c) = mic.rx.try_recv() {
        tail.extend(c);
    }
    drop(mic);
    if !tail.is_empty() {
        for e in sess.push(&tail) {
            live.apply(e, s.apostrophe);
        }
    }
    for e in sess.finish() {
        live.apply(e, s.apostrophe);
    }
    publish(&live, 0.0);
    Ok(Some(live.final_text()))
}
