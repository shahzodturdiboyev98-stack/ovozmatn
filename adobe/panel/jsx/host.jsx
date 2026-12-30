// OvozMatn — Premiere tomoni (ExtendScript, ES3). Har funksiya "OK:<json>" yoki "ERR:<kod>" qaytaradi.
var OVOZMATN = (function () {
  var TICKS = 254016000000;

  function q(s) {
    s = String(s);
    var o = '"';
    for (var i = 0; i < s.length; i++) {
      var c = s.charCodeAt(i), h;
      if (c === 34 || c === 92) o += "\\" + s.charAt(i);
      else if (c < 32 || c > 126) { h = c.toString(16); while (h.length < 4) h = "0" + h; o += "\\u" + h; }
      else o += s.charAt(i);
    }
    return o + '"';
  }
  function wrap(f) {
    return function () {
      try { return "OK:" + f.apply(null, arguments); }
      catch (e) { return "ERR:" + (e && e.message ? e.message : String(e)); }
    };
  }
  function seq() {
    var s = app.project ? app.project.activeSequence : null;
    if (!s) throw new Error("no_sequence");
    return s;
  }
  // in/out qo'yilmagan bo'lsa Premiere katta manfiy son qaytaradi
  function range(s) {
    var a = Number(s.getInPoint()), b = Number(s.getOutPoint()), end = Number(s.end) / TICKS;
    var hasIn = a >= 0, hasOut = b > 0;
    if (!hasIn) a = 0;
    if (!hasOut || b > end + 0.5) b = end;
    return { a: a, b: b, end: end, set: (hasIn || hasOut) && b > a && (a > 0.001 || b < end - 0.05) };
  }

  function info() {
    var s = seq(), r = range(s), t = [];
    for (var i = 0; i < s.audioTracks.numTracks; i++) {
      var k = s.audioTracks[i];
      t.push('{"n":' + q(k.name) + ',"clips":' + k.clips.numItems + ',"muted":' + (k.isMuted() ? "true" : "false") + "}");
    }
    return '{"id":' + q(s.sequenceID) + ',"name":' + q(s.name) + ',"end":' + r.end + ',"in":' + r.a + ',"out":' + r.b +
      ',"hasRange":' + (r.set ? "true" : "false") + ',"project":' + q(app.project.path || "") + ',"tracks":[' + t.join(",") + "]}";
  }

  // Premiere bilan birga keladigan "Waveform Audio 48kHz 16-bit" preseti
  function preset() {
    var roots = [app.path, app.path + "/Contents", app.path + "/.."];
    for (var i = 0; i < roots.length; i++) {
      var d = new Folder(roots[i] + "/MediaIO/systempresets/3F3F3F3F_57415645");
      if (d.exists) {
        var f = d.getFiles("*.epr");
        for (var j = 0; j < f.length; j++) if (/48kHz/i.test(decodeURI(f[j].name))) return f[j].fsName;
        if (f.length) return f[0].fsName;
      }
    }
    throw new Error("no_preset");
  }

  // Tanlangan treklar ovozini WAV qiladi. Boshqa treklar vaqtincha o'chirilib, keyin asliga qaytariladi.
  function exportAudio(path, useRange, tracks) {
    var s = seq(), p = preset(), r = range(s), was = [], i, ok, err = null;
    for (i = 0; i < s.audioTracks.numTracks; i++) was.push(s.audioTracks[i].isMuted() ? 1 : 0);
    try {
      for (i = 0; i < was.length; i++) {
        var on = false;
        for (var j = 0; j < tracks.length; j++) if (tracks[j] === i) on = true;
        if (was[i] !== (on ? 0 : 1)) s.audioTracks[i].setMute(on ? 0 : 1);
      }
      ok = s.exportAsMediaDirect(path, p, useRange ? 1 : 0);
    } catch (e) { err = e; }
    for (i = 0; i < was.length; i++) {
      try { if ((s.audioTracks[i].isMuted() ? 1 : 0) !== was[i]) s.audioTracks[i].setMute(was[i]); } catch (e2) {}
    }
    if (err) throw err;
    if (!new File(path).exists) throw new Error("export_failed: " + ok);
    return '{"offset":' + (useRange ? r.a : 0) + ',"seq":' + q(s.sequenceID) + "}";
  }

  function bin() {
    var root = app.project.rootItem;
    for (var i = 0; i < root.children.numItems; i++) {
      var c = root.children[i];
      if (c.type === ProjectItemType.BIN && c.name === "OvozMatn") return c;
    }
    return root.createBin("OvozMatn");
  }

  function place(srt, seqId) {
    var s = seq();
    if (seqId && s.sequenceID !== seqId) throw new Error("other_sequence");
    var b = bin(), had = {}, i, it = null;
    for (i = 0; i < b.children.numItems; i++) had[b.children[i].nodeId] = 1;
    if (!app.project.importFiles([srt], true, b, false)) throw new Error("import_failed");
    for (i = 0; i < b.children.numItems; i++) if (!had[b.children[i].nodeId]) it = b.children[i];
    if (!it) throw new Error("import_failed");
    var fmt = typeof Sequence !== "undefined" ? Sequence.CAPTION_FORMAT_SUBTITLE : undefined;
    var ok = fmt === undefined ? s.createCaptionTrack(it, 0) : s.createCaptionTrack(it, 0, fmt);
    if (!ok) throw new Error("caption_failed");
    return "true";
  }

  // --- Karaoke: subtitr trekida so'z animatsiyasi yo'q, shuning uchun har blok alohida grafika (MOGRT) bo'ladi ---
  function mogrtTrack() {
    var s = seq(), n = s.videoTracks.numTracks;
    app.enableQE();
    qe.project.getActiveSequence().addTracks(1, n, 0);
    s = seq();
    if (s.videoTracks.numTracks > n) return s.videoTracks.numTracks - 1;
    if (s.videoTracks[n - 1].clips.numItems === 0) return n - 1;
    throw new Error("k_track");
  }
  function karaokeStart(seqId) {
    var s = seq();
    if (seqId && s.sequenceID !== seqId) throw new Error("other_sequence");
    return '{"track":' + mogrtTrack() + ',"w":' + s.frameSizeHorizontal + ',"h":' + s.frameSizeVertical + "}";
  }
  function setText(p, text) {
    var v = String(p.getValue());
    v = v.replace(/"textEditValue"\s*:\s*"(?:[^"\\]|\\.)*"/, function () { return '"textEditValue":' + q(text); });
    v = v.replace(/"fontTextRunLength"\s*:\s*\[[^\]]*\]/, '"fontTextRunLength":[' + text.length + "]");
    p.setValue(v, 1);
  }
  // cues: [[boshi, oxiri, matn, "0,0.4,…"]]; k: {mode, dim, color:[0–1], scale, fade (ms), size, y}
  function karaokeAdd(path, seqId, vi, cues, k) {
    var s = seq();
    if (s.sequenceID !== seqId) throw new Error("other_sequence");
    var fr = Number(s.timebase);
    function snap(sec) { return Math.round(sec * TICKS / fr) * fr; }   // boshi va oxiri kadr chegarasida
    for (var i = 0; i < cues.length; i++) {
      var c = cues[i], a = snap(c[0]), b = Math.max(a + fr, snap(c[1])), clip = s.importMGT(path, String(a), vi, 0);
      if (!clip) throw new Error("k_template");
      var e = new Time(); e.ticks = String(b); clip.end = e;
      var m = clip.getMGTComponent();
      if (!m) throw new Error("k_template");
      var g = function (n) { var p = m.properties.getParamForDisplayName(n); if (!p) throw new Error("k_template"); return p; };
      setText(g("Matn"), c[2]);
      setText(g("Vaqtlar"), c[3]);
      g("Rejim").setValue(k.mode === "fill" ? 1 : k.mode === "word" ? 2 : 3, 1);
      g("Xiralik").setValue(k.dim, 1);
      g("So'z kattalashishi").setValue(k.scale - 100, 1);
      g("O'tish").setValue(k.fade / 10, 1);
      g("O'lcham").setValue(k.size / 4, 1);
      g("Joylashuv Y").setValue(Math.max(0, Math.min(100, 50 + k.y / 21.6)), 1);
      g("So'z rangi").setColorValue(255, Math.round(k.color[0] * 255), Math.round(k.color[1] * 255), Math.round(k.color[2] * 255), 1);
    }
    return String(cues.length);
  }

  function seek(sec) {
    seq().setPlayerPosition(String(Math.round(sec * TICKS)));
    return "true";
  }

  return { info: wrap(info), exportAudio: wrap(exportAudio), place: wrap(place), karaokeStart: wrap(karaokeStart), karaokeAdd: wrap(karaokeAdd), seek: wrap(seek) };
})();
