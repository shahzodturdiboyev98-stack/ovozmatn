// So'zlardan subtitr bloklari: eng "chiroyli" bo'linishni dinamik dasturlash bilan tanlaydi.
(function (root) {
  "use strict";
  // Sozlama: lines — blokdagi qatorlar soni (1–3), unit — qator limiti nimada ("chars" yoki "words"), n — limit.
  const PRESETS = {
    normal: { lines: 2, unit: "chars", n: 42 },
    short: { lines: 1, unit: "chars", n: 32 },
    reels: { lines: 1, unit: "words", n: 3 },
  };
  const closing = /^[,.!?:;)»]/;
  const join = ws => ws.reduce((o, w) => o + (o && !w.j && !closing.test(w.t) ? " " : "") + w.t, "");
  const ends = t => /[.?!…]["»)]?$/.test(t);
  // so'z ichidagi nuqta (3.5) va qisqartmalarga tegmaymiz, faqat so'z oxiridagi . va ,
  const strip = t => t.replace(/[.,;:…]+(?=\s|$)/g, "");

  function rules(o) {
    const cap = o.unit === "words" ? o.n * 8 * o.lines : o.n * o.lines, tight = cap <= 30;
    return { ...o, cap, tight, dur: Math.min(7, Math.max(1.8, cap / 14)), min: Math.min(16, Math.max(5, cap * 0.22)) };
  }
  const size = (ws, o) => o.unit === "words" ? ws.length : join(ws).length;

  // Nechta qator kerakligi (limitdan uzun bitta so'z baribir alohida qator bo'ladi)
  function need(ws, o) {
    let k = 1, a = 0;
    for (let i = 1; i < ws.length; i++) if (size(ws.slice(a, i + 1), o) > o.n) { k++; a = i; }
    return k;
  }

  function breaks(ws, o) {
    const n = ws.length, best = Array(n + 1).fill(Infinity), prev = Array(n + 1).fill(0);
    best[0] = 0;
    for (let j = 1; j <= n; j++) {
      for (let i = j - 1; i >= 0; i--) {
        const part = ws.slice(i, j), len = join(part).length, dur = ws[j - 1].e - ws[i].s;
        if (j - i > 1 && (need(part, o) > o.lines || dur > o.dur + 1)) break;
        const last = ws[j - 1].t;
        let c = ends(last) || j === n ? 0 : /[,:;]$/.test(last) ? 1 : 4;
        if (o.tight) c *= 0.5;
        if (len < o.min && !(i === 0 && j === n)) c += 12 * (o.min - len) / o.min + (o.tight ? 0.5 : 4);
        c += 2 * Math.pow(Math.max(0, 1 - size(part, o) / (o.n * o.lines)), 2);
        if (o.unit === "words") c += Math.max(0, len - o.cap) / 4;   // juda uzun so'zlar bitta blokka tiqilmasin
        for (let m = i + 1; m < j; m++) {
          const g = ws[m].s - ws[m - 1].e;
          if (g > (o.tight ? 0.35 : 0.8)) c += 6 * g + (o.tight ? 3 : 0);
          if (ends(ws[m - 1].t)) c += 3;
        }
        if (dur > o.dur) c += 8 * (dur - o.dur);
        if (best[i] + c + 1 < best[j]) { best[j] = best[i] + c + 1; prev[j] = i; }
      }
    }
    const out = [];
    for (let j = n; j > 0; j = prev[j]) out.unshift([prev[j], j]);
    return out;
  }

  // Blokni kerakli eng kam qatorga, uzunliklari imkon qadar teng qilib bo'ladi
  function lines(ws, o) {
    const k = Math.min(o.lines, need(ws, o));
    let b = null;
    (function go(from, left, acc, cost) {
      if (b && cost >= b.cost) return;
      if (left === 1) {
        const r = ws.slice(from), t = join(r);
        cost += t.length * t.length + (r.length > 1 && size(r, o) > o.n ? 1e6 : 0);
        if (!b || cost < b.cost) b = { cost, l: acc.concat(t) };
        return;
      }
      for (let i = from + 1; i <= ws.length - left + 1; i++) {
        const r = ws.slice(from, i), t = join(r);
        go(i, left - 1, acc.concat(t), cost + t.length * t.length + (r.length > 1 && size(r, o) > o.n ? 1e6 : 0));
      }
    })(0, k, [], 0);
    return b.l;
  }

  function build(words, opts, noPunct) {
    const o = rules(opts), out = [];
    for (let a = 0; a < words.length;) {
      let b = a;
      while (b < words.length && words[b].g === words[a].g) b++;
      const seg = words.slice(a, b);
      for (const [i, j] of breaks(seg, o)) {
        let l = lines(seg.slice(i, j), o);
        if (noPunct) l = l.map(strip);
        out.push({ s: seg[i].s, e: seg[j - 1].e, text: l.join("\n"), from: a + i, to: a + j });
      }
      a = b;
    }
    for (let i = 0; i < out.length; i++) {
      const c = out[i], nx = i + 1 < out.length ? out[i + 1].s : Infinity;
      if (nx - c.e < 0.3) c.e = nx;                       // qisqa bo'shliqda subtitr "miltillamasin"
      else c.e = Math.min(Math.max(c.e + 0.1, c.s + 0.7), nx);
      if (c.e <= c.s) c.e = c.s + 0.04;
    }
    return out;
  }

  // Tahrirlangan matnni blok vaqtiga harf soni bo'yicha qayta taqsimlaydi.
  function edit(words, cue, text, noPunct) {
    const t = text.trim().split(/\s+/).filter(Boolean), old = words.slice(cue.from, cue.to);
    if (!old.length) return words;
    // tinish belgilari yashirilgan bo'lsa, gap chegarasi tahrirda yo'qolmasin
    const tail = noPunct && t.length && !/[.,!?;:…]$/.test(t[t.length - 1]) ? (old[old.length - 1].t.match(/[.,;:…]+$/) || [""])[0] : "";
    if (tail) t[t.length - 1] += tail;
    let s = old[0].s;
    const e = old[old.length - 1].e, tot = t.reduce((a, w) => a + w.length, 0) || 1;
    const nw = t.length === old.length
      ? t.map((w, i) => ({ ...old[i], t: w, j: false }))
      : t.map(w => { const d = (e - s0(old)) * w.length / tot, r = { t: w, s, e: s + d, j: false, g: old[0].g }; s += d; return r; });
    return words.slice(0, cue.from).concat(nw, words.slice(cue.to));
  }
  const s0 = o => o[0].s;

  // Karaoke uchun: blokdagi har bir KO'RINADIGAN so'zning boshlanish vaqti (bo'shliq bilan ajralgan bo'laklar soniga teng).
  function starts(words, cue) {
    const toks = cue.text.trim().split(/\s+/).filter(Boolean), ws = words.slice(cue.from, cue.to), g = [];
    ws.forEach(w => { if (!g.length || !(w.j || closing.test(w.t))) g.push(w.s); });
    if (g.length === toks.length) return g;
    // matn qo'lda o'zgartirilgan: vaqtni harf soniga qarab taqsimlaymiz
    const s = ws.length ? ws[0].s : cue.s, e = ws.length ? ws[ws.length - 1].e : cue.e, tot = toks.reduce((a, t) => a + t.length, 0) || 1;
    let n = 0;
    return toks.map(t => { const r = s + (e - s) * n / tot; n += t.length; return r; });
  }

  const p2 = (n, k) => String(n).padStart(k || 2, "0");
  function stamp(t) {
    const ms = Math.max(0, Math.round(t * 1000));
    return p2(Math.floor(ms / 3600000)) + ":" + p2(Math.floor(ms / 60000) % 60) + ":" + p2(Math.floor(ms / 1000) % 60) + "," + p2(ms % 1000, 3);
  }
  const srt = (cues, off) => cues.filter(c => c.text.trim()).map((c, i) =>
    (i + 1) + "\r\n" + stamp(c.s + off) + " --> " + stamp(c.e + off) + "\r\n" + c.text.trim().replace(/\n/g, "\r\n") + "\r\n").join("\r\n") + "\r\n";

  root.Cues = { build, edit, starts, srt, PRESETS };
  if (typeof module !== "undefined" && typeof window === "undefined") module.exports = root.Cues;
})(typeof window !== "undefined" ? window : globalThis);
