//! Tizimga xos ishlar: faol oyna, matnni joylash (Ctrl/Cmd+V yoki harflab yozish), avtoyuklash, bitta nusxa.
//! Windows: WinAPI. Linux va macOS: enigo (klaviatura), lock-fayl (bitta nusxa).
#![allow(dead_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum InsertMode {
    #[default]
    Paste,
    Type,
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    pub fn foreground() -> isize {
        unsafe { GetForegroundWindow() as isize }
    }

    pub fn activate(h: isize) {
        if h == 0 {
            return;
        }
        unsafe {
            let hwnd = h as _;
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
    }

    fn key(vk: u16, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 },
            },
        }
    }

    fn uni(c: u16, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: c,
                    dwFlags: KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send(v: &[INPUT]) {
        unsafe {
            SendInput(v.len() as u32, v.as_ptr(), std::mem::size_of::<INPUT>() as i32);
        }
    }

    /// Foydalanuvchi hali bosib turgan Ctrl/Alt/Shift/Win tugmalarini qo'yib yuboradi (hotkey'dan keyin).
    pub fn release_modifiers() {
        let mut v = Vec::new();
        for vk in [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN] {
            if unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0 {
                v.push(key(vk, true));
            }
        }
        if !v.is_empty() {
            send(&v);
        }
    }

    pub fn ctrl_v() {
        send(&[key(VK_CONTROL, false), key(b'V' as u16, false), key(b'V' as u16, true), key(VK_CONTROL, true)]);
    }

    pub fn type_text(s: &str) {
        for ch in s.chars() {
            if ch == '\n' {
                send(&[key(VK_SHIFT, false), key(VK_RETURN, false), key(VK_RETURN, true), key(VK_SHIFT, true)]);
                continue;
            }
            let mut b = [0u16; 2];
            let mut v = Vec::new();
            for &u in ch.encode_utf16(&mut b).iter() {
                v.push(uni(u, false));
                v.push(uni(u, true));
            }
            send(&v);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    pub fn set_autostart(on: bool) -> Result<(), String> {
        use winreg::RegKey;
        use winreg::enums::*;
        let hk = RegKey::predef(HKEY_CURRENT_USER);
        let (run, _) = hk.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run").map_err(|e| e.to_string())?;
        if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            run.set_value("OvozMatn", &format!("\"{}\" --hidden", exe.display())).map_err(|e| e.to_string())
        } else {
            let _ = run.delete_value("OvozMatn");
            Ok(())
        }
    }

    /// true: birinchi nusxa. Aks holda mavjud oynani oldinga chiqaradi.
    pub fn single_instance() -> bool {
        use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
        use windows_sys::Win32::System::Threading::CreateMutexW;
        let name: Vec<u16> = "Local\\OvozMatnSingleInstance\0".encode_utf16().collect();
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if !h.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
                let title: Vec<u16> = "OvozMatn\0".encode_utf16().collect();
                let w = FindWindowW(std::ptr::null(), title.as_ptr());
                if !w.is_null() {
                    ShowWindow(w, SW_SHOW);
                    ShowWindow(w, SW_RESTORE);
                    SetForegroundWindow(w);
                }
                return false;
            }
        }
        true
    }
}

#[cfg(windows)]
pub use win::{foreground, set_autostart, single_instance};

#[cfg(not(windows))]
mod unix {
    use enigo::{Direction, Enigo, Key, Keyboard, Settings};

    pub fn foreground() -> isize {
        0
    }

    fn enigo() -> Result<Enigo, String> {
        Enigo::new(&Settings::default()).map_err(|e| {
            if cfg!(target_os = "macos") {
                format!("{e} — System Settings → Privacy & Security → Accessibility: OvozMatn'ga ruxsat bering")
            } else {
                e.to_string()
            }
        })
    }

    pub fn release_modifiers(e: &mut Enigo) {
        for k in [Key::Control, Key::Alt, Key::Shift, Key::Meta] {
            let _ = e.key(k, Direction::Release);
        }
    }

    pub fn paste() -> Result<(), String> {
        let mut e = enigo()?;
        release_modifiers(&mut e);
        let m = if cfg!(target_os = "macos") { Key::Meta } else { Key::Control };
        e.key(m, Direction::Press).map_err(|x| x.to_string())?;
        // macOS: 9 = kVK_ANSI_V. Harf bo'yicha qidirish asosiy oqimdan tashqarida dasturni yopib qo'yadi
        // va kirill tartibida V ni topolmaydi, shuning uchun tugma kodi to'g'ridan-to'g'ri beriladi.
        #[cfg(target_os = "macos")]
        let v = Key::Other(9);
        #[cfg(not(target_os = "macos"))]
        let v = Key::Unicode('v');
        let r = e.key(v, Direction::Click).map_err(|x| x.to_string());
        let _ = e.key(m, Direction::Release);
        r
    }

