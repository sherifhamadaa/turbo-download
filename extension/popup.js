(async () => {
  const s = await chrome.storage.local.get({ capture: true, videoButton: true });
  for (const k of ["capture", "videoButton"]) {
    const el = document.getElementById(k);
    el.checked = s[k];
    el.onchange = () => chrome.storage.local.set({ [k]: el.checked });
  }
  const st = document.getElementById("st");
  try {
    const r = await fetch("http://127.0.0.1:47878/ping", { signal: AbortSignal.timeout(900) });
    const j = await r.json();
    st.textContent = "البرنامج شغّال ومتصل (v" + j.version + ")";
    st.className = "st on";
  } catch (e) {
    st.textContent = "البرنامج مقفول: التحميلات هتكمّل في المتصفح عادي. افتح Turbo Download.";
    st.className = "st off";
  }
})();
