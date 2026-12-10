# Securo Client Architecture

This document provides a comprehensive technical overview of the architecture, design decisions, and data flows within **Securo Client** (`securo-client`).

---

## 1. Design Goals & Philosophy

Securo is a modern, self-hosted personal finance platform. The primary goal of `securo-client` is to deliver an authentic, responsive native client on top of Tauri v2 across both desktop (Windows, macOS, Linux) and mobile (Android, iOS) without requiring a completely separate frontend codebase.

### Core Objectives:
1. **Zero Intermediate Infrastructure:** Direct, encrypted communication between the client device and the user's self-hosted server.
2. **Homelab First:** First-class support for self-signed TLS certificates, LAN IP addresses, and private VPN hostnames (Tailscale, WireGuard).
3. **Bypass WebView Network Restrictions:** Overcome desktop and mobile browser sandbox limitations (CORS, mixed content, certificate pinning) via a native Rust networking layer.
4. **Automated Frontend Synchronization:** A repeatable pipeline that ingests, patches, and bundles the official Securo web frontend without manual code divergence.
5. **Native Look & Feel:** Native window chrome on desktop, edge-to-edge system insets on mobile, and hardware-accelerated rendering.

---

## 2. High-Level System Architecture

```mermaid
graph TD
    subgraph Device["Desktop & Mobile Host"]
        subgraph WebViewSandbox["Native WebView Runtime (WebView2 / WebKit / Chromium)"]
            UI["Official Securo UI (React + HashRouter)"]
            CSS["Desktop & Mobile CSS Overrides"]
            Bridge["securo-http-bridge.js (fetch / XHR Interceptor)"]
            SetupUI["Server Setup UI (/config/config.html)"]

            UI -->|"XHR / fetch(/api/*)"| Bridge
        end

        subgraph TauriRuntime["Tauri v2 Rust Core"]
            IPC["Tauri IPC Message Channel"]
            HttpPlugin["tauri-plugin-http (Reqwest + Rustls)"]
            StorePlugin["tauri-plugin-store (Persistent Settings)"]
            Cmds["Rust Commands (commands.rs)"]

            Bridge -->|"IPC Invoke"| HttpPlugin
            Bridge -->|"Get Connection Settings"| Cmds
            Cmds -->|"Read/Write Server URL & TLS flags"| StorePlugin
        end
    end

    subgraph RemoteNetwork["Self-Hosted Network / Homelab"]
        Backend["Securo Backend API (/api/*)"]
    end

    HttpPlugin -->|"Native TCP/TLS Socket (No CORS, Custom Certs)"| Backend
```

---

## 3. The Native HTTP Bridge

### The Problem: WebView Sandbox Limitations
When running single-page applications (SPAs) inside native desktop or mobile WebViews:
- **CORS Enforcements:** WebViews treat requests from local origins (`tauri://localhost` or `http://tauri.localhost`) to remote server endpoints as cross-origin requests. If the remote reverse proxy or server lacks explicit CORS headers, the WebView blocks the request.
- **TLS & Certificate Rejection:** Internal WebViews strictly prohibit network traffic to servers using self-signed SSL/TLS certificates or internal enterprise root CAs.
- **Mixed Content Policies:** WebViews block plain HTTP traffic if the initial asset loader resolves over HTTPS.

### The Solution: Transparent Native Interception
Instead of running requests through the WebView's browser engine, `src-tauri/bridge/http-bridge.js` monkey-patches the global `window.fetch` and `window.XMLHttpRequest` APIs:

```mermaid
sequenceDiagram
    autonumber
    actor User as User
    participant Frontend as React App (UI)
    participant Bridge as http-bridge.js
    participant IPC as Tauri IPC
    participant Rust as Tauri Rust (Reqwest)
    participant Server as Securo Server

    User->>Frontend: Perform Action (e.g. View Accounts)
    Frontend->>Bridge: window.fetch("/api/accounts")
    Bridge->>Bridge: Detects /api/ path & rewrites to Server URL
    Bridge->>IPC: Invoke native HTTP client with TLS settings
    IPC->>Rust: reqwest::Client::send()
    Rust->>Server: Native TLS/TCP HTTP Request
    Server-->>Rust: HTTP 200 OK + JSON Payload
    Rust-->>IPC: Response Stream / Headers / Body
    IPC-->>Bridge: Native Response Wrapped
    Bridge-->>Frontend: Resolves Standard Response Object
    Frontend->>User: Displays Data in UI
```

