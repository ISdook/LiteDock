"use strict";
// Sends JavaScript errors of this page to LiteDock's errors.log (loaded before the other scripts).
(function () {
  const page = location.pathname.includes("tray") ? "tray" : "editor";
  const send = (message, level = "error", source = page) => {
    try {
      window.__TAURI__.core.invoke("log_error", { source, message: String(message).slice(0, 8000), level }).catch(() => {});
    } catch {}
  };
  window.logError = send;
  window.addEventListener("error", (e) => {
    if (!e.message && !e.error) return; // a failed <img> etc.
    const where = e.filename ? ` at ${e.filename.split("/").pop()}:${e.lineno}:${e.colno}` : "";
    send(`${e.message || e.error}${where}${e.error && e.error.stack ? "\n" + e.error.stack : ""}`);
  });
  window.addEventListener("unhandledrejection", (e) => {
    const r = e.reason;
    // Plain strings are errors from LiteDock commands, which the page already shows and logs.
    if (typeof r === "string") return;
    send("unhandled promise rejection: " + ((r && (r.stack || r.message)) || String(r)));
  });
})();
