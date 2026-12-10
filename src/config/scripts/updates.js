import { defaultLocale, formatMessage, getErrorMessage, loadLocaleData } from "./setup.js";

export function describeUpdate(status, copy) {
  if (status?.version) {
    return {
      message: formatMessage(copy.updateAvailable || "Version {version} is available.", status),
      action: formatMessage(copy.installUpdate || "Install {version}", status),
      installable: true,
    };
  }
  return {
    message: formatMessage(copy.upToDate || "You are on the latest version ({currentVersion}).", status || {}),
    action: copy.checkUpdates || "Check for updates",
    installable: false,
  };
}

if (typeof document !== "undefined" && document.querySelector("#update-button")) {
  (async () => {
    const rawInvoke = window.__TAURI__?.core?.invoke || window.__TAURI_INTERNALS__?.invoke;
    const button = document.querySelector("#update-button");
    const status = document.querySelector("#update-status");
    if (!rawInvoke) {
      button.classList.add("hidden");
      return;
    }

    const copy = await loadLocaleData(defaultLocale).catch(() => ({}));
    let installable = false;

    button.addEventListener("click", async () => {
      button.disabled = true;
      try {
        if (installable) {
          status.textContent = copy.installingUpdate || "Downloading update...";
          await rawInvoke("install_update", {});
        } else {
          status.textContent = copy.checkingUpdates || "Checking for updates...";
          const view = describeUpdate(await rawInvoke("check_for_update", {}), copy);
          installable = view.installable;
          status.textContent = view.message;
          button.textContent = view.action;
        }
      } catch (error) {
        status.textContent = getErrorMessage(error, copy);
      } finally {
        button.disabled = false;
      }
    });
  })();
}
