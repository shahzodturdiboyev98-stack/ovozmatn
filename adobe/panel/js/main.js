"use strict";
{
const fs = require("fs"), path = require("path"), os = require("os"), cp = require("child_process");
const cs = new CSInterface(), $ = id => document.getElementById(id);
const EXT = cs.getSystemPath(SystemPath.EXTENSION);
// Bitta panel ikkala dasturda: Premiere (PPRO) va After Effects (AEFT)
const AE = cs.getHostEnvironment().appId === "AEFT", HOST = AE ? "OVOZMATN_AE" : "OVOZMATN";
document.documentElement.classList.toggle("ae", AE);
const loaded = new Promise(ok => cs.evalScript(`$.evalFile(${JSON.stringify(EXT + (AE ? "/jsx/ae.jsx" : "/jsx/host.jsx"))}); "ok"`, ok));
const ENGINE = path.join(EXT, "bin", process.platform === "win32" ? "ovozmatn-engine.exe" : "ovozmatn-engine");
const TMP = path.join(os.tmpdir(), "OvozMatnPremiere");

const S = { lang: "uz", range: "all", script: "latin", opt: { ...Cues.PRESETS.normal }, nop: false, mode: "layers", seq: null, picked: {}, words: null, cues: [], offset: 0, seqId: null, seqName: "", project: "", child: null, busy: false };
try { Object.assign(S, JSON.parse(localStorage.getItem("ovozmatn") || "{}")); } catch (e) {}
const keep = () => { try { localStorage.setItem("ovozmatn", JSON.stringify({ lang: S.lang, script: S.script, opt: S.opt, nop: S.nop, mode: S.mode })); } catch (e) {} };

// Foydalanuvchi stillari alohida faylda: panel qayta o'rnatilsa ham qoladi
const STYLE_DIR = path.join(process.env.APPDATA || path.join(os.homedir(), "Library", "Application Support"), "OvozMatn"), STYLE_FILE = path.join(STYLE_DIR, "premiere-styles.json");
const LIMITS = { words: [1, 12], chars: [8, 80] };
const clean = o => {
  const unit = o && o.unit === "words" ? "words" : "chars", [a, b] = LIMITS[unit];
  return { lines: Math.min(3, Math.max(1, Math.round(o && o.lines) || 1)), unit, n: Math.min(b, Math.max(a, Math.round(o && o.n) || (unit === "words" ? 3 : 32))) };
};
S.opt = clean(S.opt);
let styles = [];
try { styles = JSON.parse(fs.readFileSync(STYLE_FILE, "utf8")).filter(x => x && x.name).map(x => ({ name: String(x.name), nop: !!x.nop, ...clean(x) })); } catch (e) {}
const saveStyles = () => { fs.mkdirSync(STYLE_DIR, { recursive: true }); fs.writeFileSync(STYLE_FILE, JSON.stringify(styles, null, 1), "utf8"); };
const same = (a, b) => a.lines === b.lines && a.unit === b.unit && a.n === b.n;
// tanlangan stil: avval oxirgi tanlangani, keyin mos keladigani
function current() {
  const ok = k => k && (k[0] === "u" ? (x => x && same(x, S.opt) && x.nop === S.nop)(styles.find(x => "u:" + x.name === k)) : Cues.PRESETS[k] && same(Cues.PRESETS[k], S.opt));
  if (ok(S.pick)) return S.pick;
  const u = styles.find(x => ok("u:" + x.name));
  return u ? "u:" + u.name : Object.keys(Cues.PRESETS).find(ok) || "";
}

const T = (k, v) => ((AE && I18N[S.lang][k + "_ae"]) || I18N[S.lang][k] || k).replace(/\{(\w)\}/g, (_, x) => v[x]);
const host = async (fn, ...a) => { await loaded; return new Promise((ok, no) => cs.evalScript(`${HOST}.${fn}(${a.map(x => JSON.stringify(x)).join(",")})`, r => {
  if (typeof r === "string" && r.startsWith("OK:")) { const b = r.slice(3); try { ok(JSON.parse(b)); } catch (e) { no(new Error(b)); } }
  else no(new Error(String(r).replace(/^ERR:/, "")));
})); };
const clock = t => { t = Math.floor(t); const h = Math.floor(t / 3600), m = Math.floor(t / 60) % 60, s = String(t % 60).padStart(2, "0"); return h ? `${h}:${String(m).padStart(2, "0")}:${s}` : `${m}:${s}`; };

function say(kind, text) { const m = $("msg"); m.hidden = !text; m.className = "msg " + (kind || ""); m.textContent = text || ""; }
function fail(e) {
  const c = String(e && e.message || e), k = c.split(":")[0];
  say("err", I18N[S.lang][k] ? T(k, { e: "" }) : c);
}

function paint() {
  document.documentElement.lang = S.lang;
  document.querySelectorAll("[data-i]").forEach(e => e.textContent = T(e.dataset.i));
  for (const id of ["range", "script", "lines", "unit", "mode"]) $(id).querySelectorAll("button").forEach(b => {
    const on = b.dataset.v === String(id in S.opt ? S.opt[id] : S[id]);
    b.classList.toggle("on", on); b.setAttribute("aria-pressed", on); b.title = b.textContent;
  });
  $("range").querySelector("[data-v=io]").disabled = !(S.seq && S.seq.hasRange);
  document.querySelectorAll("[data-t]").forEach(e => { e.title = T(e.dataset.t); e.setAttribute("aria-label", e.title); });
  document.querySelectorAll("[data-p]").forEach(e => { e.placeholder = T(e.dataset.p); });
  $("n").value = S.opt.n; $("minus").disabled = S.opt.n <= LIMITS[S.opt.unit][0]; $("plus").disabled = S.opt.n >= LIMITS[S.opt.unit][1];
  const sel = $("preset"), cur = current(); sel.textContent = "";
  const opt = (v, t) => sel.add(new Option(t, v));
  if (!cur) opt("", T("custom"));
  styles.forEach(x => opt("u:" + x.name, x.name));
  Object.keys(Cues.PRESETS).forEach(k => opt(k, T(k)));
  sel.value = cur; $("del").disabled = cur[0] !== "u";
  $("lang").value = S.lang; $("nop").checked = S.nop;
  $("seqName").textContent = S.seq ? S.seq.name : T("no_sequence");
  $("seqDur").textContent = S.seq ? clock(S.range === "io" ? S.seq.out - S.seq.in : S.seq.end) : "";
  const tr = $("tracks"); tr.textContent = "";
  if (S.seq) S.seq.tracks.forEach((t, i) => {
    if (!t.clips) return;
    const b = document.createElement("button"); b.textContent = AE ? t.n : "A" + (i + 1); b.title = t.n;
    b.className = S.picked[i] ? "on" : ""; b.setAttribute("aria-pressed", !!S.picked[i]);
    b.onclick = () => { S.picked[i] = !S.picked[i]; paint(); };
    tr.appendChild(b);
  });
  $("run").disabled = !S.seq || S.busy; $("run").hidden = S.busy; $("prog").hidden = !S.busy;
  $("run").firstElementChild.textContent = T(S.words ? "rerun" : "run"); $("run").className = S.words ? "alt" : "go";
  $("result").hidden = $("foot").hidden = !S.words;
  $("place").disabled = $("save").disabled = S.busy;
  $("empty").hidden = !!S.words || S.busy;
}

async function refresh() {
  if (S.busy) return;
  try {
    const n = await host("info");
    if (!S.seq || S.seq.id !== n.id) {
      S.picked = {};
      n.tracks.forEach((t, i) => { if (t.clips && !t.muted) S.picked[i] = true; });
      S.range = n.hasRange ? "io" : "all";
    }
    S.seq = n;
    if (!n.hasRange) S.range = "all";
  } catch (e) { S.seq = null; }
  paint();
}

function engine(wav, out) {
  return new Promise((ok, no) => {
    let buf = "", err = "";
    const c = S.child = cp.spawn(ENGINE, [wav, "--out", out, "--script", S.script], { windowsHide: true });
    c.stdout.on("data", d => {
      buf += d; const l = buf.split("\n"); buf = l.pop();
      for (const x of l) { try { const j = JSON.parse(x); if (j.progress != null) step("listening", j.progress); if (j.error) err = j.error; } catch (e) {} }
    });
    c.stderr.on("data", d => { err += d; });
    c.on("error", e => no(new Error(T("engine", { e: e.message }))));
    c.on("close", code => { S.child = null; if (S.stop) no(new Error("cancelled")); else if (code) no(new Error(T("engine", { e: err || code }))); else ok(); });
  });
}
function step(k, p) { $("step").textContent = T(k) + (p == null ? "" : " " + Math.round(p * 100) + "%"); $("fill").style.width = (p == null ? 3 : 5 + p * 95) + "%"; $("cancel").hidden = p == null; }

async function run() {
  await refresh();
  if (!S.seq) return say("err", T("no_sequence"));
  const tracks = S.seq.tracks.map((t, i) => i).filter(i => S.picked[i] && S.seq.tracks[i].clips).map(i => AE ? S.seq.tracks[i].i : i);
  if (!tracks.length) return say("err", T("no_tracks"));
  say(); S.busy = true; S.stop = false; paint(); step("exporting");
  const id = Date.now(); let wav = path.join(TMP, id + (AE ? ".aif" : ".wav")); const out = path.join(TMP, id + ".json");
  try {
    fs.mkdirSync(TMP, { recursive: true });
    await new Promise(r => setTimeout(r, 80)); // eksport Premiere oynasini band qiladi, avval holat chizilsin
    const x = await host("exportAudio", wav, S.range === "io", tracks);
    if (x.file) wav = x.file; // After Effects kengaytmani o'zi tanlashi mumkin
    step("listening", 0);
    await engine(wav, out);
    const r = JSON.parse(fs.readFileSync(out, "utf8"));
    if (!r.words.length) throw new Error("no_speech");
    S.words = r.words; S.offset = x.offset; S.seqId = x.seq; S.seqName = S.seq.name; S.project = S.seq.project;
    regroup();
  } catch (e) { if (e.message === "cancelled") say("", T("cancelled")); else fail(e); }
  for (const f of [wav, out]) try { fs.unlinkSync(f); } catch (e) {}
  S.busy = false; paint();
  document.querySelectorAll(".cue textarea").forEach(fit);
}

const fit = a => { a.style.height = "0"; a.style.height = a.scrollHeight + 2 + "px"; };
function regroup() {
  S.cues = Cues.build(S.words, S.opt, S.nop);
  const box = $("cues"), f = document.createDocumentFragment(); box.textContent = "";
  S.cues.forEach(c => {
    const d = document.createElement("div"); d.className = "cue";
    const b = document.createElement("button"); b.textContent = clock(c.s + S.offset); b.onclick = () => host("seek", c.s + S.offset).catch(fail);
    const a = document.createElement("textarea"); a.value = c.text; a.rows = 1; a.spellcheck = false;
    a.oninput = () => { c.text = a.value; c.dirty = true; fit(a); };
    d.append(b, a); f.appendChild(d);
  });
  box.appendChild(f); box.querySelectorAll("textarea").forEach(fit);
}
// uslub almashganda qo'lda qilingan tuzatishlar yo'qolmasin
function commitEdits() {
  for (let i = S.cues.length - 1; i >= 0; i--) if (S.cues[i].dirty) S.words = Cues.edit(S.words, S.cues[i], S.cues[i].text, S.nop);
}

function writeSrt() {
  let dir = S.project ? path.join(path.dirname(S.project.replace(/^\\\\\?\\/, "")), "OvozMatn SRT") : "";
  try { if (!dir) throw 0; fs.mkdirSync(dir, { recursive: true }); }
  catch (e) { dir = path.join(os.homedir(), "Documents", "OvozMatn SRT"); fs.mkdirSync(dir, { recursive: true }); }
  const base = S.seqName.replace(/[\\/:*?"<>|\x00-\x1f]/g, " ").trim() || "OvozMatn";
  let p = path.join(dir, base + ".srt");
  for (let i = 2; fs.existsSync(p); i++) p = path.join(dir, `${base} ${i}.srt`);
  fs.writeFileSync(p, "\ufeff" + Cues.srt(S.cues, S.offset), "utf8");
  return p;
}
async function place() {
  $("place").disabled = true;
  try {
    if (AE) await host("place", S.cues.filter(c => c.text.trim()).map(c => [c.s + S.offset, c.e + S.offset, c.text.trim().replace(/\n/g, "\r")]), S.seqId, S.mode);
    else await host("place", writeSrt(), S.seqId);
     say("ok", T("placed", { n: S.cues.filter(c => c.text.trim()).length })); }
  catch (e) { fail(e); }
  $("place").disabled = false;
}

$("run").onclick = run;
$("cancel").onclick = () => { S.stop = true; if (S.child) S.child.kill(); };
$("place").onclick = place;
$("save").onclick = () => { try { say("ok", T("saved", { p: writeSrt() })); } catch (e) { fail(e); } };
$("lang").onchange = e => { S.lang = e.target.value; keep(); say(); paint(); };
$("nop").onchange = e => { commitEdits(); S.nop = e.target.checked; keep(); regroup(); paint(); };

function setOpt(o, nop) {
  commitEdits(); S.opt = clean(o); if (nop != null) S.nop = nop;
  keep(); if (S.words) regroup(); paint();
}
for (const id of ["lines", "unit"]) $(id).onclick = e => {
  const v = e.target.dataset.v; if (!v || String(S.opt[id]) === v) return;
  // birlik almashganda limit ham mosiga o'tadi (1 so'z ≈ 8 harf)
  if (id === "unit") setOpt({ ...S.opt, unit: v, n: v === "words" ? Math.round(S.opt.n / 8) : S.opt.n * 8 });
  else setOpt({ ...S.opt, lines: +v });
};
const bump = d => setOpt({ ...S.opt, n: S.opt.n + d });
$("minus").onclick = () => bump(-1); $("plus").onclick = () => bump(1);
$("n").onchange = e => { const v = parseInt(e.target.value, 10); if (v) setOpt({ ...S.opt, n: v }); else paint(); };
$("n").onkeydown = e => { if (e.key === "Enter") e.target.blur(); };
$("preset").onchange = e => {
  const k = e.target.value; if (!k) return;
  S.pick = k; const x = k[0] === "u" ? styles.find(y => "u:" + y.name === k) : Cues.PRESETS[k];
  setOpt(x, x.nop);
};
$("add").onclick = () => { const f = $("namer"); f.hidden = !f.hidden; if (!f.hidden) { const c = current(); $("name").value = c[0] === "u" ? c.slice(2) : S.pick && S.pick[0] === "u" ? S.pick.slice(2) : ""; $("name").focus(); $("name").select(); } };
$("name").onkeydown = e => { if (e.key === "Escape") $("namer").hidden = true; };
$("namer").onsubmit = e => {
  e.preventDefault(); const name = $("name").value.trim(); if (!name) return $("name").focus();
  const x = { name, nop: S.nop, ...S.opt }, i = styles.findIndex(y => y.name === name);
  if (i < 0) styles.push(x); else styles[i] = x;
  try { saveStyles(); S.pick = "u:" + name; $("namer").hidden = true; say("ok", T("styleSaved", { p: name })); } catch (er) { fail(er); }
  paint();
};
$("del").onclick = () => {
  const k = current(); styles = styles.filter(x => "u:" + x.name !== k); S.pick = null;
  try { saveStyles(); } catch (e) { fail(e); } paint();
};
for (const id of ["range", "script", "mode"]) $(id).onclick = e => {
  const v = e.target.dataset.v; if (!v || e.target.disabled || S.busy || S[id] === v) return;
  S[id] = v; keep();
  paint();
};
let w = 0; addEventListener("resize", () => { if (innerWidth !== w) { w = innerWidth; document.querySelectorAll(".cue textarea").forEach(fit); } });
addEventListener("focus", refresh); document.addEventListener("mouseenter", refresh);
addEventListener("beforeunload", () => { if (S.child) S.child.kill(); });
paint(); refresh();
}
