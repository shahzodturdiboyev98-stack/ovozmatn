#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! OvozMatn — o'zbekcha ovozni matnga aylantiruvchi dastur.

mod app;
mod asr;
mod audio;
mod cli;
mod diar;
mod dictation;
mod eleven;
mod export;
mod history;
mod i18n;
mod jobs;
mod platform;
mod settings;
mod tools;
mod transcript;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("--cli") {
        #[cfg(windows)]
        unsafe {
            // GUI ilova bo'lgani uchun konsolga ulanamiz
            windows_sys::Win32::System::Console::AttachConsole(u32::MAX);
        }
        std::process::exit(cli::run(&args[2..]));
    }
    if !platform::single_instance() {
        return;
    }
    let hidden = args.iter().any(|a| a == "--hidden");
    let files: Vec<std::path::PathBuf> = args.iter().skip(1).filter(|a| !a.starts_with("--")).map(std::path::PathBuf::from).collect();
    let size = std::env::var("OVOZMATN_SIZE").ok().and_then(|v| {
        let (w, h) = v.split_once('x')?;
        Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?])
    });
    let opts = eframe::NativeOptions {
        persist_window: size.is_none(),
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("OvozMatn")
            .with_app_id("OvozMatn")
            .with_inner_size(size.unwrap_or([1180.0, 800.0]))
            .with_min_inner_size([920.0, 620.0])
            .with_icon(app::load_icon())
            .with_drag_and_drop(true)
            .with_visible(!hidden),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native("OvozMatn", opts, Box::new(move |cc| Ok(Box::new(app::App::new(cc, hidden, files))))) {
        eprintln!("{e}");
    }
}
