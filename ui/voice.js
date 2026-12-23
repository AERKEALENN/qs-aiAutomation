(function () {
  const $ = (id) => document.getElementById(id);
  const panel = $("voicePanel");
  const statusEl = $("voiceStatus");
  const hintEl = $("voiceHint");
  const textEl = $("voiceText");
  const detailEl = $("voiceDetail");

  function apply(payload) {
    const p = payload || {};
    document.body.classList.add("is-voice-on");
    if (panel) {
      panel.classList.remove("hidden");
      if (p.tone) panel.dataset.tone = p.tone;
      else delete panel.dataset.tone;
    }
    if (statusEl) statusEl.textContent = p.status || "语音监听中";
    if (hintEl) hintEl.textContent = p.hint || "";
    if (textEl) textEl.textContent = p.text || "";
    if (detailEl) detailEl.textContent = p.detail || "";
  }

  const tauri = window.__TAURI__;
  if (tauri && tauri.event && typeof tauri.event.listen === "function") {
    tauri.event.listen("voice-overlay", (event) => apply(event.payload || {}));
  }
})();
