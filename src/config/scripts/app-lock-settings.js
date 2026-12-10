import { defaultLocale, getErrorMessage, loadLocaleData } from "./setup.js";

if (typeof document !== "undefined" && document.querySelector("#app-lock")) {
  (async () => {
    const rawInvoke = window.__TAURI__?.core?.invoke || window.__TAURI_INTERNALS__?.invoke;
    if (!rawInvoke) return;

    const row = document.querySelector("#app-lock-row");
    const checkbox = document.querySelector("#app-lock");
    const status = document.querySelector("#app-lock-status");
    const copy = await loadLocaleData(defaultLocale).catch(() => ({}));

    const lock = await rawInvoke("get_app_lock_status", {}).catch(() => null);
    if (!lock?.supported && !lock?.enabled) return;
    checkbox.checked = lock.enabled;
    row.classList.remove("hidden");

    checkbox.addEventListener("change", async () => {
      checkbox.disabled = true;
      status.textContent = "";
      try {
        await rawInvoke("set_app_lock", { enabled: checkbox.checked });
      } catch (error) {
        checkbox.checked = !checkbox.checked;
        status.textContent = getErrorMessage(error, copy);
      } finally {
        checkbox.disabled = false;
      }
    });
  })();
}
