OvozMatn — o'zbekcha ovozdan matn
=================================

Nima qiladi
-----------
1. Diktovka. Istalgan dasturda (Telegram, Word, brauzer...) Ctrl + Alt + D ni bosing va gapiring.
   Ekran pastida matn Telegramdagidek jonli chiqadi. Yana Ctrl + Alt + D bossangiz, matn kursor
   turgan joyga yoziladi. Esc — bekor qilish. Tugmani Sozlamalarda o'zgartirish mumkin.
2. Fayllar. MP3, MP4, MOV, WAV, M4A, OGG, OPUS va boshqa audio/video fayllarni oynaga tashlang.
3. Havolalar. Instagram, YouTube, TikTok, X (Twitter), LinkedIn, Facebook va boshqa saytlardagi
   video havolasini qo'ying — dastur audiosini yuklab, matnga aylantiradi.
4. Eksport: TXT, SRT (Premiere Pro uchun), VTT, DOCX (Word), PDF, JSON, HTML, Markdown.
5. Spikerlarni ajratish, transkriptlar tarixi, matnni tahrirlash, bir nechta faylni navbat bilan ishlash.
6. Interfeys: o'zbekcha, ruscha, inglizcha. Yorug' va qorong'i mavzu.

Internet kerakmi?
-----------------
Yo'q. Nutqni tanish butunlay kompyuteringizda, internetsiz ishlaydi (Telegram'ning ochiq
tinyasr modeli). Internet faqat havolalardan video yuklashda, YouTube uchun Deno komponentini
va spikerlarni ajratish modelini (bir marta, ~29 MB) yuklab olishda kerak bo'ladi.
Ixtiyoriy: Sozlamalarda ElevenLabs API kalitini kiritsangiz, fayllarni ElevenLabs Scribe orqali
ham o'tkazish mumkin (bu sizning ElevenLabs kreditingizdan yechiladi).

Maslahatlar
-----------
- Instagram ba'zan videoni faqat tizimga kirgan foydalanuvchiga beradi. Shunda Sozlamalar →
  Havolalar → "Brauzer cookie'lari" bo'limida Instagram'ga kirgan brauzeringizni tanlang
  (Chrome ishlamasa Firefox yoki cookies.txt faylini sinab ko'ring).
- Sayt o'zgarib, havola ishlamay qolsa: Sozlamalar → "yt-dlp ni yangilash".
- Ismlar, brendlar, atamalar noto'g'ri yozilsa: Sozlamalar → "Shaxsiy lug'at"ga qo'shing.
- Biror dasturga matn qo'yilmasa: Sozlamalar → "Harflab yozish" usulini tanlang.
- Oynani yopsangiz, dastur soat yonidagi (tray) belgida ishlashda davom etadi.
  To'liq chiqish: tray belgisini o'ng tugma bilan bosing → "Chiqish".

Ma'lumotlar qayerda
-------------------
Sozlamalar va tarix: %APPDATA%\OvozMatn
Komponentlar: %LOCALAPPDATA%\OvozMatn\bin

Buyruq qatori (ixtiyoriy)
-------------------------
OvozMatn.exe --cli fayl.mp4 --out papka [--speakers 0] [--script latin|cyrillic|mixed]
  Barcha formatlarda eksport qiladi. --speakers 0 — spikerlarni avtomatik ajratish.

Litsenziya
----------
OvozMatn ochiq manbali dastur, GPL-3.0-or-later litsenziyasi ostida (LICENSE.txt).
Tarkibidagi boshqa loyihalar va ularning litsenziyalari: THIRD-PARTY.txt
