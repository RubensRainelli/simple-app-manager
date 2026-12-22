# Simple App Manager — Documentation / Documentazione

**Repository:** [https://github.com/RubensRainelli/simple-app-manager](https://github.com/RubensRainelli/simple-app-manager)  
**License / Licenza:** [Personal and Educational Free License (PEFL v1.0)](https://github.com/RubensRainelli/pefl-license-spec) — Copyright (c) 2026 **Rubens Rainelli**

> 🌐 **Bilingual Hub / Portale Bilingue:** [English](#en) · [Italiano](#it)

---

<a id="en"></a>

## 🇬🇧 Welcome (English)

**Simple App Manager** is a 100% Rust native desktop application (`egui` / `eframe`) built without WebViews, Tauri, or Electron. It makes terminal-first JavaScript runner apps (`npx`, `bunx`, `pnpx`), Python tools (`pip`, `pipx`, `uv`), CLI daemons, and Linux `AppImage` binaries approachable for everyday users—complete with OS menu launchers, web/WebP icons, clean environment sanitization, local URL/token detection, optional 1-click updates, UI scaling (`80%–160%`), and an ultra-low-RAM Linux headless tray daemon.

### Quick Links
- **[User Guide (README)](https://github.com/RubensRainelli/simple-app-manager#english)** — Plain-language installation and everyday usage.
- **[Latest Releases](https://github.com/RubensRainelli/simple-app-manager/releases)** — Pre-built Linux (`AppImage` & `tar.gz`), Windows (`zip`), and macOS Universal (`dmg` & `tar.gz`) binaries.
- **[Architecture (`architecture.md`)](architecture.md)** — Modular Rust crate structure, Linux headless tray daemon, `Condvar` poller, RAM optimizations, and PEFL Clause 3 enforcement.
- **[Launchers & Runners (`launchers-and-runners.md`)](launchers-and-runners.md)** — Version manager discovery, `pip`/`pipx`/`uv` zero-subprocess scanning, canonical `<name>.AppImage` naming, web icons & lossless `.webp`, environment sanitization, and cross-platform launchers.
- **[Process & Port Detection (`process-and-port-detection.md`)](process-and-port-detection.md)** — Unix process groups & child reaper, multi-root AppImage matching, Linux PSS/RSS memory reporting, runtime URL+token detection, and Stop vs Force Kill.
- **[Localization & UI (`i18n-and-ui.md`)](i18n-and-ui.md)** — Compile-time EN/IT localization, UI scaling, top-bar Tray/Min/Quit controls, inline field hints, and cross-platform System Tray / Menu Bar with graceful fallback.
- **[Contributing & CI/CD (`contributing-and-ci.md`)](contributing-and-ci.md)** — Local checks, test suite coverage, and GitHub Actions workflows.
- **[Privacy Policy (`privacy.md`)](privacy.md)** — Zero telemetry, local-only data processing, and optional network requests ([live page](https://rubensrainelli.github.io/simple-app-manager/privacy)).

---

<a id="it"></a>

## 🇮🇹 Benvenuti (Italiano)

**Simple App Manager** è un'applicazione desktop nativa scritta **100% in Rust** (`egui` / `eframe`), senza WebView, Tauri o Electron. Rende semplici per chiunque gli strumenti JavaScript da terminale (`npx`, `bunx`, `pnpx`), le app Python (`pip`, `pipx`, `uv`), i demoni CLI e i file `AppImage` su Linux — aggiungendo lanciatori nel menu di sistema, icone web/`.webp`, pulizia dell'ambiente di avvio, rilevamento URL/token in memoria, aggiornamenti opzionali con un clic, scala UI (`80%–160%`) e un daemon tray Linux ultra-leggero.

### Collegamenti Rapidi
- **[Guida Utente (README)](https://github.com/RubensRainelli/simple-app-manager#italiano)** — Installazione e uso quotidiano spiegati in modo semplice.
- **[Ultime Release](https://github.com/RubensRainelli/simple-app-manager/releases)** — Pacchetti precompilati per Linux (`AppImage` e `tar.gz`), Windows (`zip`) e macOS Universal (`dmg` e `tar.gz`).
- **[Architettura (`architecture.md`)](architecture.md)** — Moduli Rust, daemon tray Linux headless, poller `Condvar`, ottimizzazioni RAM e applicazione della Clausola 3 PEFL.
- **[Launcher e Runner (`launchers-and-runners.md`)](launchers-and-runners.md)** — Ricerca versioni Node/Python (`pip`/`pipx`/`uv`), nomi canonici `<nome>.AppImage`, icone web/`.webp`, sanitizzazione ambiente e launcher multipiattaforma.
- **[Processi e Porte (`process-and-port-detection.md`)](process-and-port-detection.md)** — Process group Unix e reaper, matching multi-root AppImage, RAM PSS/RSS Linux, rilevamento URL+token in memoria e `Stop` vs `Force Kill`.
- **[Multilingua e Interfaccia (`i18n-and-ui.md`)](i18n-and-ui.md)** — Localizzazione EN/IT, scala UI, controlli Tray/Riduci/Esci, mini-spiegazioni contestuali e System Tray / Barra dei Menu con fallback sicuro.
- **[Contribuire e CI/CD (`contributing-and-ci.md`)](contributing-and-ci.md)** — Test locali, regole PEFL e pipeline GitHub Actions.
- **[Informativa sulla Privacy (`privacy.md`)](privacy.md)** — Zero telemetria, elaborazione solo locale e richieste di rete opzionali ([pagina live](https://rubensrainelli.github.io/simple-app-manager/privacy)).
