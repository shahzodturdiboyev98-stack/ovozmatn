# OvozMatn — Premiere Pro va After Effects plagini

Bitta CEP panel ikkala dasturda ishlaydi: **Window > Extensions > OvozMatn**. Nutq shu kompyuterda, internetsiz taniladi.

- **Premiere Pro**: tanlangan treklar (yoki In–Out oralig'i) matnga aylanadi va timeline'ga subtitr treki bo'lib tushadi.
- **After Effects**: tanlangan layerlar matnga aylanadi va matn layerlari bo'lib tushadi. Kompozitsiyada tayyor matn layeri belgilangan bo'lsa, shrift, rang, joy va animatsiya undan olinadi.
- **Karaoke**: so'zlar aytilganda yonadi (xiradan 100% ga), faol so'z rang va o'lcham bilan ajraladi. After Effects'da matn animatorlari, Premiere'da tahrirlanadigan grafika shabloni (`panel/mogrt`, manbasi `mogrt/build.jsx`, Premiere 2026+).
- Qatorlar soni (1–3), bir qatordagi so'z yoki harf limiti, saqlanadigan stillar, matnni panelda tuzatish, SRT saqlash.

## Yig'ish

`engine/` — oynasiz dvigatel (WAV/AIFF → vaqtli so'zlar), `panel/` — CEP panel, `installer.nsi` — Windows o'rnatgichi.
To'liq tartib: [`release.yml`](../.github/workflows/release.yml), `adobe` bo'limi. Panel `%APPDATA%\Adobe\CEP\extensions\uz.ovozmatn.premiere` ga o'rnatiladi.
