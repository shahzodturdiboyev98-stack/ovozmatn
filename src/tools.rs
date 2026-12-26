//! Tashqi vositalar: ffmpeg, yt-dlp va deno (YouTube uchun). Birinchi kerak bo'lganda yuklab olinadi.
use crate::audio::hide_console;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn data_dir() -> PathBuf {
    let d = dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("OvozMatn");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn bin_dir() -> PathBuf {
    let d = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("OvozMatn").join("bin");
    let _ = std::fs::create_dir_all(&d);
    d
}
pub fn temp_dir() -> PathBuf {
    let d = std::env::temp_dir().join("OvozMatn");
    let _ = std::fs::create_dir_all(&d);
    d
}

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

fn on_path(name: &str) -> Option<PathBuf> {
    let p = std::env::var_os("PATH").unwrap_or_default();
    // macOS'da Finder'dan ochilgan dasturlar Homebrew yo'llarini ko'rmaydi
    let extra = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/snap/bin"].map(PathBuf::from);
    for dir in std::env::split_paths(&p).chain(extra.into_iter().filter(|_| !cfg!(windows))) {
        let f = dir.join(format!("{name}{EXE}"));
        if f.is_file() {
            return Some(f);
        }
    }
    None
}

/// Dastur yonidagi, keyin bin papkadagi, keyin PATH dagi vositani topadi.
pub fn find(name: &str) -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for sub in ["", "bin"] {
                let f = dir.join(sub).join(format!("{name}{EXE}"));
                if f.is_file() {
                    return Some(f);
                }
            }
        }
    }
    let f = bin_dir().join(format!("{name}{EXE}"));
    if f.is_file() {
        return Some(f);
    }
    on_path(name)
}

pub struct Tool {
    pub name: &'static str,
    pub url: &'static str,
    /// zip ichidagi fayl nomi (None: to'g'ridan-to'g'ri exe)
    pub in_zip: Option<&'static str>,
}

pub const FFMPEG: Tool = Tool {
    name: "ffmpeg",
    // Linux'da ffmpeg tizim paket menejeridan o'rnatiladi (apt / dnf), macOS'da .app ichida birga keladi.
    url: if cfg!(windows) { "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-lgpl.zip" } else { "" },
    in_zip: Some(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" }),
};
pub const YTDLP: Tool = Tool {
    name: "yt-dlp",
    url: if cfg!(windows) {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos"
    } else if cfg!(target_arch = "aarch64") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux_aarch64"
    } else {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux"
    },
    in_zip: None,
};
pub const DENO: Tool = Tool {
    name: "deno",
    url: if cfg!(windows) {
        "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "https://github.com/denoland/deno/releases/latest/download/deno-aarch64-apple-darwin.zip"
    } else if cfg!(target_os = "macos") {
        "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-apple-darwin.zip"
    } else if cfg!(target_arch = "aarch64") {
        "https://github.com/denoland/deno/releases/latest/download/deno-aarch64-unknown-linux-gnu.zip"
    } else {
        "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip"
    },
    in_zip: Some(if cfg!(windows) { "deno.exe" } else { "deno" }),
};

/// Shu tizimda vositani dastur o'zi yuklab ola oladimi.
pub fn downloadable(tool: &Tool) -> bool {
    !tool.url.is_empty()
}

/// O'rnatish bo'yicha maslahat (yuklab bo'lmaydigan vositalar uchun).
pub fn install_hint(name: &str) -> &'static str {
    match (name, cfg!(target_os = "macos")) {
        ("ffmpeg", true) => "brew install ffmpeg",
        ("ffmpeg", false) => "sudo apt install ffmpeg",
        _ => "",
    }
}

/// Vositani yuklab oladi. `progress(olingan, jami)`.
pub fn install(tool: &Tool, mut progress: impl FnMut(u64, u64), cancel: &dyn Fn() -> bool) -> Result<PathBuf, String> {
    if !downloadable(tool) {
        return find(tool.name).ok_or_else(|| format!("{} not installed ({})", tool.name, install_hint(tool.name)));
    }
    let resp = ureq::get(tool.url).call().map_err(|e| format!("{}: {e}", tool.name))?;
    let total: u64 = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut body = resp.into_body();
    let mut rd = body.as_reader();
    let tmp = bin_dir().join(format!("{}.download", tool.name));
    let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 1 << 16];
    let mut got = 0u64;
    loop {
        if cancel() {
            drop(f);
            let _ = std::fs::remove_file(&tmp);
            return Err("cancelled".into());
        }
        let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        progress(got, total);
    }
    drop(f);
    let dest = bin_dir().join(format!("{}{EXE}", tool.name));
    match tool.in_zip {
        None => {
            let _ = std::fs::remove_file(&dest);
            std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
        }
        Some(inner) => {
            let zf = std::fs::File::open(&tmp).map_err(|e| e.to_string())?;
            let mut z = zip::ZipArchive::new(zf).map_err(|e| e.to_string())?;
            let mut found = false;
            for i in 0..z.len() {
                let mut e = z.by_index(i).map_err(|e| e.to_string())?;
                let nm = e.name().map_err(|e| e.to_string())?.replace('\\', "/");
                if nm.rsplit('/').next() == Some(inner) {
                    let mut o = std::fs::File::create(&dest).map_err(|e| e.to_string())?;
                    std::io::copy(&mut e, &mut o).map_err(|e| e.to_string())?;
                    found = true;
                    break;
                }
            }
            let _ = std::fs::remove_file(&tmp);
            if !found {
                return Err(format!("{inner} not found in archive"));
            }
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
    }
    Ok(dest)
}

