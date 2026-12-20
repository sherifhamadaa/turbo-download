// Chrome loads filter.js here; Firefox loads it from the manifest.
if (typeof importScripts === "function") importScripts("filter.js");

const API = "http://127.0.0.1:47878";
const BLOCK_MSG = "تم منع هذا التحميل: المصدر مصنّف كمحتوى إباحي. البرنامج لا يسمح بتحميل هذا النوع من المحتوى.";
const SKIP_EXT = ["jpg", "jpeg", "png", "gif", "webp", "svg", "ico", "bmp", "avif", "html", "htm", "json", "txt", "css", "js"];
// URLs we hand back to Chrome ourselves must not be captured again.
const passThrough = new Set();

async function getSettings() {
  const s = await chrome.storage.local.get({ capture: true, videoButton: true });
  return s;
}

async function appAlive() {
  try {
    const r = await fetch(API + "/ping", { signal: AbortSignal.timeout(900) });
    return r.ok;
  } catch (e) {
    return false;
  }
}

async function cookiesFor(url) {
  try {
    const list = await chrome.cookies.getAll({ url });
    return list.map((c) => `${c.name}=${c.value}`).join("; ");
  } catch (e) {
    return "";
  }
}

async function post(path, body) {
  const r = await fetch(API + path, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  return r.json();
}

function notify(message) {
  chrome.notifications.create({ type: "basic", iconUrl: "icons/icon128.png", title: "Turbo Download", message });
}

function extOf(name) {
  const m = /\.([a-z0-9]{1,8})$/i.exec(name || "");
  return m ? m[1].toLowerCase() : "";
}

function baseName(p) {
  return (p || "").split(/[\\/]/).pop();
}

async function sendFile(url, referer, fileName) {
  const res = await post("/add", {
    url,
    referer: referer || null,
    page_url: referer || null,
    cookies: await cookiesFor(url),
    user_agent: navigator.userAgent,
    file_name: fileName || null,
  });
  if (res.blocked) notify(res.message || BLOCK_MSG);
  return res;
}

chrome.downloads.onCreated.addListener(async (item) => {
  const url = item.finalUrl || item.url;
  if (!/^https?:/i.test(url)) return;

  // Adult content is stopped even when the app is not running.
  if (tdUrlBlocked(url) || tdUrlBlocked(item.referrer) || tdTextBlocked(baseName(item.filename))) {
    chrome.downloads.cancel(item.id).catch(() => {});
    chrome.downloads.erase({ id: item.id }).catch(() => {});
    notify(BLOCK_MSG);
    return;
  }

  if (passThrough.has(url)) {
    passThrough.delete(url);
    return;
  }
  const { capture } = await getSettings();
  if (!capture) return;
  const mime = (item.mime || "").toLowerCase();
  const ext = extOf(baseName(item.filename)) || extOf(new URL(url).pathname);
  if (mime.startsWith("image/") || mime.startsWith("text/") || SKIP_EXT.includes(ext)) return;
  if (!(await appAlive())) return;

  await chrome.downloads.cancel(item.id).catch(() => {});
  chrome.downloads.erase({ id: item.id }).catch(() => {});
  try {
    const res = await sendFile(url, item.referrer, baseName(item.filename));
    if (!res.ok && !res.blocked) throw new Error(res.message || "refused");
  } catch (e) {
    // The app could not take it: give the download back to Chrome.
    passThrough.add(url);
    chrome.downloads.download({ url });
  }
});

function setupMenus() {
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({ id: "td-link", title: "تحميل بـ Turbo Download", contexts: ["link", "video", "audio", "image"] });
    chrome.contextMenus.create({ id: "td-page-video", title: "تحميل فيديو هذه الصفحة بـ Turbo Download", contexts: ["page", "video"] });
  });
}
chrome.runtime.onInstalled.addListener(setupMenus);
chrome.runtime.onStartup.addListener(setupMenus);

async function sendVideoPage(pageUrl) {
  if (tdUrlBlocked(pageUrl)) { notify(BLOCK_MSG); return { ok: false, blocked: true }; }
  if (!(await appAlive())) { notify("شغّل برنامج Turbo Download الأول."); return { ok: false }; }
  const res = await post("/video", { page_url: pageUrl });
  if (res.blocked) notify(res.message || BLOCK_MSG);
  return res;
}

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  const page = info.frameUrl || info.pageUrl || (tab && tab.url);
  if (info.menuItemId === "td-link") {
    const url = info.linkUrl || info.srcUrl;
    if (!url || !/^https?:/i.test(url)) { await sendVideoPage(page); return; }
    if (tdUrlBlocked(url) || tdUrlBlocked(page)) { notify(BLOCK_MSG); return; }
    if (!(await appAlive())) { notify("شغّل برنامج Turbo Download الأول."); return; }
    await sendFile(url, page, null);
  }
  if (info.menuItemId === "td-page-video") await sendVideoPage(page);
});

const DIRECT_VIDEO = /\.(mp4|webm|mkv|mov|m4v|mp3|m4a|ogg)(\?|$)/i;

chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  (async () => {
    if (msg.type === "status") {
      const s = await getSettings();
      reply({ alive: await appAlive(), videoButton: s.videoButton, blocked: tdUrlBlocked(msg.page) || tdUrlBlocked(sender.tab && sender.tab.url) });
      return;
    }
    if (msg.type === "video") {
      const page = msg.page;
      const top = sender.tab && sender.tab.url;
      if (tdUrlBlocked(page) || tdUrlBlocked(top) || tdUrlBlocked(msg.src)) { notify(BLOCK_MSG); reply({ ok: false }); return; }
      if (msg.src && /^https?:/i.test(msg.src) && DIRECT_VIDEO.test(msg.src)) {
        reply(await sendFile(msg.src, page, null));
      } else {
        reply(await sendVideoPage(page));
      }
    }
  })();
  return true;
});
