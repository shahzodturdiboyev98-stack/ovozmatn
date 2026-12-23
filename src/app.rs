//! Asosiy oyna.
use crate::asr::{Apostrophe, Engine, Script};
use crate::dictation::{Cmd, Dictation, Phase};
use crate::export::{self, Format};
use crate::history::{self, Entry};
use crate::i18n;
use crate::jobs::{Queue, Source, Stage};
use crate::settings::{EngineKind, HotkeyMode, Lang, Settings, Theme, hotkey_display};
use crate::transcript::{Transcript, fmt_clock};
use crate::{platform, tools};
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, Vec2};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use parking_lot::Mutex;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    New,
    Queue,
    History,
    Dictation,
    Settings,
    Editor,
}

#[derive(Clone, Copy)]
pub struct Pal {
    bg: Color32,
    card: Color32,
    side: Color32,
    border: Color32,
    text: Color32,
    sub: Color32,
    accent: Color32,
    soft: Color32,
    danger: Color32,
    ok: Color32,
}

fn pal(theme: Theme) -> Pal {
    let h = |s: u32| Color32::from_rgb((s >> 16) as u8, (s >> 8) as u8, s as u8);
    match theme {
        Theme::Light => Pal {
            bg: h(0xF4F6F8),
            card: h(0xFFFFFF),
            side: h(0xFFFFFF),
            border: h(0xE3E7EC),
            text: h(0x111A22),
            sub: h(0x6B7785),
            accent: h(0x2F8CEB),
            soft: h(0xE7F1FD),
            danger: h(0xE5484D),
            ok: h(0x2E9E68),
        },
        Theme::Dark => Pal {
            bg: h(0x0E1621),
            card: h(0x17212B),
            side: h(0x17212B),
            border: h(0x26323F),
            text: h(0xF2F4F6),
            sub: h(0x8A97A6),
            accent: h(0x5AA7F0),
            soft: h(0x1E3044),
            danger: h(0xF0646A),
            ok: h(0x4CC38A),
        },
    }
}

enum UiEvent {
    HotKey(GlobalHotKeyEvent),
    Tray(String),
    TrayClick,
}

struct EditorState {
    t: Transcript,
    dirty: bool,
    last_change: Instant,
    show_find: bool,
    find: String,
    repl: String,
    show_opts: bool,
}

struct Toast {
    text: String,
    at: Instant,
    path: Option<PathBuf>,
    error: bool,
}

pub struct App {
    settings: Arc<Mutex<Settings>>,
    s: Settings,
    engine: Arc<OnceLock<Arc<Engine>>>,
    queue: Arc<Queue>,
    dict: Dictation,
    page: Page,
    link: String,
    history: Vec<Entry>,
    history_dirty: Arc<std::sync::atomic::AtomicBool>,
    search: String,
    editor: Option<EditorState>,
    toast: Option<Toast>,
    hk_mgr: Option<GlobalHotKeyManager>,
    hotkey: Option<HotKey>,
    esc: HotKey,
    esc_on: bool,
    ev_rx: crossbeam_channel::Receiver<UiEvent>,
    #[cfg(windows)]
    _tray: Option<tray_icon::TrayIcon>,
    hidden: bool,
    quitting: bool,
    capturing: bool,
    hotkey_err: Option<String>,
    mics: Vec<String>,
    installing: Arc<Mutex<Option<(String, f32)>>>,
    confirm_delete: Option<String>,
    internal_text: String,
    open_after: Option<String>,
    last_repaint_logic: Instant,
    logo: Option<egui::TextureHandle>,
}

const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

pub fn load_icon() -> egui::IconData {
    let img = image::load_from_memory(ICON_PNG).expect("icon").to_rgba8();
    let (w, h) = img.dimensions();
    egui::IconData { rgba: img.into_raw(), width: w, height: h }
}

fn setup_fonts(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    f.font_data.insert("inter".into(), Arc::new(egui::FontData::from_static(include_bytes!("../assets/fonts/Inter-Regular.ttf"))));
    f.font_data.insert("inter_sb".into(), Arc::new(egui::FontData::from_static(include_bytes!("../assets/fonts/Inter-SemiBold.ttf"))));
    f.font_data.insert("dejavu".into(), Arc::new(egui::FontData::from_static(include_bytes!("../assets/fonts/DejaVuSans.ttf"))));
    let prop = f.families.entry(FontFamily::Proportional).or_default();
    prop.insert(0, "inter".into());
    prop.push("dejavu".into());
    let mut bold = vec!["inter_sb".to_string(), "dejavu".to_string()];
    bold.extend(f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default().into_iter().skip(1));
    f.families.insert(FontFamily::Name("bold".into()), bold);
    ctx.set_fonts(f);
}

static LANG: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn set_lang(l: Lang) {
    LANG.store(match l { Lang::Uz => 0, Lang::Ru => 1, Lang::En => 2 }, std::sync::atomic::Ordering::Relaxed);
}

fn tr(k: &str) -> &'static str {
    let l = match LANG.load(std::sync::atomic::Ordering::Relaxed) { 1 => Lang::Ru, 2 => Lang::En, _ => Lang::Uz };
    i18n::t(l, k)
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

fn apply_style(ctx: &egui::Context, theme: Theme) {
    let p = pal(theme);
    let mut v = match theme {
        Theme::Light => egui::Visuals::light(),
        Theme::Dark => egui::Visuals::dark(),
    };
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.extreme_bg_color = if theme == Theme::Light { Color32::from_rgb(0xF7, 0xF8, 0xFA) } else { Color32::from_rgb(0x10, 0x1A, 0x24) };
    v.faint_bg_color = p.bg;
    v.override_text_color = Some(p.text);
    v.selection.bg_fill = p.soft;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.hyperlink_color = p.accent;
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_stroke = Stroke::new(1.0, p.border);
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(8);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.inactive.bg_fill = if theme == Theme::Light { Color32::from_rgb(0xEE, 0xF1, 0xF4) } else { Color32::from_rgb(0x22, 0x2E, 0x3B) };
    v.widgets.inactive.weak_bg_fill = v.widgets.inactive.bg_fill;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.hovered.weak_bg_fill = if theme == Theme::Light { Color32::from_rgb(0xE4, 0xE9, 0xEE) } else { Color32::from_rgb(0x2A, 0x37, 0x46) };
    v.widgets.hovered.bg_fill = v.widgets.hovered.weak_bg_fill;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.border);
    v.text_cursor.stroke = Stroke::new(2.0, p.accent);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 8.0);
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.5));
        s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.0));
        s.text_styles.insert(egui::TextStyle::Heading, bold(22.0));
    });
}

fn card<R>(ui: &mut egui::Ui, p: Pal, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

fn primary(ui: &mut egui::Ui, p: Pal, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(Color32::WHITE).font(bold(14.0)))
            .fill(p.accent)
            .corner_radius(CornerRadius::same(9))
            .min_size(Vec2::new(0.0, 36.0)),
    )
}

fn secondary(ui: &mut egui::Ui, p: Pal, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).color(p.text)).corner_radius(CornerRadius::same(9)).min_size(Vec2::new(0.0, 32.0)))
}

fn ghost(ui: &mut egui::Ui, p: Pal, text: &str, color: Color32) -> egui::Response {
    let _ = p;
    ui.add(egui::Button::new(RichText::new(text).color(color)).frame(false))
}

fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(15.5)));
    ui.add_space(4.0);
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, start_hidden: bool, initial_files: Vec<PathBuf>) -> App {
        setup_fonts(&cc.egui_ctx);
        let s = Settings::load();
        set_lang(s.lang);
        apply_style(&cc.egui_ctx, s.theme);
        let settings = Arc::new(Mutex::new(s.clone()));
        let engine: Arc<OnceLock<Arc<Engine>>> = Arc::new(OnceLock::new());
        {
            let e = engine.clone();
            let ctx = cc.egui_ctx.clone();
            let th = s.thread_count();
            std::thread::spawn(move || {
                match Engine::load(th) {
                    Ok(en) => {
                        let _ = e.set(en);
                    }
                    Err(err) => eprintln!("model: {err}"),
                }
                ctx.request_repaint();
            });
        }
        let history_dirty = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let ctx2 = cc.egui_ctx.clone();
        let hd = history_dirty.clone();
        let open_after: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let notify: crate::jobs::Notify = Arc::new(move |m: String| {
            if m.starts_with("done:") {
                hd.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            ctx2.request_repaint();
        });
        let _ = open_after;
        let queue = Queue::start(engine.clone(), settings.clone(), notify);
        let ctx3 = cc.egui_ctx.clone();
        let dict = Dictation::start(engine.clone(), settings.clone(), Arc::new(move || ctx3.request_repaint()));

        let (tx, rx) = crossbeam_channel::unbounded::<UiEvent>();
        {
            let tx = tx.clone();
            let ctx = cc.egui_ctx.clone();
            GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
                let _ = tx.send(UiEvent::HotKey(e));
                ctx.request_repaint();
            }));
        }
        let hk_mgr = GlobalHotKeyManager::new().ok();
        let esc = HotKey::new(None, global_hotkey::hotkey::Code::Escape);

        #[cfg(windows)]
        let tray = {
            use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
            let l = s.lang;
            let menu = Menu::new();
            let open = MenuItem::with_id("open", i18n::t(l, "tray_open"), true, None);
            let dct = MenuItem::with_id("dict", i18n::t(l, "tray_dict"), true, None);
            let quit = MenuItem::with_id("quit", i18n::t(l, "tray_quit"), true, None);
            let _ = menu.append_items(&[&open, &dct, &PredefinedMenuItem::separator(), &quit]);
            {
                let tx = tx.clone();
                let ctx = cc.egui_ctx.clone();
                MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
                    let _ = tx.send(UiEvent::Tray(e.id.0.clone()));
                    ctx.request_repaint();
                })));
            }
            {
                let tx = tx.clone();
                let ctx = cc.egui_ctx.clone();
                tray_icon::TrayIconEvent::set_event_handler(Some(move |e: tray_icon::TrayIconEvent| {
                    if let tray_icon::TrayIconEvent::Click { button: tray_icon::MouseButton::Left, button_state: tray_icon::MouseButtonState::Up, .. }
                    | tray_icon::TrayIconEvent::DoubleClick { .. } = e
                    {
                        let _ = tx.send(UiEvent::TrayClick);
                        ctx.request_repaint();
                    }
                }));
            }
            let ic = load_icon();
            let icon = tray_icon::Icon::from_rgba(ic.rgba, ic.width, ic.height).ok();
            let mut b = tray_icon::TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("OvozMatn").with_menu_on_left_click(false);
            if let Some(i) = icon {
                b = b.with_icon(i);
            }
            b.build().ok()
        };
        drop(tx);

        let mut app = App {
            settings,
            s: s.clone(),
            engine,
            queue,
            dict,
            page: Page::New,
            link: String::new(),
            history: Vec::new(),
            history_dirty,
            search: String::new(),
            editor: None,
            toast: None,
            hk_mgr,
            hotkey: None,
            esc,
            esc_on: false,
            ev_rx: rx,
            #[cfg(windows)]
            _tray: tray,
            hidden: start_hidden,
            quitting: false,
            capturing: false,
            hotkey_err: None,
            mics: crate::audio::input_device_names(),
            installing: Arc::new(Mutex::new(None)),
            confirm_delete: None,
            internal_text: String::new(),
            open_after: None,
            last_repaint_logic: Instant::now(),
            logo: None,
        };
        let initial: Vec<PathBuf> = initial_files.into_iter().filter(|p| p.is_file()).collect();
        if !initial.is_empty() {
            app.add_files(initial);
        }
        app.register_hotkey();
        // Demo (skrinshotlar uchun): OVOZMATN_PAGE=new|queue|history|dictation|settings|editor:<id>
        if let Ok(pg) = std::env::var("OVOZMATN_PAGE") {
            app.s.first_run_done = true;
            match pg.as_str() {
                "queue" => app.page = Page::Queue,
                "history" => app.page = Page::History,
                "dictation" => app.page = Page::Dictation,
                "settings" => app.page = Page::Settings,
                p if p.starts_with("editor:") => {
                    app.history = history::list();
                    let id = p[7..].to_string();
                    app.open_transcript(&id);
                }
                _ => {}
            }
        }
        if let Ok(th) = std::env::var("OVOZMATN_THEME") {
            app.s.theme = if th == "dark" { Theme::Dark } else { Theme::Light };
            apply_style(&cc.egui_ctx, app.s.theme);
        }
        if start_hidden {
            cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        app
    }


    fn p(&self) -> Pal {
        pal(self.s.theme)
    }

    fn save_settings(&mut self) {
        set_lang(self.s.lang);
        *self.settings.lock() = self.s.clone();
        self.s.save();
    }

    fn register_hotkey(&mut self) {
        self.hotkey_err = None;
        let Some(m) = &self.hk_mgr else { return };
        if let Some(old) = self.hotkey.take() {
            let _ = m.unregister(old);
        }
        match HotKey::from_str(&self.s.hotkey) {
            Ok(h) => match m.register(h) {
                Ok(()) => self.hotkey = Some(h),
                Err(_) => self.hotkey_err = Some(tr("s_hotkey_busy").to_string()),
            },
            Err(e) => self.hotkey_err = Some(e.to_string()),
        }
    }

    fn set_esc(&mut self, on: bool) {
        if on == self.esc_on {
            return;
        }
        if let Some(m) = &self.hk_mgr {
            if on {
                self.esc_on = m.register(self.esc).is_ok();
            } else {
                let _ = m.unregister(self.esc);
                self.esc_on = false;
            }
        }
    }

    fn start_dictation(&mut self, internal: bool) {
        if self.dict.phase() != Phase::Idle {
            return;
        }
        let target = platform::foreground();
        self.dict.send(Cmd::Start { target, internal });
        self.set_esc(true);
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn toast(&mut self, text: impl Into<String>, path: Option<PathBuf>, error: bool) {
        self.toast = Some(Toast { text: text.into(), at: Instant::now(), path, error });
    }

    fn add_files(&mut self, files: Vec<PathBuf>) {
        if self.s.engine == EngineKind::Eleven && self.s.eleven_key.trim().is_empty() {
            self.toast(tr("no_key"), None, true);
            return;
        }
        let n = files.len();
        for f in files {
            self.queue.add(Source::File(f), self.s.engine, self.s.diarize, self.s.num_speakers);
        }
        if n > 0 {
            self.page = Page::Queue;
        }
    }

    fn add_links(&mut self) {
        if self.s.engine == EngineKind::Eleven && self.s.eleven_key.trim().is_empty() {
            self.toast(tr("no_key"), None, true);
            return;
        }
        let links: Vec<String> = self.link.split_whitespace().filter(|l| tools::is_url(l)).map(|l| l.to_string()).collect();
        if links.is_empty() {
            return;
        }
        for l in links {
            let l = if l.starts_with("www.") { format!("https://{l}") } else { l };
            self.queue.add(Source::Url(l), self.s.engine, self.s.diarize, self.s.num_speakers);
        }
        self.link.clear();
        self.page = Page::Queue;
    }

    fn open_transcript(&mut self, id: &str) {
        if let Some(t) = history::load(id) {
            self.editor = Some(EditorState { t, dirty: false, last_change: Instant::now(), show_find: false, find: String::new(), repl: String::new(), show_opts: false });
            self.page = Page::Editor;
        }
    }

    fn flush_editor(&mut self) {
        if let Some(e) = &mut self.editor {
            if e.dirty {
                let _ = history::save(&e.t);
                e.dirty = false;
                self.history_dirty.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }

    fn handle_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.ev_rx.try_recv() {
            match ev {
                UiEvent::HotKey(e) => {
                    if Some(e.id) == self.hotkey.map(|h| h.id()) {
                        let ph = self.dict.phase();
                        match (self.s.hotkey_mode, e.state) {
                            (HotkeyMode::Toggle, HotKeyState::Pressed) => {
                                if ph == Phase::Idle {
                                    self.start_dictation(false);
                                } else if ph == Phase::Recording {
                                    self.dict.send(Cmd::Stop);
                                    self.set_esc(false);
                                }
                            }
                            (HotkeyMode::Hold, HotKeyState::Pressed) => {
                                if ph == Phase::Idle {
                                    self.start_dictation(false);
                                }
                            }
                            (HotkeyMode::Hold, HotKeyState::Released) => {
                                if ph == Phase::Recording {
                                    self.dict.send(Cmd::Stop);
                                    self.set_esc(false);
                                }
                            }
                            _ => {}
                        }
                    } else if e.id == self.esc.id() && e.state == HotKeyState::Pressed {
                        self.dict.send(Cmd::Cancel);
                        self.set_esc(false);
                    }
                }
                UiEvent::Tray(id) => match id.as_str() {
                    "open" => self.show_window(ctx),
                    "dict" => self.start_dictation(false),
                    "quit" => {
                        self.quitting = true;
                        self.flush_editor();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    _ => {}
                },
                UiEvent::TrayClick => self.show_window(ctx),
            }
        }
        if self.dict.phase() == Phase::Idle && self.esc_on {
            self.set_esc(false);
        }
    }

    // ----------------------------------------------------------------- overlay

    fn overlay(&mut self, ctx: &egui::Context) {
        let (phase, started, committed, open, level, internal) = {
            let g = self.dict.state.lock();
            (g.phase.clone(), g.started, g.committed.clone(), g.open.clone(), g.level, g.to_internal)
        };
        if phase == Phase::Idle || internal {
            return;
        }
        let p = pal(Theme::Dark);
        let lang = self.s.lang;
        let hk = hotkey_display(&self.s.hotkey);
        let hold = self.s.hotkey_mode == HotkeyMode::Hold;
        let size = Vec2::new(620.0, 150.0);
        let mon = ctx.input(|i| i.viewport().monitor_size).unwrap_or(Vec2::new(1920.0, 1080.0));
        let pos = egui::pos2(((mon.x - size.x) / 2.0).max(0.0), (mon.y - size.y - 90.0).max(0.0));
        let vb = egui::ViewportBuilder::default()
            .with_title("OvozMatn — diktovka")
            .with_inner_size(size)
            .with_position(pos)
            .with_decorations(false)
            .with_resizable(false)
            .with_always_on_top()
            .with_transparent(true)
            .with_taskbar(false)
            .with_active(false);
        let mut cancel = false;
        let mut finish = false;
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("dict_overlay"), vb, |ui, _class| {
            let frame = egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(0x17, 0x21, 0x2B, 248))
                .stroke(Stroke::new(1.0, Color32::from_rgb(0x2B, 0x3A, 0x4A)))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(Margin::symmetric(18, 14));
            egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::TRANSPARENT)).show(ui, |ui| {
                frame.show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.horizontal(|ui| {
                        let t = ui.ctx().input(|i| i.time) as f32;
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                        let pulse = if phase == Phase::Recording { 0.6 + 0.4 * (t * 4.0).sin().abs() } else { 0.4 };
                        let rad = 5.0 + 2.0 * level.min(1.0).sqrt();
                        ui.painter().circle_filled(r.center(), rad, Color32::from_rgb(0xF0, 0x55, 0x5A).gamma_multiply(pulse));
                        let secs = started.map(|s| s.elapsed().as_secs_f32()).unwrap_or(0.0);
                        ui.label(RichText::new(fmt_clock(secs)).color(p.sub).font(FontId::proportional(13.5)));
                        ui.label(
                            RichText::new(if phase == Phase::Recording { i18n::t(lang, "dict_listening") } else { i18n::t(lang, "dict_finishing") })
                                .color(p.sub)
                                .font(FontId::proportional(13.5)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new(RichText::new("✕").color(p.sub)).frame(false)).clicked() {
                                cancel = true;
                            }
                            if phase == Phase::Recording
                                && ui
                                    .add(egui::Button::new(RichText::new(i18n::t(lang, "dict_stop")).color(Color32::WHITE).font(bold(13.0))).fill(p.accent).corner_radius(CornerRadius::same(8)))
                                    .clicked()
                            {
                                finish = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    // matn: oxirgi qismi ko'rinadi
                    let mut job = egui::text::LayoutJob::default();
                    let full_c: String = committed.clone();
                    let total = full_c.chars().count() + open.chars().count();
                    let skip = total.saturating_sub(170);
                    let c_skip = skip.min(full_c.chars().count());
                    let c_txt: String = full_c.chars().skip(c_skip).collect();
                    let o_txt: String = open.chars().skip(skip - c_skip).collect();
                    let pre = if skip > 0 { "…" } else { "" };
                    let f = FontId::proportional(17.0);
                    job.append(&format!("{pre}{c_txt}"), 0.0, egui::TextFormat::simple(f.clone(), Color32::WHITE));
                    if !o_txt.is_empty() {
                        job.append(&o_txt, if c_txt.is_empty() { 0.0 } else { 5.0 }, egui::TextFormat::simple(f, Color32::from_rgb(0x9F, 0xB1, 0xC4)));
                    }
                    if c_txt.is_empty() && o_txt.is_empty() {
                        job.append("…", 0.0, egui::TextFormat::simple(FontId::proportional(17.0), p.sub));
                    }
                    job.wrap.max_width = ui.available_width();
                    job.wrap.max_rows = 3;
                    ui.label(job);
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        let hint = if hold { i18n::t(lang, "dict_hint_hold").to_string() } else { format!("{hk} — {}", i18n::t(lang, "dict_hint_toggle")) };
                        ui.label(RichText::new(format!("{hint}  ·  {}", i18n::t(lang, "dict_esc"))).color(p.sub).font(FontId::proportional(12.0)));
                    });
                });
            });
        });
        if cancel {
            self.dict.send(Cmd::Cancel);
            self.set_esc(false);
        }
        if finish {
            self.dict.send(Cmd::Stop);
            self.set_esc(false);
        }
    }

    // ----------------------------------------------------------------- pages

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let p = self.p();
        egui::Panel::left("side").exact_size(232.0).resizable(false).frame(egui::Frame::new().fill(p.side).inner_margin(Margin::symmetric(14, 18)).stroke(Stroke::new(1.0, p.border))).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(38.0), egui::Sense::hover());
                let tex = self.logo.get_or_insert_with(|| {
                    let ic = load_icon();
                    ui.ctx().load_texture("logo", egui::ColorImage::from_rgba_unmultiplied([ic.width as usize, ic.height as usize], &ic.rgba), egui::TextureOptions::LINEAR)
                });
                ui.painter().image(tex.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                ui.vertical(|ui| {
                    ui.add_space(1.0);
                    ui.label(RichText::new("OvozMatn").font(bold(17.0)));
                    ui.label(RichText::new(tr("app_sub")).color(p.sub).font(FontId::proportional(11.5)));
                });
            });
            ui.add_space(18.0);
            let pending = self.queue.pending();
            let items = [
                (Page::New, "➕", tr("nav_new"), 0usize),
                (Page::Queue, "⏳", tr("nav_queue"), pending),
                (Page::History, "🕘", tr("nav_history"), 0),
                (Page::Dictation, "🎤", tr("nav_dictation"), 0),
                (Page::Settings, "⚙", tr("nav_settings"), 0),
            ];
            for (pg, icon, label, badge) in items {
                let sel = self.page == pg || (pg == Page::History && self.page == Page::Editor);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), egui::Sense::click());
                if sel {
                    ui.painter().rect_filled(r, CornerRadius::same(10), p.soft);
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::same(10), p.bg);
                }
                let col = if sel { p.accent } else { p.text };
                ui.painter().text(r.left_center() + Vec2::new(14.0, 0.0), egui::Align2::LEFT_CENTER, icon, FontId::proportional(16.0), col);
                ui.painter().text(r.left_center() + Vec2::new(44.0, 0.0), egui::Align2::LEFT_CENTER, label, if sel { bold(14.5) } else { FontId::proportional(14.5) }, col);
                if badge > 0 {
                    let c = r.right_center() - Vec2::new(22.0, 0.0);
                    ui.painter().circle_filled(c, 10.0, p.accent);
                    ui.painter().text(c, egui::Align2::CENTER_CENTER, badge.to_string(), bold(11.5), Color32::WHITE);
                }
                if resp.clicked() {
                    if self.page == Page::Editor {
                        self.flush_editor();
                    }
                    self.page = pg;
                    if pg == Page::History {
                        self.history_dirty.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                }
                ui.add_space(2.0);
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                let ready = self.engine.get().is_some();
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.0, if ready { p.ok } else { p.sub });
                    ui.label(RichText::new(if ready { tr("model_ready") } else { tr("model_loading") }).color(p.sub).font(FontId::proportional(12.0)));
                });
                egui::Frame::new().fill(p.bg).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(tr("nav_dictation")).color(p.sub).font(FontId::proportional(11.5)));
                    ui.label(RichText::new(hotkey_display(&self.s.hotkey)).font(bold(14.0)));
                });
            });
        });
    }

    fn page_header(&self, ui: &mut egui::Ui, title: &str, sub: &str) {
        let p = self.p();
        ui.label(RichText::new(title).font(bold(24.0)));
        if !sub.is_empty() {
            ui.label(RichText::new(sub).color(p.sub));
        }
        ui.add_space(14.0);
    }

    fn page_new(&mut self, ui: &mut egui::Ui) {
        let p = self.p();
        self.page_header(ui, tr("new_title"), tr("new_sub"));
        let hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        // tashlash maydoni
        let h = 190.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), egui::Sense::click());
        let fill = if hovering || resp.hovered() { p.soft } else { p.card };
        ui.painter().rect_filled(rect, CornerRadius::same(16), fill);
        let stroke_col = if hovering { p.accent } else { p.border };
        let r = rect.shrink(1.0);
        let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        ui.painter().extend(egui::Shape::dashed_line(&pts, Stroke::new(1.5, stroke_col), 8.0, 6.0));
        let c = rect.center();
        ui.painter().circle_filled(c - Vec2::new(0.0, 40.0), 26.0, p.soft);
        ui.painter().text(c - Vec2::new(0.0, 40.0), egui::Align2::CENTER_CENTER, "⬆", FontId::proportional(22.0), p.accent);
        ui.painter().text(c + Vec2::new(0.0, 6.0), egui::Align2::CENTER_CENTER, tr("drop_here"), bold(17.0), p.text);
        ui.painter().text(c + Vec2::new(0.0, 30.0), egui::Align2::CENTER_CENTER, tr("drop_formats"), FontId::proportional(12.5), p.sub);
        ui.painter().text(c + Vec2::new(0.0, 58.0), egui::Align2::CENTER_CENTER, format!("📂  {}", tr("choose_files")), bold(13.5), p.accent);
        if resp.clicked() {
            let mut d = rfd::FileDialog::new().add_filter(
                "Audio / Video",
                &["mp3", "mp4", "m4a", "wav", "ogg", "oga", "opus", "webm", "mkv", "mov", "avi", "flac", "aac", "wma", "wmv", "amr", "3gp", "mpeg", "mpg", "m4v", "ts"],
            );
            if !self.s.last_dir.is_empty() {
                d = d.set_directory(&self.s.last_dir);
            }
            if let Some(files) = d.pick_files() {
                if let Some(dir) = files.first().and_then(|f| f.parent()) {
                    self.s.last_dir = dir.display().to_string();
                    self.save_settings();
                }
                self.add_files(files);
            }
        }
        ui.add_space(14.0);
        // havola
        card(ui, p, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("🔗").font(FontId::proportional(16.0)));
                let w = (ui.available_width() - 290.0).max(160.0);
                let te = ui.add(egui::TextEdit::singleline(&mut self.link).hint_text(tr("link_hint")).desired_width(w).margin(Margin::symmetric(10, 8)));
                // sichqoncha bilan qo'yish: tugma yoki o'ng tugma menyusi
                let mut paste = secondary(ui, p, tr("paste")).clicked();
                te.context_menu(|ui| {
                    if ui.button(tr("paste")).clicked() {
                        paste = true;
                        ui.close();
                    }
                });
                if paste {
                    match crate::platform::paste() {
                        Some(t) => self.link = t.split_whitespace().collect::<Vec<_>>().join(" "),
                        None => self.toast(tr("clip_empty").to_string(), None, true),
                    }
                }
                let enter = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if primary(ui, p, tr("transcribe")).clicked() || enter {
                    self.add_links();
                }
            });
        });
        ui.add_space(14.0);
        // sozlamalar
        let mut changed = false;
        card(ui, p, |ui| {
            egui::Grid::new("opts").num_columns(2).spacing(Vec2::new(18.0, 12.0)).show(ui, |ui| {
                ui.label(RichText::new(tr("engine")).color(p.sub));
                ui.horizontal(|ui| {
                    changed |= ui.radio_value(&mut self.s.engine, EngineKind::Local, tr("engine_local")).changed();
                    changed |= ui.radio_value(&mut self.s.engine, EngineKind::Eleven, tr("engine_eleven")).changed();
                });
                ui.end_row();
                ui.label(RichText::new(tr("speakers")).color(p.sub));
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut self.s.diarize, "").changed();
                    ui.add_enabled_ui(self.s.diarize, |ui| {
                        let txt = if self.s.num_speakers == 0 { tr("auto").to_string() } else { self.s.num_speakers.to_string() };
                        egui::ComboBox::from_id_salt("nsp").selected_text(txt).width(80.0).show_ui(ui, |ui| {
                            changed |= ui.selectable_value(&mut self.s.num_speakers, 0, tr("auto")).changed();
                            for n in 1..=8 {
                                changed |= ui.selectable_value(&mut self.s.num_speakers, n, n.to_string()).changed();
                            }
                        });
                    });
                });
                ui.end_row();
                ui.label(RichText::new(tr("script")).color(p.sub));
                ui.horizontal(|ui| {
                    changed |= ui.radio_value(&mut self.s.script, Script::Latin, tr("latin")).changed();
                    changed |= ui.radio_value(&mut self.s.script, Script::Cyrillic, tr("cyrillic")).changed();
                    changed |= ui.radio_value(&mut self.s.script, Script::Mixed, tr("mixed")).changed();
                });
                ui.end_row();
            });
        });
        if changed {
            self.save_settings();
        }
        // so'nggi ishlar
        let recent: Vec<Entry> = self.history.iter().take(4).cloned().collect();
        if !recent.is_empty() {
            ui.add_space(18.0);
            section_title(ui, tr("recent"));
            for e in recent {
                if self.history_row(ui, &e, false) {
                    self.open_transcript(&e.id);
                }
            }
        }
    }

    /// true: ochish bosildi
    fn history_row(&mut self, ui: &mut egui::Ui, e: &Entry, deletable: bool) -> bool {
        let p = self.p();
        let mut open = false;
        let resp = egui::Frame::new()
            .fill(p.card)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - if deletable { 120.0 } else { 20.0 });
                        ui.label(RichText::new(&e.title).font(bold(14.5)));
                        let date = e.created.chars().take(16).collect::<String>().replace('T', " ");
                        ui.label(RichText::new(format!("{}  ·  {}  ·  {}", date, fmt_clock(e.duration), e.engine)).color(p.sub).font(FontId::proportional(12.0)));
                        let prev: String = e.preview.chars().take(130).collect();
                        ui.add(egui::Label::new(RichText::new(prev).color(p.sub).font(FontId::proportional(13.0))).truncate());
                    });
                    if deletable {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.confirm_delete.as_deref() == Some(e.id.as_str()) {
                                if ghost(ui, p, tr("no"), p.sub).clicked() {
                                    self.confirm_delete = None;
                                }
                                if ghost(ui, p, tr("yes"), p.danger).clicked() {
                                    history::delete(&e.id);
                                    self.confirm_delete = None;
                                    self.history_dirty.store(true, std::sync::atomic::Ordering::Relaxed);
                                }
                            } else if ghost(ui, p, "🗑", p.sub).on_hover_text(tr("delete")).clicked() {
                                self.confirm_delete = Some(e.id.clone());
                            }
                        });
                    }
                });
            })
            .response;
        let resp = resp.interact(egui::Sense::click());
        if resp.clicked() && self.confirm_delete.is_none() {
            open = true;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        ui.add_space(6.0);
        open
    }

    fn page_queue(&mut self, ui: &mut egui::Ui) {
        let p = self.p();
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("nav_queue")).font(bold(24.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary(ui, p, tr("clear_done")).clicked() {
                    self.queue.remove_finished();
                }
            });
        });
        ui.add_space(12.0);
        struct Row {
            id: u64,
            title: String,
            stage: Stage,
            preview: String,
            src: String,
        }
        let rows: Vec<Row> = self
            .queue
            .jobs
            .lock()
            .iter()
            .rev()
            .map(|j| Row {
                id: j.id,
                title: j.title.clone(),
                stage: j.stage.clone(),
                preview: j.preview.clone(),
                src: match &j.source {
                    Source::File(_) => "📄".into(),
                    Source::Url(u) => tools::platform_name(u).to_string(),
                },
            })
            .collect();
        if rows.is_empty() {
            card(ui, p, |ui| {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| ui.label(RichText::new(tr("queue_empty")).color(p.sub)));
                ui.add_space(20.0);
            });
            return;
        }
        for r in rows {
            card(ui, p, |ui| {
                ui.horizontal(|ui| {
                    egui::Frame::new().fill(p.soft).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(8, 3)).show(ui, |ui| {
                        ui.label(RichText::new(&r.src).color(p.accent).font(bold(12.0)));
                    });
                    ui.add(egui::Label::new(RichText::new(&r.title).font(bold(14.5))).truncate());
                });
                let (label, prog, color) = match &r.stage {
                    Stage::Queued => (tr("st_queued").to_string(), None, p.sub),
                    Stage::Installing(n, f) => (format!("{}: {n}", tr("st_install")), Some(*f), p.sub),
                    Stage::Downloading(f) => (tr("st_download").to_string(), Some(*f), p.sub),
                    Stage::Transcribing(f) => (tr("st_transcribe").to_string(), Some(*f), p.sub),
                    Stage::Diarizing(f) => (tr("st_diar").to_string(), Some(*f), p.sub),
                    Stage::Uploading => (tr("st_upload").to_string(), Some(-1.0), p.sub),
                    Stage::Done(_) => (format!("✓ {}", tr("st_done")), None, p.ok),
                    Stage::Failed(e) => (format!("{}: {}", tr("st_failed"), self.friendly_error(e)), None, p.danger),
                    Stage::Cancelled => (tr("st_cancelled").to_string(), None, p.sub),
                };
                ui.label(RichText::new(label).color(color).font(FontId::proportional(13.0)));
                if let Some(f) = prog {
                    let bar = if f < 0.0 { egui::ProgressBar::new(0.0).animate(true) } else { egui::ProgressBar::new(f).show_percentage() };
                    ui.add(bar.desired_height(8.0).fill(p.accent).corner_radius(CornerRadius::same(4)));
                    ui.ctx().request_repaint_after(Duration::from_millis(250));
                }
                if !r.preview.is_empty() && matches!(r.stage, Stage::Transcribing(_)) {
                    let pv: String = r.preview.chars().rev().take(180).collect::<Vec<_>>().into_iter().rev().collect();
                    ui.label(RichText::new(format!("…{pv}")).color(p.sub).italics().font(FontId::proportional(13.0)));
                }
                ui.horizontal(|ui| match &r.stage {
                    Stage::Done(tid) => {
                        if primary(ui, p, tr("open")).clicked() {
                            let tid = tid.clone();
                            self.open_transcript(&tid);
                        }
                        if ghost(ui, p, tr("remove"), p.sub).clicked() {
                            self.queue.remove(r.id);
                        }
                    }
                    Stage::Failed(_) | Stage::Cancelled => {
                        if secondary(ui, p, tr("retry")).clicked() {
                            self.queue.retry(r.id);
                        }
                        if ghost(ui, p, tr("remove"), p.sub).clicked() {
                            self.queue.remove(r.id);
                        }
                    }
                    _ => {
                        if ghost(ui, p, tr("cancel"), p.danger).clicked() {
                            self.queue.cancel(r.id);
                        }
                    }
                });
            });
            ui.add_space(8.0);
        }
    }

    fn friendly_error(&self, e: &str) -> String {
        let l = e.to_lowercase();
        if e == "no_speech" {
            return tr("err_no_speech").to_string();
        }
        if e == "no_audio" || l.contains("does not contain any stream") || l.contains("output file is empty") {
            return tr("err_no_audio").to_string();
        }
        if l.contains("login") || l.contains("cookies") || l.contains("sign in") || l.contains("rate-limit") || l.contains("not available") && l.contains("instagram") {
            return format!("{} ({})", tr("err_login"), e.chars().take(140).collect::<String>());
        }
        if l.contains("no video could be found") || l.contains("there is no video in this post") || l.contains("no video formats found") {
            return tr("err_no_video").to_string();
        }
        if l.contains("unsupported url") || l.contains("is not a valid url") {
            return tr("err_bad_url").to_string();
        }
        if l.contains("getaddrinfo failed") || l.contains("name resolution") || l.contains("failed to resolve") || l.contains("connection refused") || l.contains("timed out") {
            return tr("err_network").to_string();
        }
        e.chars().take(260).collect()
    }

    fn page_history(&mut self, ui: &mut egui::Ui) {
        let p = self.p();
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("nav_history")).font(bold(24.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(format!("🔍 {}", tr("search"))).desired_width(260.0).margin(Margin::symmetric(10, 6)));
            });
        });
        ui.add_space(12.0);
        let q = self.search.trim().to_lowercase();
        let list: Vec<Entry> = self.history.iter().filter(|e| q.is_empty() || e.search.contains(&q)).cloned().collect();
        if list.is_empty() {
            card(ui, p, |ui| {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| ui.label(RichText::new(tr("history_empty")).color(p.sub)));
                ui.add_space(20.0);
            });
            return;
        }
        for e in list {
            if self.history_row(ui, &e, true) {
                self.open_transcript(&e.id);
            }
        }
    }

    fn export_to(&mut self, f: Format) {
        let Some(ed) = &self.editor else { return };
        let name = format!("{}.{}", export::safe_name(&ed.t.title), f.ext());
        let mut d = rfd::FileDialog::new().set_file_name(&name).add_filter(f.label(), &[f.ext()]);
        if !self.s.last_dir.is_empty() {
            d = d.set_directory(&self.s.last_dir);
        }
        let Some(path) = d.save_file() else { return };
        let res = export::write(&ed.t, f, &self.s.export, &path);
        if let Some(dir) = path.parent() {
            self.s.last_dir = dir.display().to_string();
            self.save_settings();
        }
        match res {
            Ok(()) => self.toast(format!("{} {}", tr("saved_to"), path.display()), Some(path), false),
            Err(e) => self.toast(e, None, true),
        }
    }

    fn page_editor(&mut self, ui: &mut egui::Ui) {
        let p = self.p();
        let lang = self.s.lang;
        let tr = |k: &str| i18n::t(lang, k);
        let Some(ed) = &mut self.editor else {
            self.page = Page::History;
            return;
        };
        let mut export_fmt: Option<Format> = None;
        let mut go_back = false;
        let mut copy_all = false;
        let mut opts_changed = false;
        // sarlavha
        ui.horizontal(|ui| {
            if ghost(ui, p, &format!("← {}", tr("back")), p.accent).clicked() {
                go_back = true;
            }
        });
        let title_resp = ui.add(egui::TextEdit::singleline(&mut ed.t.title).font(bold(22.0)).frame(egui::Frame::NONE).desired_width(f32::INFINITY));
        if title_resp.changed() {
            ed.dirty = true;
            ed.last_change = Instant::now();
        }
        let words: usize = ed.t.segments.iter().map(|s| s.text.split_whitespace().count()).sum();
        let date = ed.t.created.chars().take(16).collect::<String>().replace('T', " ");
        ui.label(RichText::new(format!("{}  ·  {}  ·  {} {}  ·  {}", fmt_clock(ed.t.duration), date, words, tr("words"), ed.t.engine)).color(p.sub).font(FontId::proportional(12.5)));
        if tools::is_url(&ed.t.source) {
            ui.hyperlink_to(RichText::new(&ed.t.source).font(FontId::proportional(12.5)), &ed.t.source);
        }
        ui.add_space(8.0);
        // asboblar paneli
        ui.horizontal_wrapped(|ui| {
            ui.scope(|ui| {
                let v = &mut ui.style_mut().visuals.widgets;
                v.inactive.weak_bg_fill = p.accent;
                v.inactive.bg_fill = p.accent;
                v.hovered.weak_bg_fill = p.accent.gamma_multiply(0.9);
                v.hovered.bg_fill = p.accent.gamma_multiply(0.9);
                v.open.weak_bg_fill = p.accent;
                ui.menu_button(RichText::new(format!("⬇  {}", tr("export"))).color(Color32::WHITE).font(bold(14.0)), |ui| {
                ui.set_min_width(230.0);
                    ui.style_mut().visuals = ui.ctx().global_style().visuals.clone();
                    for f in Format::ALL {
                        if ui.add(egui::Button::new(format!("{}   .{}", f.label(), f.ext())).frame(false)).clicked() {
                            export_fmt = Some(f);
                            ui.close();
                        }
                    }
                });
            });
            if secondary(ui, p, &format!("📋  {}", tr("copy_all"))).clicked() {
                copy_all = true;
            }
            if secondary(ui, p, &format!("🔍  {}", tr("find"))).clicked() {
                ed.show_find = !ed.show_find;
            }
            if secondary(ui, p, &format!("⚙  {}", tr("export_opts"))).clicked() {
                ed.show_opts = !ed.show_opts;
            }
        });
        if ed.show_find {
            ui.add_space(6.0);
            card(ui, p, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut ed.find).hint_text(tr("find")).desired_width(200.0));
                    ui.add(egui::TextEdit::singleline(&mut ed.repl).hint_text(tr("replace_with")).desired_width(200.0));
                    if secondary(ui, p, tr("replace_all")).clicked() && !ed.find.is_empty() {
                        let mut n = 0;
                        for s in ed.t.segments.iter_mut() {
                            let c = s.text.matches(ed.find.as_str()).count();
                            if c > 0 {
                                n += c;
                                s.text = s.text.replace(ed.find.as_str(), &ed.repl);
                                s.edited = true;
                            }
                        }
                        ed.dirty = true;
                        ed.last_change = Instant::now();
                        ui.label(format!("{n} {}", tr("replaced")));
                    }
                    if !ed.find.is_empty() {
                        let n: usize = ed.t.segments.iter().map(|s| s.text.matches(ed.find.as_str()).count()).sum();
                        ui.label(RichText::new(format!("{n}")).color(p.sub));
                    }
                });
            });
        }
        if ed.show_opts {
            ui.add_space(6.0);
            card(ui, p, |ui| {
                let o = &mut self.s.export;
                opts_changed |= ui.checkbox(&mut o.timestamps, tr("opt_ts")).changed();
                opts_changed |= ui.checkbox(&mut o.speakers, tr("opt_sp")).changed();
                ui.horizontal(|ui| {
                    ui.label(tr("opt_chars"));
                    opts_changed |= ui.add(egui::DragValue::new(&mut o.max_chars).range(16..=80)).changed();
                    ui.add_space(12.0);
                    ui.label(tr("opt_lines"));
                    opts_changed |= ui.add(egui::DragValue::new(&mut o.max_lines).range(1..=3)).changed();
                    ui.add_space(12.0);
                    ui.label(tr("opt_dur"));
                    opts_changed |= ui.add(egui::DragValue::new(&mut o.max_dur).range(1.5..=12.0).speed(0.1)).changed();
                });
                if ed.t.has_speakers() {
                    ui.add_space(6.0);
                    ui.label(RichText::new(tr("speaker_names")).font(bold(13.5)));
                    let n = ed.t.speakers.len().max(ed.t.segments.iter().filter_map(|s| s.speaker).max().map(|m| m + 1).unwrap_or(0));
                    while ed.t.speakers.len() < n {
                        let k = ed.t.speakers.len();
                        ed.t.speakers.push(format!("Speaker {}", k + 1));
                    }
                    ui.horizontal_wrapped(|ui| {
                        for name in ed.t.speakers.iter_mut() {
                            if ui.add(egui::TextEdit::singleline(name).desired_width(140.0)).changed() {
                                ed.dirty = true;
                                ed.last_change = Instant::now();
                            }
                        }
                    });
                }
            });
        }
        ui.add_space(10.0);
        // matn
        let diar = ed.t.has_speakers();
        let speakers = ed.t.speakers.clone();
        let mut merge: Option<usize> = None;
        egui::Frame::new().fill(p.card).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(14)).inner_margin(Margin::symmetric(20, 16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let n = ed.t.segments.len();
                for i in 0..n {
                    let seg = &mut ed.t.segments[i];
                    if seg.para && i > 0 {
                        ui.add_space(10.0);
                    }
                    ui.horizontal_top(|ui| {
                        ui.add_sized(
                            Vec2::new(52.0, 22.0),
                            egui::Label::new(RichText::new(fmt_clock(seg.start)).color(p.accent).font(FontId::proportional(12.5))),
                        );
                        if diar {
                            let cur = seg.speaker.map(|k| speakers.get(k).cloned().unwrap_or(format!("Speaker {}", k + 1))).unwrap_or("—".into());
                            egui::ComboBox::from_id_salt(("sp", i)).selected_text(RichText::new(cur).font(bold(12.5))).width(110.0).show_ui(ui, |ui| {
                                for (k, nm) in speakers.iter().enumerate() {
                                    if ui.selectable_label(seg.speaker == Some(k), nm).clicked() {
                                        seg.speaker = Some(k);
                                        ed.dirty = true;
                                        ed.last_change = Instant::now();
                                    }
                                }
                            });
                        }
                        let te = ui.add(
                            egui::TextEdit::multiline(&mut seg.text)
                                .frame(egui::Frame::NONE)
                                .desired_rows(1)
                                .desired_width(ui.available_width() - 30.0)
                                .font(FontId::proportional(15.5)),
                        );
                        if te.changed() {
                            seg.edited = true;
                            ed.dirty = true;
                            ed.last_change = Instant::now();
                        }
                        if i > 0 && te.has_focus() {
                            if ui.add(egui::Button::new(RichText::new("⬆").color(p.sub)).frame(false)).on_hover_text(tr("merge_up")).clicked() {
                                merge = Some(i);
                            }
                        }
                    });
                }
            });
        });
        if let Some(i) = merge {
            let s = ed.t.segments.remove(i);
            let prev = &mut ed.t.segments[i - 1];
            prev.text = format!("{} {}", prev.text.trim_end(), s.text.trim_start());
            prev.words.extend(s.words);
            prev.end = s.end;
            prev.edited = true;
            ed.dirty = true;
            ed.last_change = Instant::now();
        }
        let text_for_copy = if copy_all { Some(export::txt(&ed.t, &self.s.export)) } else { None };
        if let Some(t) = text_for_copy {
            platform::copy(&t);
            self.toast(tr("copied"), None, false);
        }
        if opts_changed {
            self.save_settings();
        }
        if let Some(f) = export_fmt {
            self.flush_editor();
            self.export_to(f);
        }
        if go_back {
            self.flush_editor();
            self.page = Page::History;
            self.history_dirty.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    fn page_dictation(&mut self, ui: &mut egui::Ui) {
        let p = self.p();
        self.page_header(ui, tr("dict_title"), tr("dict_sub"));
        let (phase, committed, open, result, err, hist) = {
            let mut g = self.dict.state.lock();
            let r = g.internal_result.take();
            (g.phase.clone(), g.committed.clone(), g.open.clone(), r, g.error.clone(), g.history.clone())
        };
        if let Some(r) = result {
            if !self.internal_text.is_empty() {
                self.internal_text.push(' ');
            }
            self.internal_text.push_str(&r);
        }
        card(ui, p, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("dict_hotkey")).color(p.sub));
                egui::Frame::new().fill(p.soft).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(10, 5)).show(ui, |ui| {
                    ui.label(RichText::new(hotkey_display(&self.s.hotkey)).font(bold(15.0)).color(p.accent));
                });
                ui.label(RichText::new(if self.s.hotkey_mode == HotkeyMode::Hold { tr("mode_hold") } else { tr("mode_toggle") }).color(p.sub).font(FontId::proportional(12.5)));
            });
            if let Some(e) = &self.hotkey_err {
                ui.label(RichText::new(e).color(p.danger));
            }
            ui.add_space(10.0);
            let recording = phase != Phase::Idle;
            ui.horizontal(|ui| {
                if !recording {
                    if primary(ui, p, &format!("🎤  {}", tr("dict_try"))).clicked() {
                        self.start_dictation(true);
                    }
                } else if primary(ui, p, &format!("■  {}", tr("dict_stop"))).clicked() {
                    self.dict.send(Cmd::Stop);
                    self.set_esc(false);
                }
                if recording {
                    ui.spinner();
                    ui.label(RichText::new(if phase == Phase::Recording { tr("dict_listening") } else { tr("dict_finishing") }).color(p.sub));
                }
            });
            if let Some(e) = &err {
                ui.label(RichText::new(format!("{}: {e}", tr("mic_error"))).color(p.danger));
            }
            ui.add_space(6.0);
            let live = recording && self.dict.state.lock().to_internal;
            if live {
                let mut job = egui::text::LayoutJob::default();
                job.append(&self.internal_text, 0.0, egui::TextFormat::simple(FontId::proportional(15.0), p.text));
                job.append(&format!(" {committed}"), 0.0, egui::TextFormat::simple(FontId::proportional(15.0), p.text));
                job.append(&format!(" {open}"), 0.0, egui::TextFormat::simple(FontId::proportional(15.0), p.sub));
                egui::Frame::new().fill(p.bg).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(12)).show(ui, |ui| {
                    ui.set_min_height(110.0);
                    ui.set_width(ui.available_width());
                    ui.label(job);
                });
            } else {
                ui.add(egui::TextEdit::multiline(&mut self.internal_text).desired_rows(5).desired_width(f32::INFINITY).font(FontId::proportional(15.0)).margin(Margin::same(12)));
                if !self.internal_text.is_empty() {
                    ui.horizontal(|ui| {
                        if secondary(ui, p, &format!("📋  {}", tr("copy"))).clicked() {
                            platform::copy(&self.internal_text);
                            self.toast(tr("copied"), None, false);
                        }
                        if ghost(ui, p, tr("delete"), p.sub).clicked() {
                            self.internal_text.clear();
                        }
                    });
                }
            }
        });
        ui.add_space(16.0);
        section_title(ui, tr("dict_history"));
        if hist.is_empty() {
            ui.label(RichText::new(tr("dict_none")).color(p.sub));
        }
        for (when, text) in hist.iter().take(20) {
            egui::Frame::new().fill(p.card).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(when).color(p.sub).font(FontId::proportional(12.0)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ghost(ui, p, &format!("📋 {}", tr("copy")), p.accent).clicked() {
                            platform::copy(text);
                            self.toast = Some(Toast { text: tr("copied").into(), at: Instant::now(), path: None, error: false });
                        }
                    });
                });
                ui.label(text);
            });
            ui.add_space(4.0);
        }
    }

    fn component_row(&mut self, ui: &mut egui::Ui, name: &'static str, label: &str) {
        let p = self.p();
        let found = if name == "speaker model" { crate::diar::model_path().is_file() } else { tools::find(name).is_some() };
        ui.label(label);
        ui.horizontal(|ui| {
            if found {
                ui.label(RichText::new(format!("✓ {}", tr("installed"))).color(p.ok));
            } else {
                ui.label(RichText::new(tr("not_installed")).color(p.sub));
                let busy = self.installing.lock().clone();
                match busy {
                    Some((n, f)) if n == name => {
                        ui.add(egui::ProgressBar::new(f).desired_width(140.0).show_percentage());
                        ui.ctx().request_repaint_after(Duration::from_millis(200));
                    }
                    Some(_) => {}
                    None => {
                        let can = match name {
                            "ffmpeg" => tools::downloadable(&tools::FFMPEG),
                            "yt-dlp" => tools::downloadable(&tools::YTDLP),
                            "deno" => tools::downloadable(&tools::DENO),
                            _ => true,
                        };
                        if !can {
                            ui.label(RichText::new(tools::install_hint(name)).monospace().color(p.sub));
                        } else if secondary(ui, p, tr("download")).clicked() {
                            let inst = self.installing.clone();
                            let ctx = ui.ctx().clone();
                            *inst.lock() = Some((name.to_string(), 0.0));
                            std::thread::spawn(move || {
                                let upd = |g: u64, t: u64| {
                                    *inst.lock() = Some((name.to_string(), if t > 0 { g as f32 / t as f32 } else { 0.0 }));
                                    ctx.request_repaint();
                                };
                                let _ = match name {
                                    "ffmpeg" => tools::install(&tools::FFMPEG, upd, &|| false).map(|_| ()),
                                    "yt-dlp" => tools::install(&tools::YTDLP, upd, &|| false).map(|_| ()),
                                    "deno" => tools::install(&tools::DENO, upd, &|| false).map(|_| ()),
                                    _ => crate::diar::download_model(upd).map(|_| ()),
                                };
                                *inst.lock() = None;
                                ctx.request_repaint();
                            });
                        }
                    }
                }
            }
        });
        ui.end_row();
    }

    fn page_settings(&mut self, ui: &mut egui::Ui) {
        let p = self.p();
        ui.label(RichText::new(tr("nav_settings")).font(bold(24.0)));
        ui.add_space(12.0);
        let mut changed = false;
        let mut theme_changed = false;
        let mut autostart_changed = false;
        // umumiy
        card(ui, p, |ui| {
            section_title(ui, tr("s_general"));
            egui::Grid::new("g1").num_columns(2).spacing(Vec2::new(24.0, 12.0)).show(ui, |ui| {
                ui.label(tr("s_lang"));
                ui.horizontal(|ui| {
                    changed |= ui.selectable_value(&mut self.s.lang, Lang::Uz, "O'zbekcha").changed();
                    changed |= ui.selectable_value(&mut self.s.lang, Lang::Ru, "Русский").changed();
                    changed |= ui.selectable_value(&mut self.s.lang, Lang::En, "English").changed();
                });
                ui.end_row();
                ui.label(tr("s_theme"));
                ui.horizontal(|ui| {
                    theme_changed |= ui.selectable_value(&mut self.s.theme, Theme::Light, format!("☀ {}", tr("light"))).changed();
                    theme_changed |= ui.selectable_value(&mut self.s.theme, Theme::Dark, format!("🌙 {}", tr("dark"))).changed();
                });
                ui.end_row();
                ui.label("");
                autostart_changed |= ui.checkbox(&mut self.s.autostart, tr("s_autostart")).changed();
                ui.end_row();
                ui.label("");
                changed |= ui.checkbox(&mut self.s.close_to_tray, tr("s_tray")).changed();
                ui.end_row();
            });
        });
        ui.add_space(12.0);
        // diktovka
        let mut new_hotkey: Option<String> = None;
        card(ui, p, |ui| {
            section_title(ui, tr("s_dict"));
            egui::Grid::new("g2").num_columns(2).spacing(Vec2::new(24.0, 12.0)).show(ui, |ui| {
                ui.label(tr("s_hotkey"));
                ui.horizontal(|ui| {
                    if self.capturing {
                        egui::Frame::new().fill(p.soft).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(10, 5)).show(ui, |ui| {
                            ui.label(RichText::new(tr("s_press_keys")).color(p.accent));
                        });
                        // bosilgan kombinatsiyani ushlaymiz
                        let evs = ui.ctx().input(|i| i.events.clone());
                        for e in evs {
                            if let egui::Event::Key { key, pressed: true, modifiers, .. } = e {
                                if key == egui::Key::Escape {
                                    self.capturing = false;
                                    self.register_hotkey();
                                    break;
                                }
                                if let Some(code) = key_code(key) {
                                    if !(modifiers.ctrl || modifiers.alt || modifiers.shift) {
                                        self.hotkey_err = Some(tr("s_hotkey_need_mod").into());
                                        continue;
                                    }
                                    let mut parts = Vec::new();
                                    if modifiers.ctrl {
                                        parts.push("control".to_string());
                                    }
                                    if modifiers.alt {
                                        parts.push("alt".to_string());
                                    }
                                    if modifiers.shift {
                                        parts.push("shift".to_string());
                                    }
                                    parts.push(code);
                                    new_hotkey = Some(parts.join("+"));
                                    break;
                                }
                            }
                        }
                        if ghost(ui, p, tr("cancel"), p.sub).clicked() {
                            self.capturing = false;
                            self.register_hotkey();
                        }
                    } else {
                        egui::Frame::new().fill(p.soft).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(10, 5)).show(ui, |ui| {
                            ui.label(RichText::new(hotkey_display(&self.s.hotkey)).font(bold(14.0)).color(p.accent));
                        });
                        if secondary(ui, p, tr("s_change")).clicked() {
                            self.capturing = true;
                            self.hotkey_err = None;
                            if let (Some(m), Some(h)) = (&self.hk_mgr, self.hotkey.take()) {
                                let _ = m.unregister(h);
                            }
                        }
                    }
                });
                ui.end_row();
                if let Some(e) = &self.hotkey_err {
                    ui.label("");
                    ui.label(RichText::new(e).color(p.danger));
                    ui.end_row();
                }
                ui.label(tr("s_mode"));
                ui.vertical(|ui| {
                    changed |= ui.radio_value(&mut self.s.hotkey_mode, HotkeyMode::Toggle, tr("mode_toggle")).changed();
                    changed |= ui.radio_value(&mut self.s.hotkey_mode, HotkeyMode::Hold, tr("mode_hold")).changed();
                });
                ui.end_row();
                ui.label(tr("s_mic"));
                ui.horizontal(|ui| {
                    let cur = if self.s.mic.is_empty() { tr("s_mic_default").to_string() } else { self.s.mic.clone() };
                    egui::ComboBox::from_id_salt("mic").selected_text(cur).width(320.0).show_ui(ui, |ui| {
                        changed |= ui.selectable_value(&mut self.s.mic, String::new(), tr("s_mic_default")).changed();
                        for m in self.mics.clone() {
                            changed |= ui.selectable_value(&mut self.s.mic, m.clone(), m).changed();
                        }
                    });
                    if ghost(ui, p, "⟳", p.sub).clicked() {
                        self.mics = crate::audio::input_device_names();
                    }
                });
                ui.end_row();
                ui.label(tr("s_insert"));
                ui.vertical(|ui| {
                    changed |= ui.radio_value(&mut self.s.insert_mode, platform::InsertMode::Paste, tr("ins_paste")).changed();
                    changed |= ui.radio_value(&mut self.s.insert_mode, platform::InsertMode::Type, tr("ins_type")).changed();
                    if self.s.insert_mode == platform::InsertMode::Paste {
                        changed |= ui.checkbox(&mut self.s.restore_clipboard, tr("s_restore_cb")).changed();
                    }
                });
                ui.end_row();
            });
        });
        if let Some(h) = new_hotkey {
            self.capturing = false;
            self.s.hotkey = h;
            self.register_hotkey();
            changed = true;
        }
        ui.add_space(12.0);
        // tanish
        card(ui, p, |ui| {
            section_title(ui, tr("s_recog"));
            egui::Grid::new("g3").num_columns(2).spacing(Vec2::new(24.0, 12.0)).show(ui, |ui| {
                ui.label(tr("script"));
                ui.horizontal(|ui| {
                    changed |= ui.radio_value(&mut self.s.script, Script::Latin, tr("latin")).changed();
                    changed |= ui.radio_value(&mut self.s.script, Script::Cyrillic, tr("cyrillic")).changed();
                    changed |= ui.radio_value(&mut self.s.script, Script::Mixed, tr("mixed")).changed();
                });
                ui.end_row();
                ui.label(tr("s_apos"));
                ui.horizontal(|ui| {
                    changed |= ui.radio_value(&mut self.s.apostrophe, Apostrophe::Ascii, tr("apos_ascii")).changed();
                    changed |= ui.radio_value(&mut self.s.apostrophe, Apostrophe::Turned, tr("apos_turned")).changed();
                });
                ui.end_row();
                ui.label(tr("s_dict_words"));
                ui.vertical(|ui| {
                    ui.label(RichText::new(tr("s_dict_words_hint")).color(p.sub).font(FontId::proportional(12.5)));
                    changed |= ui.add(egui::TextEdit::multiline(&mut self.s.hotwords).desired_rows(4).desired_width(360.0)).changed();
                });
                ui.end_row();
                ui.label(tr("s_threads"));
                ui.horizontal(|ui| {
                    let max = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
                    let txt = if self.s.threads == 0 { format!("{} ({})", tr("auto"), self.s.thread_count()) } else { self.s.threads.to_string() };
                    egui::ComboBox::from_id_salt("thr").selected_text(txt).show_ui(ui, |ui| {
                        changed |= ui.selectable_value(&mut self.s.threads, 0, tr("auto")).changed();
                        for n in 1..=max.min(16) {
                            changed |= ui.selectable_value(&mut self.s.threads, n, n.to_string()).changed();
                        }
                    });
                });
                ui.end_row();
            });
        });
        ui.add_space(12.0);
        // ElevenLabs
        card(ui, p, |ui| {
            section_title(ui, tr("s_eleven"));
            ui.label(RichText::new(tr("s_eleven_hint")).color(p.sub).font(FontId::proportional(12.5)));
            ui.add_space(6.0);
            egui::Grid::new("g4").num_columns(2).spacing(Vec2::new(24.0, 12.0)).show(ui, |ui| {
                ui.label(tr("s_key"));
                changed |= ui.add(egui::TextEdit::singleline(&mut self.s.eleven_key).password(true).desired_width(360.0)).changed();
                ui.end_row();
                ui.label(tr("s_model"));
                egui::ComboBox::from_id_salt("elm").selected_text(self.s.eleven_model.clone()).show_ui(ui, |ui| {
                    for m in ["scribe_v2", "scribe_v3"] {
                        changed |= ui.selectable_value(&mut self.s.eleven_model, m.to_string(), m).changed();
                    }
                });
                ui.end_row();
            });
        });
        ui.add_space(12.0);
        // havolalar
        card(ui, p, |ui| {
            section_title(ui, tr("s_links"));
            ui.label(RichText::new(tr("s_cookies_hint")).color(p.sub).font(FontId::proportional(12.5)));
            ui.add_space(6.0);
            egui::Grid::new("g5").num_columns(2).spacing(Vec2::new(24.0, 12.0)).show(ui, |ui| {
                ui.label(tr("s_cookies"));
                let cur = if self.s.cookies_browser.is_empty() { tr("none").to_string() } else { self.s.cookies_browser.clone() };
                egui::ComboBox::from_id_salt("ck").selected_text(cur).show_ui(ui, |ui| {
                    changed |= ui.selectable_value(&mut self.s.cookies_browser, String::new(), tr("none")).changed();
                    for b in ["chrome", "edge", "firefox", "brave", "opera", "vivaldi"] {
                        changed |= ui.selectable_value(&mut self.s.cookies_browser, b.to_string(), b).changed();
                    }
                });
                ui.end_row();
                ui.label(tr("s_cookies_file"));
                ui.horizontal(|ui| {
                    changed |= ui.add(egui::TextEdit::singleline(&mut self.s.cookies_file).desired_width(280.0)).changed();
                    if secondary(ui, p, tr("browse")).clicked() {
                        if let Some(f) = rfd::FileDialog::new().add_filter("cookies.txt", &["txt"]).pick_file() {
                            self.s.cookies_file = f.display().to_string();
                            changed = true;
                        }
                    }
                });
                ui.end_row();
                ui.label("");
                if secondary(ui, p, tr("s_update_ytdlp")).clicked() {
                    match tools::find("yt-dlp") {
                        Some(y) => {
                            let r = tools::update_ytdlp(&y);
                            match r {
                                Ok(s) => self.toast(s, None, false),
                                Err(e) => self.toast(e, None, true),
                            }
                        }
                        None => self.toast(format!("yt-dlp: {}", tr("not_installed")), None, true),
                    }
                }
                ui.end_row();
            });
        });
        ui.add_space(12.0);
        // komponentlar
        card(ui, p, |ui| {
            section_title(ui, tr("s_components"));
            ui.label(RichText::new(tr("s_comp_hint")).color(p.sub).font(FontId::proportional(12.5)));
            ui.add_space(6.0);
            egui::Grid::new("g6").num_columns(2).spacing(Vec2::new(24.0, 10.0)).show(ui, |ui| {
                self.component_row(ui, "ffmpeg", "FFmpeg (audio)");
                self.component_row(ui, "yt-dlp", "yt-dlp (Instagram, YouTube, TikTok…)");
                self.component_row(ui, "deno", "Deno (YouTube)");
                self.component_row(ui, "speaker model", "CAM++ (spikerlar)");
            });
        });
        ui.add_space(12.0);
        card(ui, p, |ui| {
            section_title(ui, tr("s_about"));
            ui.label(RichText::new(format!("OvozMatn v{}", env!("CARGO_PKG_VERSION"))).font(bold(14.0)));
            ui.label(RichText::new(tr("about_text")).color(p.sub));
            ui.horizontal(|ui| {
                if secondary(ui, p, &format!("📁 {}", tr("s_data"))).clicked() {
                    platform::open_path(&tools::data_dir());
                }
            });
        });
        ui.add_space(20.0);
        if theme_changed {
            apply_style(ui.ctx(), self.s.theme);
            changed = true;
        }
        if autostart_changed {
            if let Err(e) = platform::set_autostart(self.s.autostart) {
                self.toast(e, None, true);
            }
            changed = true;
        }
        if changed {
            self.save_settings();
        }
    }
}

