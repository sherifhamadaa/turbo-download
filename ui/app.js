"use strict";

const TAURI = window.__TAURI__;
const invoke = TAURI ? TAURI.core.invoke : (cmd, args) => window.MOCK.invoke(cmd, args);
const listen = TAURI ? TAURI.event.listen : () => {};

let LANG = "ar";
let T = I18N.ar;
let settings = null;
let version = "";
let bridgePort = 47878;
let downloads = [];
let ytdlpInstalled = false;
let ffmpegFound = false;
let toolsReady = false;
let filter = "all";
const selected = new Set();
let lastClicked = null;
const rowEls = new Map();
let dialogOpen = false;
const dialogQueue = [];

/* ---------- helpers ---------- */
const $ = (s, r = document) => r.querySelector(s);
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

function fmtSize(b) {
  if (b == null) return T.unknown;
  const u = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let v = b;
  while (v >= 1024 && i < u.length - 1) { v /= 1024; i++; }
  return (i === 0 ? v : v.toFixed(v < 10 ? 2 : 1)) + " " + u[i];
}
function fmtSpeed(b) { return b > 0 ? fmtSize(b) + "/s" : ""; }
function fmtEta(s) {
  if (s == null) return "";
  if (s < 60) return s + " " + T.eta_s;
  if (s < 3600) return Math.floor(s / 60) + " " + T.eta_m + " " + (s % 60) + " " + T.eta_s;
  return Math.floor(s / 3600) + " " + T.eta_h + " " + Math.floor((s % 3600) / 60) + " " + T.eta_m;
}
function fmtDate(iso) {
  const d = new Date(iso);
  const loc = LANG === "ar" ? "ar-EG" : "en-GB";
  return d.toLocaleDateString(loc, { day: "numeric", month: "short" }) + " " + d.toLocaleTimeString(loc, { hour: "2-digit", minute: "2-digit" });
}
function pct(d) {
  if (d.status === "completed") return 100;
  if (!d.total_size) return 0;
  return Math.min(100, (d.downloaded / d.total_size) * 100);
}

function toast(msg, kind = "", ms = 4500) {
  const el = document.createElement("div");
  el.className = "toast " + kind;
  el.textContent = msg;
  $("#toasts").appendChild(el);
  setTimeout(() => el.remove(), ms);
}

const ICONS = {
  compressed: '<path d="M6 3h9l4 4v14H6z"/><path d="M11 4v2h2v2h-2v2h2v2h-2"/>',
  documents: '<path d="M6 3h9l4 4v14H6z"/><path d="M9 12h7M9 16h7M9 8h3"/>',
  music: '<circle cx="8" cy="17" r="3"/><circle cx="17" cy="15" r="3"/><path d="M11 17V5l9-2v12"/>',
  programs: '<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8M12 17v4"/>',
  video: '<rect x="3" y="6" width="13" height="12" rx="2"/><path d="M16 10l5-3v10l-5-3"/>',
  general: '<path d="M6 3h9l4 4v14H6z"/>',
  all: '<path d="M4 6h16M4 12h16M4 18h16"/>',
  unfinished: '<circle cx="12" cy="12" r="8"/><path d="M12 8v4"/>',
  finished: '<path d="M4 12l5 5L20 6"/>',
  queue: '<path d="M4 6h12M4 12h12M4 18h8M18 14l3 3-3 3"/>',
};
const svg = (k, cls = "") => `<svg class="${cls}" viewBox="0 0 24 24">${ICONS[k] || ICONS.general}</svg>`;

/* ---------- language ---------- */
function applyLang() {
  T = I18N[LANG];
  document.documentElement.lang = LANG;
  document.documentElement.dir = T.dir;
  document.querySelectorAll("[data-i18n]").forEach((el) => (el.textContent = T[el.dataset.i18n] || el.dataset.i18n));
  document.querySelectorAll("[data-i18n-title]").forEach((el) => (el.title = T[el.dataset.i18nTitle] || ""));
  $("#sb-bridge").textContent = `${T.status_bridge} ${bridgePort} · v${version}`;
  rowEls.clear();
  $("#rows").innerHTML = "";
  render();
}

/* ---------- sidebar ---------- */
const FILTERS = [
  ["all", "cat_all", (d) => true],
  ["compressed", "cat_compressed", (d) => d.category === "compressed", true],
  ["documents", "cat_documents", (d) => d.category === "documents", true],
  ["music", "cat_music", (d) => d.category === "music", true],
  ["programs", "cat_programs", (d) => d.category === "programs", true],
  ["video", "cat_video", (d) => d.category === "video", true],
  ["general", "cat_general", (d) => d.category === "general", true],
  ["unfinished", "cat_unfinished", (d) => d.status !== "completed"],
  ["finished", "cat_finished", (d) => d.status === "completed"],
  ["queue", "cat_queue", (d) => d.status === "queued" || d.status === "downloading"],
];

function renderSidebar() {
  const html = FILTERS.map(([key, label, fn, sub]) => {
    const n = downloads.filter(fn).length;
    return `<div class="item ${sub ? "sub" : ""} ${filter === key ? "active" : ""}" data-f="${key}">${svg(key)}<span>${T[label]}</span><span class="n">${n || ""}</span></div>`;
  }).join("");
  const sb = $("#sidebar");
  if (sb.dataset.html !== html) { sb.innerHTML = html; sb.dataset.html = html; }
}
$("#sidebar").addEventListener("click", (e) => {
  const it = e.target.closest(".item");
  if (!it) return;
  filter = it.dataset.f;
  selected.clear();
  render();
});