### Key Capabilities of the Bridge:
- **Universal API Interception:** Automatically intercepts `/api/*`, relative URLs, and explicit matches to the configured server host.
- **Custom Certificate Handling:** If `allow_invalid_certs` is enabled, flags `danger.acceptInvalidCerts: true` and `danger.acceptInvalidHostnames: true` are applied directly to the native socket.
- **Binary & Form Data Handling:** Handles standard JSON, `multipart/form-data`, Blobs, `ArrayBuffer`, and URL-encoded payloads seamlessly.
- **Zero React Code Changes:** The frontend application remains completely agnostic of the bridge; it continues invoking standard `fetch()` or `axios`.

---

## 4. Frontend Ingestion & Adaptation Pipeline

The frontend pipeline enables `securo-client` to stay continuously up-to-date with upstream changes from `securo-finance/securo`.

```mermaid
flowchart LR
    A["securo-finance/securo\n(GitHub Upstream)"] -->|"Sparse Clone"| B[".securo-frontend"]
    B -->|"Transform Router"| C["HashRouter Adaptation"]
    C -->|"Patch Runtime"| D["Optional Chaining Patches"]
    D -->|"Vite Build"| E["Compiled Bundle (.securo-frontend/dist)"]
    E -->|"Stage Dist + Bridge"| F["dist/ (Tauri frontendDist)"]
```

### 1. `prepare-frontend.mjs`
- Performs a sparse clone (`--filter=blob:none --sparse`) of the official Securo repository (supporting optional ref pinning via `SECURO_REF`), pulling only the `frontend/` directory to save bandwidth and disk space.
- Replaces `BrowserRouter` with `HashRouter` inside `App.tsx`.
  > *Why HashRouter?* Desktop and mobile WebViews load local assets via relative file protocols or virtual origins (`http://tauri.localhost`). Using HTML5 history API navigation results in 404 errors when deep-linking or refreshing the view. Hash routing (`/#/accounts`) guarantees route persistence.
- Adjusts Vite configuration (`base: "./"`) so all compiled JS/CSS script tags resolve relative to the WebView asset root.
- Scans and patches runtime optional chaining (`.find(...)` -> `?.find(...)`) on transient financial state arrays to eliminate undefined reference errors during initial state hydration.