pub fn is_url(s: &str) -> bool {
    let s = s.trim();
    s.starts_with("http://") || s.starts_with("https://") || s.starts_with("www.")
}

pub fn platform_name(url: &str) -> &'static str {
    let u = url.to_lowercase();
    for (k, v) in [
        ("instagram.", "Instagram"),
        ("youtu", "YouTube"),
        ("tiktok.", "TikTok"),
        ("x.com", "X"),
        ("twitter.", "X"),
        ("linkedin.", "LinkedIn"),
        ("facebook.", "Facebook"),
        ("fb.watch", "Facebook"),
        ("t.me", "Telegram"),
        ("vimeo.", "Vimeo"),
        ("threads.", "Threads"),
    ] {
        if u.contains(k) {
            return v;
        }
    }
    "Web"
}

pub struct Downloaded {
    pub path: PathBuf,
    pub title: String,
}

/// Havoladagi videoning audiosini yuklab oladi.
pub fn download_link(
    ytdlp: &Path,
    ffmpeg: &Path,
    deno: Option<&Path>,
    url: &str,
    cookies_browser: &str,
    cookies_file: &str,
    mut progress: impl FnMut(f32, &str),
    cancel: &dyn Fn() -> bool,
) -> Result<Downloaded, String> {
    let dir = temp_dir().join(crate::transcript::new_id());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(ytdlp);
    cmd.args(["--no-playlist", "--newline", "--progress", "--no-colors", "--no-part", "--restrict-filenames"])
        .args(["-f", "bestaudio/best", "-o"])
        .arg(dir.join("media.%(ext)s"))
        .args(["--print", "before_dl:TITLE:%(title)s", "--progress-template", "download:PROG:%(progress._percent_str)s"])
        .arg("--ffmpeg-location")
        .arg(ffmpeg);
    if let Some(d) = deno {
        cmd.arg("--js-runtimes").arg(format!("deno:{}", d.display()));
    }
    if !cookies_file.trim().is_empty() {
        cmd.arg("--cookies").arg(cookies_file.trim());
    } else if !cookies_browser.trim().is_empty() {
        cmd.arg("--cookies-from-browser").arg(cookies_browser.trim());
    }
    cmd.arg(url.trim()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    hide_console(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| format!("yt-dlp: {e}"))?;
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let err_buf = std::sync::Arc::new(parking_lot::Mutex::new(String::new()));
    let eb = err_buf.clone();
    std::thread::spawn(move || {
        for l in BufReader::new(err).lines().map_while(Result::ok) {
            let mut e = eb.lock();
            e.push_str(&l);
            e.push('\n');
        }
    });
    let mut title = String::new();
    for l in BufReader::new(out).lines().map_while(Result::ok) {
        if cancel() {
            let _ = child.kill();
            return Err("cancelled".into());
        }
        if let Some(t) = l.strip_prefix("TITLE:") {
            title = t.trim().to_string();
        } else if let Some(p) = l.strip_prefix("PROG:") {
            let v: f32 = p.trim().trim_end_matches('%').trim().parse().unwrap_or(0.0);
            progress(v / 100.0, &title);
        }
    }
    let st = child.wait().map_err(|e| e.to_string())?;
    std::thread::sleep(std::time::Duration::from_millis(50));
    let file = std::fs::read_dir(&dir)
        .ok()
        .and_then(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("media."))));
    match file {
        Some(path) if st.success() || path.metadata().map(|m| m.len() > 0).unwrap_or(false) => {
            if title.is_empty() {
                title = format!("{} video", platform_name(url));
            }
            Ok(Downloaded { path, title })
        }
        _ => {
            let e = err_buf.lock().clone();
            let msg: Vec<&str> = e.lines().filter(|l| l.contains("ERROR")).collect();
            let m = if msg.is_empty() { e.lines().rev().take(2).collect::<Vec<_>>().join(" ") } else { msg.join(" ") };
            Err(format!("yt-dlp: {}", m.trim()))
        }
    }
}

/// yt-dlp ni yangilash (saytlar o'zgarganda kerak bo'ladi).
pub fn update_ytdlp(ytdlp: &Path) -> Result<String, String> {
    let mut cmd = Command::new(ytdlp);
    cmd.arg("-U").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    hide_console(&mut cmd);
    let o = cmd.output().map_err(|e| e.to_string())?;
    let mut s = String::from_utf8_lossy(&o.stdout).to_string();
    s.push_str(&String::from_utf8_lossy(&o.stderr));
    Ok(s.lines().last().unwrap_or("").to_string())
}

#[allow(dead_code)]
pub fn read_all(mut r: impl Read) -> String {
    let mut s = String::new();
    let _ = r.read_to_string(&mut s);
    s
}
