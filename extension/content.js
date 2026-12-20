// Shows a "download this video" button over videos, like the classic
// download managers do.
(() => {
  if (window.__tdVideoButton) return;
  window.__tdVideoButton = true;

  let enabled = false;
  let current = null;
  let hideTimer = null;
  const btn = document.createElement("button");
  btn.className = "td-video-btn";
  btn.innerHTML = '<svg viewBox="0 0 24 24"><path d="M12 4v11M7 10l5 5 5-5M5 20h14"/></svg><span>تحميل هذا الفيديو</span>';

  function place(v) {
    const r = v.getBoundingClientRect();
    if (r.width < 200 || r.height < 120 || r.bottom < 0 || r.top > innerHeight) { hide(); return; }
    btn.style.top = Math.max(4, r.top + 8) + "px";
    btn.style.left = Math.max(4, r.right - btn.offsetWidth - 8) + "px";
  }
  function show(v) {
    if (!enabled) return;
    clearTimeout(hideTimer);
    current = v;
    if (!btn.isConnected) document.documentElement.appendChild(btn);
    btn.style.display = "flex";
    place(v);
  }
  function hide() {
    btn.style.display = "none";
  }
  function hideSoon() {
    clearTimeout(hideTimer);
    hideTimer = setTimeout(hide, 1800);
  }

  btn.addEventListener("mouseenter", () => clearTimeout(hideTimer));
  btn.addEventListener("mouseleave", hideSoon);
  btn.addEventListener("click", (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (!current) return;
    const src = current.currentSrc || current.src || "";
    btn.querySelector("span").textContent = "تم الإرسال ✓";
    chrome.runtime.sendMessage({ type: "video", src, page: location.href }, () => {
      setTimeout(() => { btn.querySelector("span").textContent = "تحميل هذا الفيديو"; hide(); }, 1200);
    });
  });

  document.addEventListener("mouseover", (e) => {
    if (!enabled) return;
    const v = e.target.closest ? e.target.closest("video") : null;
    if (v) show(v);
    else if (current && e.target !== btn && !btn.contains(e.target)) {
      const r = current.getBoundingClientRect();
      if (!(e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom)) hideSoon();
    }
  }, true);
  addEventListener("scroll", () => current && btn.style.display !== "none" && place(current), true);
  addEventListener("resize", () => current && btn.style.display !== "none" && place(current));

  try {
    chrome.runtime.sendMessage({ type: "status", page: location.href }, (res) => {
      if (chrome.runtime.lastError || !res) return;
      enabled = res.alive && res.videoButton && !res.blocked;
    });
  } catch (e) {}
})();
