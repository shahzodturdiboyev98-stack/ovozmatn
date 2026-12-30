// OvozMatn — After Effects tomoni (ExtendScript, ES3). Javob ko'rinishi host.jsx bilan bir xil: "OK:<json>" / "ERR:<kod>".
var OVOZMATN_AE = (function () {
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
  function comp() {
    var c = app.project ? app.project.activeItem : null;
    if (!(c && c instanceof CompItem)) throw new Error("no_sequence");
    return c;
  }
  function byId(id) {
    for (var i = 1; i <= app.project.numItems; i++) if (String(app.project.item(i).id) === String(id)) return app.project.item(i);
    throw new Error("other_sequence");
  }

  function info() {
    var c = comp(), t = [], a = c.workAreaStart, b = a + c.workAreaDuration;
    for (var i = 1; i <= c.numLayers; i++) {
      var l = c.layer(i);
      if (l.hasAudio) t.push('{"i":' + i + ',"n":' + q(l.name) + ',"clips":1,"muted":' + (l.audioEnabled ? "false" : "true") + "}");
    }
    return '{"id":' + q(c.id) + ',"name":' + q(c.name) + ',"end":' + c.duration + ',"in":' + a + ',"out":' + b +
      ',"hasRange":' + (a > 0.01 || b < c.duration - 0.05 ? "true" : "false") + ',"project":' + q(app.project.file ? app.project.file.fsName : "") + ',"tracks":[' + t.join(",") + "]}";
  }

  // Ovoz chiqaradigan andoza: nomi bo'yicha, topilmasa fayl kengaytmasi bo'yicha
  function audioTemplate(om) {
    var n = om.templates, i, m;
    for (i = 0; i < n.length; i++) if (/^(aiff|wav)/i.test(n[i])) return n[i];
    for (i = 0; i < n.length; i++) {
      if (/^_HIDDEN/.test(n[i])) continue;
      try { om.applyTemplate(n[i]); m = om.file ? om.file.name : ""; if (/\.(aif|aiff|wav)$/i.test(m)) return n[i]; } catch (e) {}
    }
    throw new Error("no_preset");
  }

  function exportAudio(path, useRange, picks) {
    var c = comp(), rq = app.project.renderQueue, others = [], was = [], i, j, l, it = null, err = null, out = null;
    app.beginSuppressDialogs();
    try {
      for (i = 1; i <= rq.numItems; i++) {
        l = rq.item(i);
        if (l.status === RQItemStatus.QUEUED) { others.push(l); l.render = false; }
      }
      for (i = 1; i <= c.numLayers; i++) {
        l = c.layer(i);
        if (!l.hasAudio) continue;
        var on = false;
        for (j = 0; j < picks.length; j++) if (picks[j] === i) on = true;
        // solo yoqilgan bo'lsa ham faqat tanlangan layerlar eshitilsin
        was.push({ l: l, a: l.audioEnabled, s: l.solo, k: l.locked });
        l.locked = false;
        if (l.solo) l.solo = false;
        if (l.audioEnabled !== on) l.audioEnabled = on;
      }
      it = rq.items.add(c);
      it.timeSpanStart = useRange ? c.workAreaStart : 0;
      it.timeSpanDuration = useRange ? c.workAreaDuration : c.duration;
      var om = it.outputModule(1);
      om.applyTemplate(audioTemplate(om));
      om.file = new File(path);
      rq.render();
      out = om.file;
    } catch (e) { err = e; }
    for (i = 0; i < was.length; i++) {
      try {
        l = was[i].l;
        if (l.audioEnabled !== was[i].a) l.audioEnabled = was[i].a;
        if (l.solo !== was[i].s) l.solo = was[i].s;
        l.locked = was[i].k;
      } catch (e2) {}
    }
    try { if (it) it.remove(); } catch (e3) {}
    for (i = 0; i < others.length; i++) try { others[i].render = true; } catch (e4) {}
    app.endSuppressDialogs(false);
    if (err) throw err;
    if (!out || !out.exists) throw new Error("export_failed");
    c.openInViewer();
    return '{"offset":' + (useRange ? c.workAreaStart : 0) + ',"seq":' + q(c.id) + ',"file":' + q(out.fsName) + "}";
  }

  function chosen(c) {
    var s = c.selectedLayers;
    for (var i = 0; i < s.length; i++) if (s[i] instanceof TextLayer) return s[i];
    return null;
  }
  function setText(layer, text, k) {
    var p = layer.property("ADBE Text Properties").property("ADBE Text Document");
    while (p.numKeys) p.removeKey(1);
    var d = p.value;
    d.text = text;
    spaced(d, k);
    p.setValue(d);
  }
  // Faol so'z kattalashganda qo'shnisiga tegmasligi uchun so'z oralig'i kengayadi (AE 24.3+, eskisida o'zgarishsiz qoladi)
  function spaced(d, k) {
    if (!k || k.mode === "fill" || k.scale <= 100) return;
    try {
      var t = d.text, base = d.tracking, i, a, b;
      for (i = 0; i < t.length; i++) {
        if (t.charAt(i) !== " ") continue;
        a = i; while (a > 0 && !/\s/.test(t.charAt(a - 1))) a--;
        b = i + 1; while (b < t.length && !/\s/.test(t.charAt(b))) b++;
        d.characterRange(i, i + 1).tracking = Math.round(base + Math.min(300, 560 * Math.max(i - a, b - i - 1) * (k.scale - 100) / 200));
      }
    } catch (e) {}
  }
  // Uslub tanlanmagan bo'lsa: o'rtada, pastroqda, qora konturli oq matn
  // Eng uzun qator ham kadr eniga sig'adigan qilib o'lchami tanlanadi.
  function fresh(c, cues) {
    var l = c.layers.addText("Aa"), p = l.property("ADBE Text Properties").property("ADBE Text Document"), d = p.value;
    d.resetCharStyle(); d.resetParagraphStyle();
    d.font = "Arial-BoldMT"; d.fontSize = Math.round(Math.min(c.width, c.height) * 0.065);
    d.applyFill = true; d.fillColor = [1, 1, 1];
    d.applyStroke = true; d.strokeColor = [0, 0, 0]; d.strokeWidth = Math.max(2, Math.round(d.fontSize * 0.1)); d.strokeOverFill = false;
    d.justification = ParagraphJustification.CENTER_JUSTIFY;
    p.setValue(d);
    var w = 0, i;
    for (i = 0; i < cues.length; i++) { setText(l, cues[i][2]); w = Math.max(w, l.sourceRectAtTime(0, false).width); }
    if (w > c.width * 0.88) { d = p.value; d.fontSize = Math.floor(d.fontSize * c.width * 0.88 / w); d.strokeWidth = Math.max(2, Math.round(d.fontSize * 0.1)); p.setValue(d); }
    l.property("ADBE Transform Group").property("ADBE Position").setValue([c.width / 2, c.height * (c.height > c.width ? 0.72 : 0.85)]);
    return l;
  }

  // --- Karaoke ---------------------------------------------------------------
  // Matn animatori + ifodali selektor: vaqtlar ifodaning ichida, layer boshiga nisbatan. Layer surilsa ham mos qoladi.
  var KF = "OvozMatn: yonib borish", KW = "OvozMatn: faol so'z";
  function animators(l) { return l.property("ADBE Text Properties").property("ADBE Text Animators"); }
  function kfind(l, name) {
    var a = animators(l);
    for (var i = 1; i <= a.numProperties; i++) if (a.property(i).name === name) return a.property(i);
    return null;
  }
  function kadd(l, name, props) {
    var a = animators(l).addProperty("ADBE Text Animator");
    a.name = name;
    kfind(l, name).property("ADBE Text Selectors").addProperty("ADBE Text Expressible Selector");
    kfind(l, name).property("ADBE Text Selectors").property(1).property("ADBE Text Range Type2").setValue(3); // so'zlar bo'yicha
    for (var i = 0; i < props.length; i++) {
      kfind(l, name).property("ADBE Text Animator Properties").addProperty(props[i][0]);
      kfind(l, name).property("ADBE Text Animator Properties").property(props[i][0]).setValue(props[i][1]);
    }
  }
  // k: {mode: "fill"|"word"|"both", dim: 0–100, color: [r,g,b], scale: 100–140, fade: soniya}
  function kprepare(l, k) {
    var old = [KF, KW], i, p;
    for (i = 0; i < 2; i++) { p = kfind(l, old[i]); if (p) p.remove(); }   // namuna avvalgi natijadan olingan bo'lishi mumkin
    if (!k) return;
    if (k.mode !== "word") kadd(l, KF, [["ADBE Text Opacity", k.dim]]);
    if (k.mode !== "fill") {
      p = [["ADBE Text Fill Color", [k.color[0], k.color[1], k.color[2], 1]]];
      if (k.scale !== 100) {
        p.push(["ADBE Text Scale 3D", [k.scale, k.scale, 100]]);
        var m = l.property("ADBE Text Properties").property("ADBE Text More Options");
        m.property("ADBE Text Anchor Point Option").setValue(2);            // harf emas, butun so'z kattalashsin
        m.property("ADBE Text Anchor Point Align").setValue([0, -35]);
      }
      kadd(l, KW, p);
    }
  }
  function r3(x) { return String(Math.round(x * 1000) / 1000); }
  // list: [[blok boshi, [so'z boshlari]]] — layer vaqtida
  function ktimes(l, k, list) {
    var i, j, w, c = [], many = list.length > 1;
    for (i = 0; i < list.length; i++) {
      w = [];
      for (j = 0; j < list[i][1].length; j++) w.push(r3(list[i][1][j] - l.startTime));
      c.push(many ? "[" + r3(list[i][0] - l.startTime) + ",[" + w.join(",") + "]]" : "[" + w.join(",") + "]");
    }
    var head = "var t = time - thisLayer.startTime + 0.001, f = " + Math.max(0.001, k.fade) + ";\n" +
      (many ? "var C = [" + c.join(",") + "], n = 0;\nwhile (n + 1 < C.length && C[n + 1][0] <= t) n++;\nvar S = C[n][1];\n" : "var S = " + c[0] + ";\n") +
      "var i = Math.min(textIndex, S.length) - 1, a = S[i];\n";
    var ex = [[KF, head + "var v = linear(t, a, a + f, 100, 0);\n[v, v, v]"],
      [KW, head + "var b = i + 1 < S.length ? S[i + 1] : 1e6;\nvar v = Math.min(linear(t, a, a + f, 0, 100), linear(t, b, b + f, 100, 0));\n[v, v, v]"]];
    for (i = 0; i < 2; i++) {
      var p = kfind(l, ex[i][0]);
      if (p) p.property("ADBE Text Selectors").property(1).property("ADBE Text Expressible Amount").expression = ex[i][1];
    }
  }

  // cues: [[boshlanish, tugash, matn, [so'z boshlari]]]; k — karaoke yoki null; mode: "layers" — har blok alohida, "single" — bitta layer, matni kalit kadrlarda
  function place(cues, id, mode, k) {
    var c = byId(id), src = chosen(c), i, l, cue, made = 0, list = [];
    app.beginUndoGroup("OvozMatn");
    try {
      if (mode === "single") {
        l = src ? src.duplicate() : fresh(c, cues);
        setText(l, "");
        l.name = "OvozMatn"; l.enabled = true;
        l.startTime = 0; l.inPoint = 0; l.outPoint = c.duration;
        l.moveToBeginning();
        var p = l.property("ADBE Text Properties").property("ADBE Text Document"), base = p.value;
        // birinchi kalitgacha AE birinchi matnni ko'rsatib turadi, shuning uchun bo'sh kalit bilan boshlaymiz
        if (cues.length && cues[0][0] > 0) { base.text = ""; p.setValueAtTime(0, base); }
        for (i = 0; i < cues.length; i++) {
          cue = cues[i];
          base.text = cue[2]; spaced(base, k); p.setValueAtTime(cue[0], base); made++;
          if (i + 1 >= cues.length || cues[i + 1][0] - cue[1] > c.frameDuration) { base.text = ""; p.setValueAtTime(cue[1], base); }
        }
        for (i = 1; i <= p.numKeys; i++) p.setInterpolationTypeAtKey(i, KeyframeInterpolationType.HOLD, KeyframeInterpolationType.HOLD);
        kprepare(l, k);
        if (k && cues.length) { for (i = 0; i < cues.length; i++) list.push([cues[i][0], cues[i][3]]); ktimes(l, k, list); }
      } else {
        // layerlar asosiy kompozitsiyani to'ldirib yubormasin: alohida ichki kompozitsiyaga yig'amiz
        var pre = app.project.items.addComp("Subtitr - " + c.name.substring(0, 60), c.width, c.height, c.pixelAspect, c.duration, c.frameRate), tpl;
        pre.parentFolder = c.parentFolder;
        if (src) { src.copyToComp(pre); tpl = pre.layer(1); } else tpl = fresh(pre, cues);
        tpl.locked = false; tpl.enabled = true;
        kprepare(tpl, k);
        for (i = 0; i < cues.length; i++) {
          cue = cues[i];
          l = i + 1 < cues.length ? tpl.duplicate() : tpl;
          setText(l, cue[2], k);
          l.startTime += cue[0] - l.inPoint;           // namunadagi animatsiya layer bilan birga suriladi
          l.inPoint = cue[0]; l.outPoint = cue[1];
          if (k) ktimes(l, k, [[cue[0], cue[3]]]);
          l.name = cue[2].replace(/\r/g, " ").substring(0, 60);
          l.moveToBeginning(); made++;
        }
        l = c.layers.add(pre);
        l.startTime = 0; l.moveToBeginning();
      }
      if (src) { src.selected = false; src.enabled = false; }  // namuna natija ustida turib qolmasin
    } finally { app.endUndoGroup(); }
    return String(made);
  }

  function seek(sec) { comp().time = sec; return "true"; }
  function style() { var l = chosen(comp()); return l ? q(l.name) : '""'; }

  return { info: wrap(info), exportAudio: wrap(exportAudio), place: wrap(place), seek: wrap(seek), style: wrap(style) };
})();
