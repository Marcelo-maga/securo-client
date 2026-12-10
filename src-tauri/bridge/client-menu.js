// The upstream UI knows nothing about the native client, and with auto-connect on the
// configuration screen is never shown. This adds a way back to it from the login and
// settings pages (app lock, update check, server address).

const CLIENT_MENU_ROUTES = /^#\/(login|workspace\/settings|admin)(\/|\?|$)/;

export function isClientMenuRoute(hash) {
  return CLIENT_MENU_ROUTES.test(hash || "");
}

export function installClientMenu(win, invoke) {
  const doc = win.document;
  if (!doc || !invoke || typeof win.addEventListener !== "function") return;
  const portuguese = String(win.navigator?.language || "").toLowerCase().startsWith("pt");
  let button = null;

  function sync() {
    if (!doc.body) return;
    if (!isClientMenuRoute(win.location.hash)) {
      button?.remove();
      button = null;
      return;
    }
    if (button) return;
    button = doc.createElement("button");
    button.type = "button";
    button.textContent = "⚙ App";
    button.setAttribute("aria-label", portuguese ? "Configurações do aplicativo" : "App settings");
    button.style.cssText =
      "position:fixed;right:16px;bottom:calc(16px + env(safe-area-inset-bottom,0px));z-index:9999;background:#2563eb;color:#fff;border:none;border-radius:999px;padding:10px 16px;font:600 13px system-ui,sans-serif;cursor:pointer;box-shadow:0 4px 12px rgba(0,0,0,.25);";
    button.addEventListener("click", () => {
      Promise.resolve(invoke("open_config_window")).catch((error) => console.error(error));
    });
    doc.body.appendChild(button);
  }

  // HashRouter navigates through the History API, which does not fire `hashchange`.
  win.setInterval(sync, 500);
  win.addEventListener("DOMContentLoaded", sync);
}
