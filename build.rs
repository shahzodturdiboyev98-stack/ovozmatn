fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "OvozMatn");
        res.set("FileDescription", "OvozMatn - o'zbekcha ovozdan matn");
        res.set("CompanyName", "OvozMatn (open source)");
        res.set("LegalCopyright", "GPL-3.0-or-later");
        if let Ok(t) = std::env::var("TARGET") {
            if t.ends_with("gnu") {
                res.set_toolkit_path("/usr/bin");
                res.set_windres_path("x86_64-w64-mingw32-windres");
                res.set_ar_path("x86_64-w64-mingw32-ar");
            }
        }
        res.compile().expect("resource");
    }
}