    pub fn type_text(s: &str) -> Result<(), String> {
        let mut e = enigo()?;
        release_modifiers(&mut e);
        e.text(s).map_err(|x| x.to_string())
    }

    pub fn set_autostart(on: bool) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        #[cfg(target_os = "macos")]
        {
            let dir = dirs::home_dir().ok_or("home")?.join("Library/LaunchAgents");
            let f = dir.join("uz.ovozmatn.app.plist");
            if !on {
                let _ = std::fs::remove_file(f);
                return Ok(());
            }
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let plist = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict><key>Label</key><string>uz.ovozmatn.app</string><key>ProgramArguments</key><array><string>{}</string><string>--hidden</string></array><key>RunAtLoad</key><true/></dict></plist>\n",
                exe.display()
            );
            std::fs::write(f, plist).map_err(|e| e.to_string())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let dir = dirs::config_dir().ok_or("config")?.join("autostart");
            let f = dir.join("ovozmatn.desktop");
            if !on {
                let _ = std::fs::remove_file(f);
                return Ok(());
            }
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            // AppImage ichidan ishlasa, asl AppImage yo'lini yozamiz
            let path = std::env::var("APPIMAGE").unwrap_or_else(|_| exe.display().to_string());
            let desk = format!("[Desktop Entry]\nType=Application\nName=OvozMatn\nExec=\"{path}\" --hidden\nIcon=ovozmatn\nX-GNOME-Autostart-enabled=true\n");
            std::fs::write(f, desk).map_err(|e| e.to_string())
        }
    }

    /// true: birinchi nusxa. Lock-fayl dastur yopilguncha ushlab turiladi.
    pub fn single_instance() -> bool {
        let p = crate::tools::data_dir().join("ovozmatn.lock");
        let Ok(f) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&p) else { return true };
        match f.try_lock() {
            Ok(()) => {
                Box::leak(Box::new(f));
                true
            }
            Err(std::fs::TryLockError::WouldBlock) => false,
            Err(_) => true,
        }
    }
}

#[cfg(not(windows))]
pub use unix::{foreground, set_autostart, single_instance};

/// Matnni ilgari faol bo'lgan oynaga joylaydi.
pub fn insert_text(target: isize, text: &str, mode: InsertMode, restore_clipboard: bool) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        win::activate(target);
        std::thread::sleep(std::time::Duration::from_millis(60));
        win::release_modifiers();
        match mode {
            InsertMode::Type => {
                win::type_text(text);
                Ok(())
            }
            InsertMode::Paste => {
                let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
                let old = if restore_clipboard { cb.get_text().ok() } else { None };
                cb.set_text(text.to_string()).map_err(|e| e.to_string())?;
                std::thread::sleep(std::time::Duration::from_millis(40));
                win::ctrl_v();
                if let Some(o) = old {
                    // joylash tugashini kutib, eski buferni qaytaramiz
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    let _ = cb.set_text(o);
                }
                Ok(())
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        match mode {
            InsertMode::Type => unix::type_text(text),
            InsertMode::Paste => {
                let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
                let old = if restore_clipboard { cb.get_text().ok() } else { None };
                cb.set_text(text.to_string()).map_err(|e| e.to_string())?;
                std::thread::sleep(std::time::Duration::from_millis(60));
                unix::paste()?;
                if let Some(o) = old {
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    let _ = cb.set_text(o);
                }
                Ok(())
            }
        }
    }
}

/// Bitta umumiy bufer: Linux'da matn uni qo'ygan obyekt yashagunicha turadi.
fn with_clipboard<R>(f: impl FnOnce(&mut arboard::Clipboard) -> Option<R>) -> Option<R> {
    static CB: std::sync::Mutex<Option<arboard::Clipboard>> = std::sync::Mutex::new(None);
    let mut g = CB.lock().ok()?;
    if g.is_none() {
        *g = arboard::Clipboard::new().ok();
    }
    f(g.as_mut()?)
}

pub fn copy(text: &str) {
    with_clipboard(|cb| cb.set_text(text.to_string()).ok());
}

pub fn paste() -> Option<String> {
    with_clipboard(|cb| cb.get_text().ok()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

pub fn open_path(p: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer").arg(p).creation_flags(0x0800_0000).spawn();
    }
    #[cfg(not(windows))]
    {
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let _ = std::process::Command::new(opener).arg(p).spawn();
    }
}

pub fn reveal(p: &std::path::Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(format!("/select,{}", p.display())).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg("-R").arg(p).spawn();
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        if let Some(d) = p.parent() {
            let _ = std::process::Command::new("xdg-open").arg(d).spawn();
        }
    }
}
