<p align="center"><img src="docs/assets/logo.png" width="96" alt="OvozMatn"></p>

<h1 align="center">OvozMatn</h1>
<p align="center"><b>Gapiring. Matn tayyor.</b><br>O'zbekcha nutqni internetsiz, bepul matnga aylantiruvchi ochiq manbali dastur — Windows, macOS va Linux uchun.</p>

<p align="center">
  <a href="../../releases/latest"><b>⬇ Yuklab olish</b></a> ·
  <a href="https://shahzodturdiboyev98-stack.github.io/ovozmatn/">Sayt</a> ·
  <a href="#yigish">Yig'ish</a>
</p>

<p align="center"><a href="docs/assets/ovozmatn-16x9.mp4"><img src="docs/assets/explainer-poster.jpg" alt="OvozMatn — 47 soniyalik video" width="900"></a></p>

<p align="center"><img src="docs/assets/editor_dark.webp" alt="OvozMatn — transkript oynasi" width="900"></p>

## Imkoniyatlar

- **Diktovka**: istalgan dasturda `Ctrl + Alt + D` → gapiring → matn jonli ko'rinadi va kursor turgan joyga yoziladi.
- **Fayllar**: MP3, MP4, MOV, WAV, M4A, OGG, OPUS, WEBM, MKV va boshqalar.
- **Havolalar**: Instagram, YouTube, TikTok, X, LinkedIn, Facebook va yt-dlp qo'llaydigan boshqa saytlar.
- **Eksport**: TXT, SRT (Premiere Pro), VTT, DOCX, PDF, JSON, HTML, Markdown.
- Spikerlarni ajratish (internetsiz, CAM++), tarix, tahrirlash, navbat, shaxsiy lug'at, ixtiyoriy ElevenLabs Scribe.
- **Premiere Pro va After Effects plagini**: timeline yoki kompozitsiyadagi gapni subtitrga aylantiradi, karaoke effekti bilan ([batafsil](adobe/README.md)).
- Interfeys: o'zbekcha / ruscha / inglizcha, yorug' va qorong'i mavzu.

## Yuklab olish

| Tizim | Fayl | Izoh |
|---|---|---|
| Windows 10/11 | `OvozMatn-Setup-x.y.z.exe` yoki portativ `.zip` | FFmpeg va yt-dlp ichida. SmartScreen chiqsa: *More info → Run anyway* |
| macOS 11+ (Apple Silicon + Intel) | `OvozMatn-x.y.z-macos-universal.dmg` | FFmpeg ichida. Birinchi ochishda: *System Settings → Privacy & Security → Open Anyway* |
| Linux x86_64 | `ovozmatn_x.y.z_amd64.deb`, `.tar.gz` | `.deb` ffmpeg'ni o'zi o'rnatadi; .tar.gz uchun `sudo apt install ffmpeg` |
| Premiere Pro, After Effects (Windows) | `OvozMatn-Adobe-Plugin-x.y.z.exe` | O'rnatgach: *Window → Extensions → OvozMatn* |

Hammasi [Releases](../../releases/latest) sahifasida.

## Qanday ishlaydi

| Qism | Nima ishlatiladi |
|---|---|
| Nutqni tanish | [tinyasr](https://github.com/dkaraush/tinyasr) — Telegram'ning ochiq modeli (`uz.tzf`, kotib.ai bilan o'qitilgan), Silero VAD, tinypar (xatboshilar) |
| Spikerlar | 3D-Speaker CAM++ (ONNX, [tract](https://github.com/sonos/tract) orqali) + agglomerativ klasterlash |
| Audio | FFmpeg |
| Havolalar | yt-dlp (+ YouTube uchun Deno) |
| Interfeys | egui / eframe |
| Matn yozish (diktovka) | Windows: WinAPI · macOS/Linux: [enigo](https://github.com/enigo-rs/enigo) |

O'zbekcha model FLEURS'da ~10% WER (tayyor yozuv) / ~13% (jonli) natija beradi; 2.5 daqiqalik yozuv oddiy 2 yadroli protsessorda ~5 soniyada matnga aylanadi.

## Yig'ish

```bash
# Linux (Ubuntu/Debian)
sudo apt install libgtk-3-dev libasound2-dev libxdo-dev libxkbcommon-dev libx11-dev ffmpeg
cargo build --release

# macOS
brew install ffmpeg
cargo build --release

# Windows (yoki Linux'dan: rustup target add x86_64-pc-windows-gnu)
cargo build --release
```

`v*` teg qo'yilganda [GitHub Actions](.github/workflows/release.yml) uchala tizim uchun o'rnatuvchilarni yig'ib, Release'ga joylaydi. Sayt `docs/` papkasida va [GitHub Pages](.github/workflows/pages.yml) orqali chiqadi.

Buyruq qatori: `ovozmatn --cli fayl_yoki_havola --out papka [--speakers 0] [--script latin|cyrillic|mixed]`

### macOS va Linux'da diktovka

- **macOS**: *System Settings → Privacy & Security* bo'limida OvozMatn'ga **Microphone** va **Accessibility** ruxsatlarini bering (matnni boshqa dasturga yozish uchun).
- **Linux**: diktovka matnini yozish X11'da ishlaydi. Wayland'da ishlamasligi mumkin.

## Litsenziya

GPL-3.0-or-later (tinyasr GPL bo'lgani uchun). Boshqa komponentlar: [`installer/THIRD-PARTY.txt`](installer/THIRD-PARTY.txt).