/* ---------- table ---------- */
function visible() {
  const fn = FILTERS.find((f) => f[0] === filter)[2];
  return downloads.filter(fn);
}

function statusCell(d) {
  const p = pct(d);
  const cls = d.status === "completed" ? "done" : d.status === "failed" ? "failed" : d.status === "paused" ? "paused" : "";
  let label = T["st_" + d.status];
  if (d.status === "downloading" || d.status === "paused") label = (d.total_size ? p.toFixed(1) + "%" : fmtSize(d.downloaded)) + (d.status === "paused" ? " · " + label : "");
  return `<div class="prog"><div class="bar ${cls}"><i style="width:${d.status === "failed" && !p ? 100 : p}%"></i></div><span class="pct st-${d.status}">${esc(label)}</span></div>`;
}

function render() {
  renderSidebar();
  const list = visible();
  const tbody = $("#rows");
  const seen = new Set();
  list.forEach((d, idx) => {
    seen.add(d.id);
    let tr = rowEls.get(d.id);
    if (!tr) {
      tr = document.createElement("tr");
      tr.className = "row";
      tr.dataset.id = d.id;
      tr.innerHTML = `<td class="c-name"><div class="fname">${svg(d.category, "ficon")}<span></span></div></td><td class="c-size ltr"></td><td class="c-status"></td><td class="c-eta"></td><td class="c-speed ltr"></td><td class="c-date"></td>`;
      rowEls.set(d.id, tr);
    }
    if (tbody.children[idx] !== tr) tbody.insertBefore(tr, tbody.children[idx] || null);
    const c = tr.children;
    const name = c[0].querySelector("span");
    if (name.textContent !== d.file_name) { name.textContent = d.file_name; c[0].title = d.file_name; c[0].querySelector("svg").outerHTML = svg(d.category, "ficon"); }
    const size = d.total_size != null ? fmtSize(d.total_size) : d.status === "completed" ? fmtSize(d.downloaded) : "";
    if (c[1].textContent !== size) c[1].textContent = size;
    const st = statusCell(d);
    if (c[2].dataset.h !== st) { c[2].innerHTML = st; c[2].dataset.h = st; c[2].title = d.error || ""; }
    const eta = d.status === "downloading" ? fmtEta(d.eta_secs) : "";
    if (c[3].textContent !== eta) c[3].textContent = eta;
    const sp = d.status === "downloading" ? fmtSpeed(d.speed) : "";
    if (c[4].textContent !== sp) c[4].textContent = sp;
    if (!c[5].textContent) c[5].textContent = fmtDate(d.created_at);
    tr.classList.toggle("sel", selected.has(d.id));
  });
  for (const [id, tr] of rowEls) if (!seen.has(id)) { tr.remove(); rowEls.delete(id); }
  for (const id of [...selected]) if (!downloads.some((d) => d.id === id)) selected.delete(id);
  $("#empty").classList.toggle("hidden", list.length > 0);
  renderDetails();
  renderStatus();
  updateButtons();
}

function renderStatus() {
  const active = downloads.filter((d) => d.status === "downloading");
  const sp = active.reduce((a, d) => a + d.speed, 0);
  $("#sb-active").textContent = `${active.length} ${T.active}`;
  $("#sb-speed").innerHTML = sp > 0 ? `${T.total_speed}: <span class="ltr">${fmtSpeed(sp)}</span>` : "";
}

function selDownloads() { return downloads.filter((d) => selected.has(d.id)); }

function updateButtons() {
  const s = selDownloads();
  const tb = (a) => $(`.tb[data-act="${a}"]`);
  tb("resume").disabled = !s.some((d) => d.status === "paused" || d.status === "failed");
  tb("stop").disabled = !s.some((d) => d.status === "downloading" || d.status === "queued");
  tb("delete").disabled = s.length === 0;
  tb("delete_completed").disabled = !downloads.some((d) => d.status === "completed");
}

/* details pane with the connection map, like the classic progress window */
function renderDetails() {
  const pane = $("#details");
  const s = selDownloads();
  if (s.length !== 1) { pane.classList.add("hidden"); pane.dataset.id = ""; return; }
  const d = s[0];
  pane.classList.remove("hidden");
  const kv = [
    [T.url, `<span class="ltr">${esc(d.url)}</span>`],
    [T.save_to, `<span class="ltr">${esc(d.save_dir)}</span>`],
    [T.size, `<span class="ltr">${fmtSize(d.downloaded)} / ${fmtSize(d.total_size)}</span>`],
    [T.col_status, esc(T["st_" + d.status]) + (d.status === "downloading" ? ` · <span class="ltr">${fmtSpeed(d.speed)}</span> · ${fmtEta(d.eta_secs)}` : "")],
    [T.connections, d.kind === "video" ? "yt-dlp" : String(d.connections)],
    ["", d.resumable ? T.resumable : T.not_resumable],
  ];
  if (d.error) kv.push(["", `<span class="err">${esc(d.error === "YTDLP_MISSING" ? T.ytdlp_missing : d.error)}</span>`]);
  const html = `<div class="kv">${kv.map(([k, v]) => `<div>${esc(k)}</div><div>${v}</div>`).join("")}</div>
  <div class="seg"><div class="muted">${T.seg_title}</div><canvas id="segc" width="600" height="52"></canvas>
  <div class="actions">
    ${d.status === "completed" ? `<button class="btn small primary" data-d="open">${T.open_file}</button>` : ""}
    <button class="btn small" data-d="folder">${T.open_folder}</button>
    ${d.status === "downloading" || d.status === "queued" ? `<button class="btn small" data-d="stop">${T.stop}</button>` : ""}
    ${d.status === "paused" || d.status === "failed" ? `<button class="btn small" data-d="resume">${d.status === "failed" ? T.retry : T.resume}</button>` : ""}
  </div></div>`;
  if (pane.dataset.h !== html) { pane.innerHTML = html; pane.dataset.h = html; }
  drawSegments(d);
}

