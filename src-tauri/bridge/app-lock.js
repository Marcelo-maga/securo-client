// Lock screen for the biometric app lock. The real gate is in Rust (`app_lock.rs`); this holds
// API requests until the user unlocks, so the frontend never sees errors it could mistake for
// an expired session.

// Short trips away (file picker, copying a code from another app) should not ask again.
export const RELOCK_AFTER_MS = 60_000;

const COPY = {
  pt: { title: "Securo bloqueado", unlock: "Desbloquear", failed: "Não foi possível confirmar sua identidade." },
  en: { title: "Securo is locked", unlock: "Unlock", failed: "Could not verify your identity." },
};

export function shouldRelock(hiddenAt, now, threshold = RELOCK_AFTER_MS) {
  return hiddenAt !== null && now - hiddenAt >= threshold;
}

export function createAppLock(win, invoke) {
  const doc = win.document;
  const copy = String(win.navigator?.language || "").toLowerCase().startsWith("pt") ? COPY.pt : COPY.en;
  let enabled = false;
  let gate = null;
  let openGate = null;
  let overlay = null;
  let authenticating = false;
  let promptWhenVisible = false;
  let hiddenAt = null;

  function engage() {
    if (!gate) {
      gate = new Promise((resolve) => {
        openGate = resolve;
      });
    }
    showOverlay();
  }

  // Asks once. Cancelling the system prompt fires another visibility change, so retrying
  // automatically would trap the user in a loop; after that the button is the way in.
  function promptOnce() {
    if (doc?.visibilityState === "hidden") {
      promptWhenVisible = true;
      return;
    }
    promptWhenVisible = false;
    unlock();
  }

  function release() {
    overlay?.remove();
    overlay = null;
    openGate?.();
    gate = null;
    openGate = null;
  }

  async function unlock() {
    if (authenticating) return;
    authenticating = true;
    try {
      await invoke("unlock_app");
      release();
    } catch {
      const message = overlay?.querySelector("[data-lock-message]");
      if (message) message.textContent = copy.failed;
    } finally {
      authenticating = false;
    }
  }

  function showOverlay() {
    if (!doc || overlay) return;
    if (!doc.body) {
      doc.addEventListener("DOMContentLoaded", () => gate && showOverlay(), { once: true });
      return;
    }
    overlay = doc.createElement("div");
    overlay.id = "securo-lock";
    overlay.setAttribute("role", "dialog");
    overlay.setAttribute("aria-modal", "true");
    overlay.style.cssText =
      "position:fixed;inset:0;z-index:2147483647;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:16px;background:#0b0f19;color:#f8fafc;font-family:system-ui,sans-serif;pointer-events:auto;";
    const title = doc.createElement("h1");
    title.textContent = copy.title;
    title.style.cssText = "font-size:20px;font-weight:700;margin:0;";
    const message = doc.createElement("p");
    message.setAttribute("data-lock-message", "");
    message.style.cssText = "font-size:14px;color:#94a3b8;margin:0;min-height:20px;";
    const button = doc.createElement("button");
    button.type = "button";
    button.textContent = copy.unlock;
    button.style.cssText =
      "background:#2563eb;color:#fff;border:none;border-radius:10px;padding:12px 28px;font-size:15px;font-weight:600;cursor:pointer;";
    button.addEventListener("click", unlock);
    overlay.append(title, message, button);
    doc.body.appendChild(overlay);
  }

  const ready = Promise.resolve()
    .then(() => (invoke ? invoke("get_app_lock_status") : null))
    .then((status) => {
      enabled = Boolean(status?.enabled);
      if (status?.locked) {
        engage();
        promptOnce();
      }
    })
    .catch(() => {});

  doc?.addEventListener?.("visibilitychange", () => {
    if (doc.visibilityState === "hidden") {
      if (!authenticating) hiddenAt = Date.now();
      return;
    }
    const relock = enabled && shouldRelock(hiddenAt, Date.now());
    hiddenAt = null;
    if (relock) {
      engage();
      // Lock natively before prompting, so a fast unlock cannot be overwritten.
      Promise.resolve(invoke("lock_app"))
        .catch(() => {})
        .then(promptOnce);
    } else if (promptWhenVisible) {
      promptOnce();
    }
  });

  return {
    async whenUnlocked() {
      await ready;
      while (gate) await gate;
    },
  };
}
