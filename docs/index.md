# Simple App Manager — Documentation / Documentazione

**Repository:** [https://github.com/RubensRainelli/simple-app-manager](https://github.com/RubensRainelli/simple-app-manager)  
**License / Licenza:** [Personal and Educational Free License (PEFL v1.0)](https://github.com/RubensRainelli/pefl-license-spec) — Copyright (c) 2026 **Rubens Rainelli**

> 🌐 **Bilingual Hub / Portale Bilingue:** [English](#en) · [Italiano](#it)

---

<a id="en"></a>

## 🇬🇧 Welcome (English)

**Simple App Manager** is a 100% Rust native desktop application (`egui` / `eframe`) built without WebViews, Tauri, or Electron. It makes terminal-first JavaScript runner apps (`npx`, `bunx`, `pnpx`) and Linux `AppImage` binaries approachable for everyday users—complete with OS menu launchers, automatic web UI port detection, optional 1-click updates, and a localized System Tray.

### Quick Links
- **[User Guide (README)](https://github.com/RubensRainelli/simple-app-manager#english)** — Plain-language installation and everyday usage.
- **[Latest Releases](https://github.com/RubensRainelli/simple-app-manager/releases)** — Pre-built Linux (`AppImage` & `tar.gz`), Windows (`zip`), and macOS Universal (`dmg` & `tar.gz`) binaries.
- **[Architecture (`architecture.md`)](architecture.md)** — Modular Rust crate structure, threading model, and PEFL Clause 3 enforcement.
- **[Launchers & Runners (`launchers-and-runners.md`)](launchers-and-runners.md)** — Version manager discovery (`nvm`, `fnm`, `volta`, `bun`, `pnpm`, Homebrew), `_npx` & `package.json` scanning, Linux `.desktop`, Windows `.lnk`, and macOS `.app` bundles.
- **[Process & Port Detection (`process-and-port-detection.md`)](process-and-port-detection.md)** — Process tree tracking, Linux `/proc` socket-inode matching, Windows & macOS `listeners` API, and Stop vs Force Kill.
- **[Localization & UI (`i18n-and-ui.md`)](i18n-and-ui.md)** — Compile-time EN/IT localization, OS locale auto-detection, and cross-platform System Tray / Menu Bar (`ksni` / `tray-icon`) with graceful fallback.
- **[Contributing & CI/CD (`contributing-and-ci.md`)](contributing-and-ci.md)** — Local checks, test suite coverage, and GitHub Actions workflows.

---

<a id="it"></a>

## 🇮🇹 Benvenuti (Italiano)

**Simple App Manager** è un'applicazione desktop nativa scritta **100% in Rust** (`egui` / `eframe`), senza WebView, Tauri o Electron. Rende semplici per chiunque gli strumenti JavaScript avviabili da terminale (`npx`, `bunx`, `pnpx`) e i file `AppImage` su Linux — aggiungendo lanciatori nel menu di sistema, rilevamento automatico della porta web locale, aggiornamenti opzionali con un clic e una System Tray bilingue.

### Collegamenti Rapidi
- **[Guida Utente (README)](https://github.com/RubensRainelli/simple-app-manager#italiano)** — Installazione e uso quotidiano spiegati in modo semplice.
- **[Ultime Release](https://github.com/RubensRainelli/simple-app-manager/releases)** — Pacchetti precompilati per Linux (`AppImage` e `tar.gz`), Windows (`zip`) e macOS Universal (`dmg` e `tar.gz`).
- **[Architettura (`architecture.md`)](architecture.md)** — Moduli Rust, thread di scansione/polling e applicazione della Clausola 3 PEFL.
- **[Launcher e Runner JS (`launchers-and-runners.md`)](launchers-and-runners.md)** — Ricerca di `nvm`, `fnm`, `volta`, `bun`, `pnpm`, Homebrew, scansione `_npx` e `package.json`, `.desktop` Linux, `.lnk` Windows e bundle `.app` macOS.
- **[Processi e Porte (`process-and-port-detection.md`)](process-and-port-detection.md)** — Albero dei processi, mapping socket Linux `/proc`, API `listeners` Windows/macOS, `Stop` vs `Force Kill`.
- **[Multilingua e Interfaccia (`i18n-and-ui.md`)](i18n-and-ui.md)** — Localizzazione EN/IT, rilevamento lingua OS e System Tray / Barra dei Menu con fallback sicuro.
- **[Contribuire e CI/CD (`contributing-and-ci.md`)](contributing-and-ci.md)** — Test locali, regole PEFL e pipeline GitHub Actions.