fn key_code(k: egui::Key) -> Option<String> {
    let n = k.name();
    if n.len() == 1 && n.chars().all(|c| c.is_ascii_alphabetic()) {
        return Some(format!("Key{}", n.to_uppercase()));
    }
    if n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()) {
        return Some(format!("Digit{n}"));
    }
    if let Some(d) = n.strip_prefix("Num") {
        if d.len() == 1 {
            return Some(format!("Digit{d}"));
        }
    }
    if n.starts_with('F') && n[1..].parse::<u8>().is_ok() {
        return Some(n.to_string());
    }
    match k {
        egui::Key::Space => Some("Space".into()),
        _ => None,
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_events(ctx);
        // yopish tugmasi: tepsiga yashiramiz
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            if self.s.close_to_tray && cfg!(windows) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                self.hidden = true;
                self.flush_editor();
            } else {
                self.flush_editor();
            }
        }
        if self.hidden && self.dict.phase() != Phase::Idle {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        }
        if self.history_dirty.swap(false, std::sync::atomic::Ordering::Relaxed) {
            self.history = history::list();
        }
        if let Some(e) = &self.editor {
            if e.dirty && e.last_change.elapsed() > Duration::from_millis(1500) {
                self.flush_editor();
            } else if e.dirty {
                ctx.request_repaint_after(Duration::from_millis(1600));
            }
        }
        if let Some(id) = self.open_after.take() {
            self.open_transcript(&id);
        }
        let _ = self.last_repaint_logic;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let p = self.p();
        // tashlangan fayllar
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !dropped.is_empty() {
            self.add_files(dropped);
        }
        self.sidebar(ui);
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.bg).inner_margin(Margin::symmetric(32, 24))).show(ui, |ui| {
            if self.page == Page::Editor {
                self.page_editor(ui);
            } else {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let w = ui.available_width().min(980.0);
                    ui.set_max_width(w);
                    match self.page {
                        Page::New => self.page_new(ui),
                        Page::Queue => self.page_queue(ui),
                        Page::History => self.page_history(ui),
                        Page::Dictation => self.page_dictation(ui),
                        Page::Settings => self.page_settings(ui),
                        Page::Editor => {}
                    }
                });
            }
        });
        // birinchi ishga tushirish
        if !self.s.first_run_done {
            let mut close = false;
            egui::Window::new(tr("first_title")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(&ctx, |ui| {
                ui.set_max_width(380.0);
                ui.label(tr("first_text"));
                ui.add_space(8.0);
                if primary(ui, p, tr("ok")).clicked() {
                    close = true;
                }
            });
            if close {
                self.s.first_run_done = true;
                self.save_settings();
            }
        }
        // xabar
        if let Some(t) = &self.toast {
            let age = t.at.elapsed().as_secs_f32();
            let life = if t.path.is_some() { 8.0 } else { 3.5 };
            if age > life {
                self.toast = None;
            } else {
                let mut reveal = None;
                let (text, path, error) = (t.text.clone(), t.path.clone(), t.error);
                egui::Area::new(egui::Id::unique("toast")).anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -24.0)).show(&ctx, |ui| {
                    egui::Frame::new()
                        .fill(if error { p.danger } else { Color32::from_rgb(0x1F, 0x2A, 0x36) })
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(16, 10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&text).color(Color32::WHITE));
                                if let Some(pp) = &path {
                                    if ui.add(egui::Button::new(RichText::new(tr("show_folder")).color(Color32::from_rgb(0x8C, 0xC4, 0xFF))).frame(false)).clicked() {
                                        reveal = Some(pp.clone());
                                    }
                                }
                            });
                        });
                });
                if let Some(pp) = reveal {
                    platform::reveal(&pp);
                    self.toast = None;
                }
                ctx.request_repaint_after(Duration::from_millis(300));
            }
        }
        // diktovka oynachasi
        self.overlay(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.flush_editor();
        self.save_settings();
    }
}