### 2. `stage-frontend.mjs`
- Stages the production bundle cleanly into `dist/` (configured as Tauri's `frontendDist`), keeping `src/` clean and free of build artifacts.
- Uses `esbuild` to compile `src-tauri/bridge/http-bridge.js` into an optimized single-file IIFE bundle (`securo-http-bridge.js`).
- Copies local configuration UI (`src/config/`), bootstrap entries (`src/index.html`, `src/bootstrap.js`), and `mobile-overrides.css`.
- Injects safe-area viewport configurations (`viewport-fit=cover`), `mobile-overrides.css`, and the bridge script into `dist/app.html`.

---

## 5. OS Native Integrations

### Desktop Native Runtime & Window Management
On desktop platforms, Tauri leverages the operating system's native WebView engine (Microsoft Edge WebView2 on Windows, WebKitGTK on Linux, and WKWebView on macOS). On startup in `lib.rs`, the desktop shell checks whether a valid `server_url` and `auto_connect` preference have already been saved in local storage:
- If a server URL exists and `auto_connect` is enabled, the main dashboard window (`main`) is presented immediately.
- Otherwise, the application opens the dedicated server configuration window (`config`), guiding the user through initial instance pairing before seamlessly switching to the financial dashboard.

### Android Edge-to-Edge & Safe Area Management
Modern Android devices feature edge-to-edge screens with camera punch-holes, curved corners, and dynamic gesture navigation bars. Rather than applying native padding on Android's root view (which creates unstyled letterboxing), edge-to-edge rendering allows the WebView to span the entire display. The web layout then respects device cutouts dynamically through standard CSS safe-area insets (`env(safe-area-inset-top)`, `env(safe-area-inset-bottom)`) defined in `mobile-overrides.css`.

---

## 6. Server Health Probing & Normalization

When connecting to an instance in `commands.rs`:

1. **URL Normalization:**
   - Trims whitespace and guarantees a protocol scheme (`https://` default if omitted).
   - Validates that no credentials (username/password) or fragment hashes are present in the URL.
   - Cleans trailing slashes and redundant `/api` suffixes to establish a canonical base URL.

2. **Probe Fallback Matrix:**
   To remain compatible with various reverse proxies, custom routing setups, and API versions, the client tests endpoints in order:
   1. `GET {base_url}/api/health`
   2. `GET {base_url}/api/info`
   3. `GET {base_url}/health`
   4. `GET {base_url}/` (Fallback root status probe)

3. **Persistent Storage:**
   Upon receiving a valid HTTP response, the verified URL and TLS parameters are committed to `config.json` via `tauri-plugin-store`.

---

## 7. Multi-Platform Artifact Packaging (`scripts/package-artifacts.mjs`)

The packaging script automatically discovers and standardizes build outputs across platforms:

| Platform | Format | Canonical Artifact Name Pattern |
| :--- | :--- | :--- |
| **Windows** | NSIS Setup EXE | `securo-{version}-windows-{arch}-setup.exe` |
| **Windows** | WiX MSI | `securo-{version}-windows-{arch}.msi` |
| **Android** | APK | `securo-{version}-{abi}-{buildType}.apk` |
| **macOS** *(Future)* | DMG | `securo-{version}-macos-{arch}.dmg` |
| **Linux** *(Future)* | DEB / AppImage | `securo-{version}-linux-{arch}.deb` / `.AppImage` |

All outputs are staged in `artifacts/` alongside a consolidated `SHA256SUMS.txt` cryptographic manifest.

---

## 8. Release Pipeline Architecture (`.github/workflows/release.yml`)

To avoid redundant network clones and frontend compilations across runners, the release workflow builds and stages the web bundle **once** on Linux (`prepare-frontend`) and distributes the immutable `staged-frontend` artifact to all native platform runners:

```mermaid
flowchart TD
    Trigger["Release Trigger\n(Tag v* or workflow_dispatch)"]

    subgraph Stage0["Stage 0: Shared Frontend Build (Once)"]
        PrepJob["prepare-frontend\n(ubuntu-latest)\n- Sparse clone securo\n- Vite build + stage-frontend\n- Upload staged-frontend (dist/)"]
    end

    subgraph BuildJobs["Stage 1: Parallel Native Platform Compilation"]
        WindowsJob["windows Job\n(windows-latest)\n- Download staged-frontend (dist/)\n- rust-cache (windows-x64)\n- tauri build (NSIS .exe & MSI)"]
        AndroidJob["android Matrix\n(ubuntu-22.04 × aarch64 / armv7 / x86_64)\n- Download staged-frontend (dist/)\n- rust-cache per arch & Gradle cache\n- tauri android build & apksigner"]
        MacOSJob["macos Job (Future)\n(macos-latest)\n- Download staged-frontend (dist/)\n- Universal DMG"]
        LinuxJob["linux Job (Future)\n(ubuntu-22.04)\n- Download staged-frontend (dist/)\n- DEB & AppImage"]
    end

    subgraph PublishJob["Stage 2: Consolidation & Distribution"]
        DownloadAll["Download Platform Artifacts\n(pattern: securo-*)"]
        ConsolidateSums["Consolidate SHA256SUMS.txt"]
        GhRelease["softprops/action-gh-release@v2\n(Single Unified GitHub Release)"]
    end

    Trigger --> PrepJob
    PrepJob --> WindowsJob
    PrepJob --> AndroidJob
    PrepJob -.-> MacOSJob
    PrepJob -.-> LinuxJob

    WindowsJob --> DownloadAll
    AndroidJob --> DownloadAll

    DownloadAll --> ConsolidateSums
    ConsolidateSums --> GhRelease
```

---

## 9. In-App Updates (`src-tauri/src/updater.rs`)

On startup (release builds only) the client checks for a newer version in the background and offers it through a native dialog. The configuration screen also has a "Check for updates" button. Failures are silent at startup.

| Platform | Source | Install |
| :--- | :--- | :--- |
| **Windows** | `latest.json` attached to the latest GitHub release | Tauri updater downloads the NSIS/MSI installer, verifies its minisign signature and restarts |
| **Android** | GitHub `releases/latest` API | The APK matching the device ABI is opened in the system browser; Android verifies the signing certificate on install |

The release workflow signs the installers using the `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secrets, and `scripts/generate-update-manifest.mjs` writes `latest.json`. The matching public key lives in `tauri.conf.json`. **Losing the private key means installed clients can no longer auto-update.** Local builds do not need it: updater artifacts are only enabled through `src-tauri/tauri.updater.conf.json`.

---

## 10. Biometric App Lock (`src-tauri/src/app_lock.rs`)

Opt-in lock using **Windows Hello** on Windows and **BiometricPrompt** (with PIN/pattern fallback) on Android. It is enabled in the configuration screen, reachable from the "⚙ App" button on the login and settings pages. Enabling and disabling both require authentication.

- The app starts locked, and locks again after 60 seconds in the background.
- The lock state lives in Rust: `proxy_api_request` refuses requests while locked.
- `bridge/app-lock.js` shows the lock screen and holds API requests until unlock, so the frontend does not see errors.

**Scope:** it protects against someone picking up an unlocked device. It does not encrypt the session stored by the WebView. Passkey (WebAuthn) sign-in is not covered, since it needs support in the upstream Securo backend (see issue #13).