function drawSegments(d) {
  const c = $("#segc");
  if (!c) return;
  const ctx = c.getContext("2d");
  const W = c.width, H = c.height;
  const css = getComputedStyle(document.documentElement);
  ctx.fillStyle = css.getPropertyValue("--bar-bg");
  ctx.fillRect(0, 0, W, H);
  const accent = css.getPropertyValue("--accent");
  const total = d.total_size || 0;
  if (d.status === "completed") { ctx.fillStyle = css.getPropertyValue("--ok"); ctx.fillRect(0, 0, W, H); return; }
  if (!total) { ctx.fillStyle = accent; ctx.fillRect(0, 0, W * (d.downloaded ? 0.02 : 0), H); return; }
  const rtl = T.dir === "rtl";
  const x = (b) => (rtl ? W - (b / total) * W : (b / total) * W);
  ctx.fillStyle = accent;
  if (!d.segments.length) {
    const w = (d.downloaded / total) * W;
    ctx.fillRect(rtl ? W - w : 0, 0, w, H);
    return;
  }
  for (const s of d.segments) {
    const a = x(s.start), b = x(Math.min(s.pos, s.end + 1));
    ctx.fillRect(Math.min(a, b), 0, Math.abs(b - a), H);
    ctx.fillStyle = css.getPropertyValue("--text");
    ctx.fillRect(a - (rtl ? 1 : 0), 0, 1, H);
    ctx.fillStyle = accent;
  }
}

$("#details").addEventListener("click", (e) => {
  const b = e.target.closest("[data-d]");
  if (!b) return;
  const d = selDownloads()[0];
  if (!d) return;
  ({ open: () => openFile(d), folder: () => invoke("open_folder", { id: d.id }), stop: () => invoke("pause", { id: d.id }), resume: () => resumeOne(d) })[b.dataset.d]();
});

/* ---------- row interaction ---------- */
$("#rows").addEventListener("click", (e) => {
  const tr = e.target.closest("tr.row");
  if (!tr) return;
  const id = tr.dataset.id;
  if (e.ctrlKey || e.metaKey) {
    selected.has(id) ? selected.delete(id) : selected.add(id);
  } else if (e.shiftKey && lastClicked) {
    const ids = visible().map((d) => d.id);
    const [a, b] = [ids.indexOf(lastClicked), ids.indexOf(id)].sort((x, y) => x - y);
    selected.clear();
    ids.slice(a, b + 1).forEach((i) => selected.add(i));
  } else {
    selected.clear();
    selected.add(id);
  }
  lastClicked = id;
  render();
});
$("#rows").addEventListener("dblclick", (e) => {
  const tr = e.target.closest("tr.row");
  if (!tr) return;
  const d = downloads.find((x) => x.id === tr.dataset.id);
  if (!d) return;
  if (d.status === "completed") openFile(d);
  else if (d.status === "downloading" || d.status === "queued") invoke("pause", { id: d.id });
  else resumeOne(d);
});
$("#rows").addEventListener("contextmenu", (e) => {
  e.preventDefault();
  const tr = e.target.closest("tr.row");
  if (!tr) return;
  if (!selected.has(tr.dataset.id)) { selected.clear(); selected.add(tr.dataset.id); render(); }
  const d = downloads.find((x) => x.id === tr.dataset.id);
  const items = [];
  if (d.status === "completed") items.push(["open", T.open_file]);
  items.push(["folder", T.open_folder]);
  if (d.status === "downloading" || d.status === "queued") items.push(["stop", T.stop]);
  if (d.status === "paused" || d.status === "failed") items.push(["resume", d.status === "failed" ? T.retry : T.resume]);
  items.push(["copy", T.copy_url], ["-"], ["delete", T.delete]);
  const m = $("#ctx");
  m.innerHTML = items.map(([k, l]) => (k === "-" ? "<hr>" : `<div data-k="${k}">${esc(l)}</div>`)).join("");
  m.classList.remove("hidden");
  const r = m.getBoundingClientRect();
  m.style.left = Math.min(e.clientX, innerWidth - r.width - 6) + "px";
  m.style.top = Math.min(e.clientY, innerHeight - r.height - 6) + "px";
  m.onclick = (ev) => {
    const k = ev.target.dataset.k;
    m.classList.add("hidden");
    if (k === "open") openFile(d);
    if (k === "folder") invoke("open_folder", { id: d.id });
    if (k === "stop") selDownloads().forEach((x) => invoke("pause", { id: x.id }));
    if (k === "resume") selDownloads().forEach(resumeOne);
    if (k === "copy") Promise.resolve(writeClipboard(d.url)).then(() => toast(T.copy_url + " ✓", "ok", 1500));
    if (k === "delete") deleteDialog();
  };
});
document.addEventListener("click", (e) => { if (!e.target.closest("#ctx")) $("#ctx").classList.add("hidden"); });

/* Copy / cut / paste / select-all in text boxes. Uses the key position
   (e.code), so it works with the Arabic keyboard layout too. */
const readClipboard = () => (TAURI ? invoke("read_clipboard") : navigator.clipboard.readText()).catch(() => "");
const writeClipboard = (t) => (TAURI ? invoke("write_clipboard", { text: t }) : navigator.clipboard.writeText(t));
document.addEventListener("keydown", async (e) => {
  const el = e.target;
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
  if (!(el instanceof HTMLInputElement && /^(text|number|search|url|)$/.test(el.type)) && !(el instanceof HTMLTextAreaElement)) return;
  const sel = () => el.value.slice(el.selectionStart ?? 0, el.selectionEnd ?? 0);
  if (e.code === "KeyV") {
    e.preventDefault();
    const text = (await readClipboard()).replace(/\r?\n/g, " ").trim();
    if (!text) return;
    if (el.type === "number") { el.value = text; }
    else el.setRangeText(text, el.selectionStart ?? el.value.length, el.selectionEnd ?? el.value.length, "end");
    el.dispatchEvent(new Event("input", { bubbles: true }));
  } else if (e.code === "KeyC" && sel()) {
    e.preventDefault(); writeClipboard(sel());
  } else if (e.code === "KeyX" && sel()) {
    e.preventDefault(); writeClipboard(sel());
    el.setRangeText("", el.selectionStart, el.selectionEnd, "end");
    el.dispatchEvent(new Event("input", { bubbles: true }));
  } else if (e.code === "KeyA") {
    e.preventDefault(); el.select();
  }
}, true);
document.addEventListener("keydown", (e) => {
  if (dialogOpen) { if (e.key === "Escape" && !$("#dialog").classList.contains("terms")) closeDialog(); return; }
  if (e.key === "Delete" && selected.size) deleteDialog();
  if (e.code === "KeyA" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); visible().forEach((d) => selected.add(d.id)); render(); }
  if (e.code === "KeyV" && (e.ctrlKey || e.metaKey)) readClipboard().then((t) => /^https?:\/\//i.test(t.trim()) && addUrlDialog(t.trim()));
});

function openFile(d) { invoke("open_file", { id: d.id }).catch((e) => toast(String(e), "bad")); }
function resumeOne(d) {
  if (d.kind === "video" && !toolsReady) { ytdlpDialog(() => invoke("resume", { id: d.id })); return; }
  invoke("resume", { id: d.id });
}

/* ---------- toolbar ---------- */
$("#toolbar").addEventListener("click", (e) => {
  const b = e.target.closest(".tb");
  if (!b || b.disabled) return;
  const a = b.dataset.act;
  if (a === "add") readClipboard().then((t) => addUrlDialog(/^https?:\/\/\S+$/i.test(t.trim()) ? t.trim() : ""));
  if (a === "resume") selDownloads().filter((d) => d.status === "paused" || d.status === "failed").forEach(resumeOne);
  if (a === "stop") selDownloads().forEach((d) => invoke("pause", { id: d.id }));
  if (a === "stop_all") invoke("pause_all");
  if (a === "resume_all") invoke("resume_all");
  if (a === "delete") deleteDialog();
  if (a === "delete_completed") invoke("remove_completed");
  if (a === "video") videoDialog("");
  if (a === "scheduler") schedulerDialog();
  if (a === "options") settingsDialog();
  if (a === "browser") browserDialog();
});

/* ---------- dialogs ---------- */
function showDialog(html, cls = "", onOpen) {
  if (dialogOpen) { dialogQueue.push([html, cls, onOpen]); return; }
  dialogOpen = true;
  const dlg = $("#dialog");
  dlg.className = "dialog " + cls;
  dlg.innerHTML = html;
  $("#overlay").classList.remove("hidden");
  dlg.querySelectorAll("[data-close]").forEach((b) => (b.onclick = closeDialog));
  if (onOpen) onOpen(dlg);
  const f = dlg.querySelector("input[type=text]");
  if (f) { f.focus(); f.select(); }
}
function closeDialog() {
  dialogOpen = false;
  $("#overlay").classList.add("hidden");
  $("#dialog").innerHTML = "";
  const next = dialogQueue.shift();
  if (next) setTimeout(() => showDialog(...next), 50);
}

function blockedDialog(message) {
  showDialog(`<h2>${svgShield()} ${T.blocked_title}</h2><div class="note" style="font-size:14px;color:var(--text);white-space:pre-line">${esc(message)}</div>
  <div class="foot"><button class="btn primary" data-close>${T.ok}</button></div>`, "blocked");
}
function svgShield() { return '<svg viewBox="0 0 24 24" style="color:var(--bad)"><path d="M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z"/><path d="M9 9l6 6M15 9l-6 6"/></svg>'; }

function errorText(err) {
  if (err && typeof err === "object" && "message" in err) return err.message;
  return String(err);
}
function isBlocked(err) { return err && typeof err === "object" && err.kind === "blocked"; }

/* Pages on these sites are videos, not files: they go to the video downloader. */
const VIDEO_SITES = /^https?:\/\/([a-z0-9-]+\.)*(youtube\.com|youtu\.be|youtube-nocookie\.com|facebook\.com|fb\.watch|instagram\.com|tiktok\.com|twitter\.com|x\.com|vimeo\.com|dailymotion\.com|dai\.ly|twitch\.tv|reddit\.com|soundcloud\.com|rumble\.com|bilibili\.com)(\/|$)/i;

function addUrlDialog(prefill) {
  showDialog(`<h2>${T.add_url}</h2>
    <div class="field"><label>${T.enter_url}</label><input type="text" id="u" class="ltr" value="${esc(prefill)}" placeholder="https://"></div>
    <div id="msg" class="muted"></div>
    <div class="foot"><button class="btn" data-close>${T.cancel}</button><button class="btn primary" id="go">${T.next}</button></div>`, "", (dlg) => {
    const go = () => {
      const url = $("#u", dlg).value.trim();
      if (!/^https?:\/\//i.test(url)) { $("#msg", dlg).textContent = T.invalid_url; return; }
      closeDialog();
      if (VIDEO_SITES.test(url)) videoDialog(url, true);
      else fileDialog({ url });
    };
    $("#go", dlg).onclick = go;
    $("#u", dlg).onkeydown = (e) => e.key === "Enter" && go();
  });
}

/* The confirmation window before a download starts. */
function fileDialog(request) {
  showDialog(`<h2>${T.file_info}</h2><div id="fi"><span class="spinner"></span> ${T.checking}</div>
    <div class="foot" id="ff"><button class="btn" data-close>${T.cancel}</button></div>`, "", async (dlg) => {
    try {
      const res = await invoke("inspect", { request });
      const { info, save_dir } = res;
      $("#fi", dlg).innerHTML = `
        <div class="field"><label>${T.file_name}</label><input type="text" id="fn" value="${esc(info.file_name)}"></div>
        <div class="field"><label>${T.save_to}</label><div class="row"><input type="text" id="dir" class="ltr" value="${esc(save_dir)}"><button class="btn" id="br">${T.browse}</button></div></div>
        <div class="info"><div>${T.size}</div><div><span class="ltr">${fmtSize(info.total_size)}</span></div><div>${T.url}</div><div class="ltr">${esc(info.final_url)}</div>
        <div></div><div class="${info.resumable ? "st-completed" : "muted"}">${info.resumable ? T.resumable : T.not_resumable}</div></div>`;
      $("#ff", dlg).innerHTML = `<button class="btn" data-close>${T.cancel}</button><button class="btn" id="later">${T.download_later}</button><button class="btn primary" id="start">${T.start_download}</button>`;
      $("#ff [data-close]", dlg).onclick = closeDialog;
      $("#br", dlg).onclick = () => pickFolder($("#dir", dlg).value).then((p) => p && ($("#dir", dlg).value = p));
      const add = (start) => invoke("add_download", { request, info, saveDir: $("#dir", dlg).value, fileName: $("#fn", dlg).value, start })
        .then(() => { closeDialog(); filter = "all"; render(); })
        .catch((e) => toast(errorText(e), "bad"));
      $("#start", dlg).onclick = () => add(true);
      $("#later", dlg).onclick = () => add(false);
      $("#start", dlg).focus();
    } catch (err) {
      if (isBlocked(err)) { closeDialog(); blockedDialog(errorText(err)); return; }
      if (errorText(err) === "IS_WEBPAGE") { closeDialog(); videoDialog(request.url, true); return; }
      $("#fi", dlg).innerHTML = `<div class="note st-failed">${esc(errorText(err))}</div><div class="info"><div>${T.url}</div><div class="ltr">${esc(request.url)}</div></div>`;
      $("#ff", dlg).innerHTML = `<button class="btn" data-close>${T.close}</button><button class="btn primary" id="rt">${T.retry}</button>`;
      $("#ff [data-close]", dlg).onclick = closeDialog;
      $("#rt", dlg).onclick = () => { closeDialog(); fileDialog(request); };
    }
  });
}

async function pickFolder(current) {
  if (!TAURI) return null;
  try { return await TAURI.dialog.open({ directory: true, defaultPath: current || undefined }); } catch { return null; }
}

let toolsDone = null;
function ytdlpDialog(then) {
  showDialog(`<h2>${T.tools_title}</h2><div class="note" style="font-size:13px">${T.tools_body}</div>
    <div id="ym"></div><div class="bar hidden" id="yb" style="margin-top:8px"><i style="width:0%"></i></div>
    <div class="foot"><button class="btn" data-close>${T.cancel}</button><button class="btn primary" id="yi">${T.ytdlp_install}</button></div>`, "", (dlg) => {
    $("#yi", dlg).onclick = async () => {
      $("#yi", dlg).disabled = true;
      $("#yb", dlg).classList.remove("hidden");
      $("#ym", dlg).innerHTML = `<span class="spinner"></span> ${T.ytdlp_installing}`;
      toolsDone = (p) => {
        const label = p.step === "extract" ? T.tools_extract : p.step === "ffmpeg" ? "ffmpeg" : "yt-dlp";
        const pc = p.total ? (p.done / p.total) * 100 : 100;
        $("#ym", dlg) && ($("#ym", dlg).innerHTML = `<span class="spinner"></span> ${label}: <span class="ltr">${fmtSize(p.done)}${p.total ? " / " + fmtSize(p.total) : ""}</span>`);
        $("#yb i", dlg) && ($("#yb i", dlg).style.width = pc + "%");
      };
      try {
        await invoke("install_video_tools");
        ytdlpInstalled = toolsReady = true;
        toolsDone = null;
        closeDialog();
        toast(T.ytdlp_ok, "ok");
        then && then();
      } catch (e) {
        toolsDone = null;
        $("#ym", dlg).innerHTML = `<span class="st-failed">${esc(errorText(e))}</span>`;
        $("#yi", dlg).disabled = false;
        $("#yi", dlg).textContent = T.retry;
      }
    };
  });
}

const qualityLabel = (h) => `${h}p` + (h >= 2160 ? " · 4K" : h >= 1440 ? " · 2K" : h >= 1080 ? " · Full HD" : h >= 720 ? " · HD" : "");
const STD_HEIGHTS = [2160, 1440, 1080, 720, 480, 360];
function qualityOptions(heights) {
  const hs = heights && heights.length ? heights : STD_HEIGHTS;
  const top = heights && heights.length ? `: ${heights[0]}p` : "";
  return `<option value="best">${T.q_best}${top}</option>` + hs.map((h) => `<option value="${h}">${qualityLabel(h)}</option>`).join("") + `<option value="audio">${T.q_audio}</option>`;
}
function pickDefaultQuality(heights) {
  const want = settings.video_format;
  if (want === "best" || want === "audio" || !heights || !heights.length) return want;
  const h = +want;
  return String(heights.find((x) => x <= h) || heights[heights.length - 1]);
}

function videoDialog(pageUrl, auto = false) {
  showDialog(`<h2>${T.video_title}</h2>
    <div class="field"><label>${T.video_page}</label><input type="text" id="vu" class="ltr" value="${esc(pageUrl)}" placeholder="https://"></div>
    <div class="note">${T.pl_hint}</div>
    <div id="vm"></div>
    <div class="foot"><button class="btn" data-close>${T.cancel}</button><button class="btn primary" id="vn">${T.next}</button></div>`, "", (dlg) => {
    const go = async () => {
      const url = $("#vu", dlg).value.trim();
      const format = settings.video_format;
      if (!/^https?:\/\//i.test(url)) { $("#vm", dlg).textContent = T.invalid_url; return; }
      if (!toolsReady) { closeDialog(); ytdlpDialog(() => videoDialog(url, true)); return; }
      $("#vn", dlg).disabled = true;
      $("#vm", dlg).innerHTML = `<span class="spinner"></span> ${T.pl_reading}`;
      try {
        const probe = await invoke("inspect_video", { pageUrl: url });
        closeDialog();
        if (probe.is_playlist) playlistDialog(url, probe, format);
        else singleVideoDialog(probe.entries[0], probe.heights);
      } catch (err) {
        $("#vn", dlg).disabled = false;
        if (isBlocked(err)) { closeDialog(); blockedDialog(errorText(err)); return; }
        if (errorText(err) === "YTDLP_MISSING") { closeDialog(); ytdlpDialog(() => videoDialog(url, true)); return; }
        $("#vm", dlg).innerHTML = `<span class="st-failed">${T.read_failed}<br><span class="ltr">${esc(errorText(err))}</span></span>`;
      }
    };
    $("#vn", dlg).onclick = go;
    $("#vu", dlg).onkeydown = (e) => e.key === "Enter" && go();
    if (auto) go();
  });
}

async function addVideos(items, format, folder, start) {
  try {
    const n = await invoke("add_videos", { items, format, folder, start });
    filter = "all";
    toast(`${T.added}: ${n}`, "ok", 2500);
  } catch (err) {
    if (isBlocked(err)) blockedDialog(errorText(err));
    else toast(errorText(err), "bad");
  }
}

function singleVideoDialog(entry, heights) {
  showDialog(`<h2>${T.video_title}</h2>
    <div class="info"><div>${T.file_name}</div><div>${esc(entry.title)}</div><div>${T.url}</div><div class="ltr">${esc(entry.url)}</div></div>
    <div class="field"><label>${T.quality}</label><select id="sq">${qualityOptions(heights)}</select></div>
    <div class="foot"><button class="btn" data-close>${T.cancel}</button><button class="btn" id="sl">${T.download_later}</button><button class="btn primary" id="ss">${T.start_download}</button></div>`, "", (dlg) => {
    $("#sq", dlg).value = pickDefaultQuality(heights);
    if (!$("#sq", dlg).value) $("#sq", dlg).value = "best";
    const add = (start) => { const q = $("#sq", dlg).value; closeDialog(); addVideos([{ url: entry.url, title: entry.title }], q, null, start); };
    $("#ss", dlg).onclick = () => add(true);
    $("#sl", dlg).onclick = () => add(false);
  });
}

/* All videos of a playlist with a check box each. */
function playlistDialog(sourceUrl, probe, format) {
  const entries = probe.entries;
  const single = /[?&]v=/.test(sourceUrl);
  const rows = entries.map((e, i) => `<label class="pl-row ${e.blocked ? "blocked" : ""}">
      <input type="checkbox" data-i="${i}" ${e.blocked ? "disabled" : "checked"}>
      <span class="pl-n">${i + 1}</span><span class="pl-t" title="${esc(e.title)}">${esc(e.title)}</span>
      ${e.blocked ? `<span class="pl-b">${T.pl_blocked}</span>` : ""}</label>`).join("");
  showDialog(`<h2>${T.pl_title}</h2>
    <div class="pl-head"><b>${esc(probe.title || T.pl_untitled)}</b><span class="muted">${entries.length} ${T.pl_videos}</span></div>
    <div class="row pl-tools"><button class="btn small" id="pa">${T.pl_all}</button><button class="btn small" id="pn">${T.pl_none}</button>
      <span class="grow"></span><label class="muted" style="margin:0 6px">${T.quality}</label><select id="pq" style="width:auto">${qualityOptions(null)}</select></div>
    <div class="pl-list" id="pl">${rows}</div>
    <label class="check"><input type="checkbox" id="pf" checked> ${T.pl_folder}</label>
    ${entries.some((e) => e.blocked) ? `<div class="note st-failed">${T.pl_blocked_note}</div>` : ""}
    <div class="foot">${single ? `<button class="btn" id="p1">${T.pl_only_this}</button><span class="grow"></span>` : ""}
      <button class="btn" data-close>${T.cancel}</button><button class="btn" id="pl8">${T.download_later}</button><button class="btn primary" id="ps"></button></div>`, "wide", (dlg) => {
    $("#pq", dlg).value = format;
    if (!$("#pq", dlg).value) $("#pq", dlg).value = "best";
    const boxes = [...dlg.querySelectorAll("#pl input[type=checkbox]")];
    const chosen = () => boxes.filter((b) => b.checked && !b.disabled).map((b) => entries[+b.dataset.i]);
    const update = () => {
      const n = chosen().length;
      $("#ps", dlg).textContent = `${T.start_download} (${n})`;
      $("#ps", dlg).disabled = $("#pl8", dlg).disabled = n === 0;
    };
    boxes.forEach((b) => (b.onchange = update));
    $("#pa", dlg).onclick = () => { boxes.forEach((b) => !b.disabled && (b.checked = true)); update(); };
    $("#pn", dlg).onclick = () => { boxes.forEach((b) => (b.checked = false)); update(); };
    const add = (start) => {
      const items = chosen().map((e) => ({ url: e.url, title: e.title }));
      const folder = $("#pf", dlg).checked ? probe.title || null : null;
      const fmt = $("#pq", dlg).value;
      closeDialog();
      addVideos(items, fmt, folder, start);
    };
    $("#ps", dlg).onclick = () => add(true);
    $("#pl8", dlg).onclick = () => add(false);
    if (single) $("#p1", dlg).onclick = () => {
      const v = new URL(sourceUrl).searchParams.get("v");
      const e = entries.find((x) => x.url.includes(v)) || { url: sourceUrl, title: "" };
      const fmt = $("#pq", dlg).value;
      closeDialog();
      addVideos([{ url: e.url.split("&list=")[0], title: e.title }], fmt, null, true);
    };
    update();
  });
}

async function browserDialog() {
  const list = TAURI ? await invoke("list_browsers") : [];
  const buttons = list.length
    ? list.map((b) => `<button class="btn browser-btn" data-b="${b.id}">${esc(b.name)}</button>`).join("")
    : `<div class="note">${T.ext_none}</div>`;
  showDialog(`<h2>${T.ext_title}</h2><p>${T.ext_intro}</p><div class="browser-list">${buttons}</div>
    <div class="foot"><button class="btn" id="eo">${T.ext_folder}</button><span class="grow"></span><button class="btn primary" data-close>${T.close}</button></div>`, "", (dlg) => {
    $("#eo", dlg).onclick = () => invoke("open_extension_folder", { kind: "chromium" }).catch((e) => toast(errorText(e), "bad"));
    dlg.querySelectorAll("[data-b]").forEach((btn) => (btn.onclick = async () => {
      try {
        const r = await invoke("setup_extension", { browser: btn.dataset.b });
        closeDialog();
        extensionStepsDialog(r);
      } catch (e) { toast(errorText(e), "bad"); }
    }));
  });
}

function extensionStepsDialog(r) {
  const steps = r.kind === "firefox" ? T.ext_steps_firefox : T.ext_steps_chromium;
  showDialog(`<h2>${T.ext_title}: ${esc(r.name)}</h2>
    <p>${r.opened ? T.ext_opened : T.ext_open_yourself}</p>
    <ol class="steps">${steps.map((x) => `<li>${x}</li>`).join("")}</ol>
    <div class="field"><label>${T.ext_path}</label><div class="row"><input type="text" class="ltr" readonly value="${esc(r.path)}"><button class="btn" id="ec">${T.ext_copy}</button></div></div>
    <div class="note">${T.ext_copied}</div>
    ${r.kind === "firefox" ? `<div class="note">${T.ext_firefox_note}</div>` : ""}
    <div class="foot"><button class="btn primary" data-close>${T.ok}</button></div>`, "", (dlg) => {
    $("#ec", dlg).onclick = () => Promise.resolve(writeClipboard(r.path)).then(() => toast(T.ext_copy + " ✓", "ok", 1500));
  });
}

function deleteDialog() {
  const s = selDownloads();
  if (!s.length) return;
  showDialog(`<h2>${T.del_title}</h2><p>${T.del_confirm}</p>
    <div class="note">${s.slice(0, 6).map((d) => esc(d.file_name)).join("<br>")}${s.length > 6 ? "<br>…" : ""}</div>
    <label class="check"><input type="checkbox" id="dd"> ${T.del_disk}</label>
    <div class="foot"><button class="btn" data-close>${T.cancel}</button><button class="btn primary" id="dk">${T.delete}</button></div>`, "", (dlg) => {
    $("#dk", dlg).onclick = () => {
      const del = $("#dd", dlg).checked;
      s.forEach((d) => invoke("remove", { id: d.id, deleteFile: del }));
      selected.clear();
      closeDialog();
    };
  });
}

function settingsDialog() {
  const s = settings;
  showDialog(`<h2>${T.settings_title}</h2>
    <div class="field"><label>${T.s_folder}</label><div class="row"><input type="text" id="sd" class="ltr" value="${esc(s.download_dir)}"><button class="btn" id="sb">${T.browse}</button></div></div>
    <label class="check"><input type="checkbox" id="sc" ${s.category_folders ? "checked" : ""}> ${T.s_categories}</label>
    <div class="grid2">
      <div class="field"><label>${T.s_connections}</label><input type="number" id="sn" min="1" max="32" value="${s.connections}"></div>
      <div class="field"><label>${T.s_concurrent}</label><input type="number" id="sm" min="1" max="10" value="${s.max_concurrent}"></div>
      <div class="field"><label>${T.s_speed}</label><input type="number" id="sl" min="0" value="${s.speed_limit_kb}"></div>
      <div class="field"><label>${T.s_video}</label><select id="sv">${qualityOptions(null)}</select></div>
      <div class="field"><label>${T.s_language}</label><select id="sg"><option value="ar">العربية</option><option value="en">English</option></select></div>
    </div>
    <label class="check"><input type="checkbox" id="sa" ${s.ask_before_download ? "checked" : ""}> ${T.s_ask}</label>
    <label class="check"><input type="checkbox" id="st" ${s.close_to_tray ? "checked" : ""}> ${T.s_tray}</label>
    <div class="note">🛡 ${T.filter_on}</div>
    <div class="foot"><button class="btn" data-close>${T.cancel}</button><button class="btn primary" id="ss">${T.save}</button></div>`, "", (dlg) => {
    $("#sv", dlg).value = s.video_format;
    $("#sg", dlg).value = s.language;
    $("#sb", dlg).onclick = () => pickFolder($("#sd", dlg).value).then((p) => p && ($("#sd", dlg).value = p));
    $("#ss", dlg).onclick = async () => {
      const next = { ...s,
        download_dir: $("#sd", dlg).value.trim() || s.download_dir,
        category_folders: $("#sc", dlg).checked,
        connections: +$("#sn", dlg).value || 8,
        max_concurrent: +$("#sm", dlg).value || 3,
        speed_limit_kb: Math.max(0, +$("#sl", dlg).value || 0),
        video_format: $("#sv", dlg).value,
        language: $("#sg", dlg).value,
        ask_before_download: $("#sa", dlg).checked,
        close_to_tray: $("#st", dlg).checked,
      };
      settings = await invoke("save_settings", { settings: next });
      closeDialog();
      if (LANG !== settings.language) { LANG = settings.language; applyLang(); }
    };
  });
}

function schedulerDialog() {
  const sc = settings.scheduler;
  showDialog(`<h2>${T.sched_title}</h2>
    <label class="check"><input type="checkbox" id="ce" ${sc.enabled ? "checked" : ""}> ${T.sched_enable}</label>
    <div class="grid2">
      <div class="field"><label>${T.sched_start}</label><input type="time" id="cs" value="${esc(sc.start_time)}"></div>
      <div class="field"><label>${T.sched_stop}</label><input type="time" id="cp" value="${esc(sc.stop_time)}"></div>
    </div>
    <div class="field"><label>${T.sched_after}</label><select id="ca"><option value="none">${T.sched_none}</option><option value="shutdown">${T.sched_shutdown}</option></select></div>
    <div class="note">${T.sched_note}</div>
    <div class="foot"><button class="btn" data-close>${T.cancel}</button><button class="btn primary" id="cv">${T.save}</button></div>`, "", (dlg) => {
    $("#ca", dlg).value = sc.after_done;
    $("#cv", dlg).onclick = async () => {
      const next = { ...settings, scheduler: { enabled: $("#ce", dlg).checked, start_time: $("#cs", dlg).value || "02:00", stop_time: $("#cp", dlg).value || "", after_done: $("#ca", dlg).value } };
      settings = await invoke("save_settings", { settings: next });
      closeDialog();
    };
  });
}

function termsDialog() {
  showDialog(`<h2>${svgShieldOk()} ${T.terms_title}</h2><div class="body">${T.terms_body}</div>
    <label class="check"><input type="checkbox" id="tc"> <b>${T.terms_check}</b></label>
    <div class="foot"><button class="btn" id="tx">${T.terms_exit}</button><button class="btn primary" id="ta" disabled>${T.terms_accept}</button></div>`, "terms", (dlg) => {
    $("#tc", dlg).onchange = (e) => ($("#ta", dlg).disabled = !e.target.checked);
    $("#tx", dlg).onclick = () => invoke("quit_app");
    $("#ta", dlg).onclick = async () => {
      await invoke("accept_terms");
      settings.accepted_terms = true;
      closeDialog();
      handlePending();
    };
  });
}
function svgShieldOk() { return '<svg viewBox="0 0 24 24" style="color:var(--ok)"><path d="M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z"/><path d="M8.5 12l2.5 2.5 4.5-5"/></svg>'; }

/* ---------- browser requests ---------- */
async function handlePending() {
  if (!settings || !settings.accepted_terms) return;
  const items = await invoke("take_pending");
  for (const p of items) {
    if (p.kind === "video") videoDialog(p.request.page_url || p.request.url, true);
    else fileDialog(p.request);
  }
}

/* ---------- polling ---------- */
async function poll() {
  try {
    const snap = await invoke("snapshot");
    downloads = snap.downloads;
    ytdlpInstalled = snap.ytdlp_installed;
    ffmpegFound = snap.ffmpeg_found;
    toolsReady = snap.tools_ready;
    if (snap.pending > 0 && !dialogOpen) handlePending();
    render();
  } catch (e) { console.error(e); }
  setTimeout(poll, 500);
}

async function init() {
  const info = await invoke("app_info");
  settings = info.settings;
  version = info.version;
  bridgePort = info.bridge_port;
  LANG = settings.language;
  applyLang();
  listen("pending", () => { if (!dialogOpen) handlePending(); });
  listen("blocked", (e) => blockedDialog(e.payload));
  listen("tools_progress", (e) => toolsDone && toolsDone(e.payload));
  listen("scheduler", (e) => {
    if (e.payload === "shutdown") {
      showDialog(`<h2>${T.sched_title}</h2><p>${T.shutdown_soon}</p><div class="foot"><button class="btn primary" id="sx">${T.shutdown_cancel}</button></div>`, "", (dlg) => {
        $("#sx", dlg).onclick = () => { invoke("cancel_shutdown"); closeDialog(); };
      });
    }
  });
  if (!settings.accepted_terms) termsDialog();
  poll();
}
document.addEventListener("contextmenu", (e) => { if (!e.target.closest("input")) e.preventDefault(); });
init();
