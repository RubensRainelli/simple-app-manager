# Privacy Policy / Informativa sulla Privacy

**Effective Date / Data di entrata in vigore:** `2026-12-22`  
**Application / Applicazione:** **Simple App Manager**  
**Repository:** [https://github.com/RubensRainelli/simple-app-manager](https://github.com/RubensRainelli/simple-app-manager)  
**License / Licenza:** [Personal and Educational Free License (PEFL v1.0)](https://github.com/RubensRainelli/pefl-license-spec) — Copyright (c) 2026 **Rubens Rainelli**

> 🌐 **Language / Lingua:** [English](#en) · [Italiano](#it) · [← Back to Docs / Torna alla Docs](index.md)

This Privacy Policy is published in accordance with **Microsoft Windows Package Manager Repository Policy 1.5.1** (`PrivacyUrl`) and applies to all official releases of Simple App Manager on Linux, Windows, and macOS.

---

<a id="en"></a>

## 🇬🇧 Privacy Policy (English)

### 1. Zero Telemetry & No Data Collection

Simple App Manager is built with a **local-first, privacy-by-design** architecture:

- **No telemetry, analytics, or crash reporting:** The application does not collect, measure, or transmit usage statistics, diagnostics, error reports, or behavioral data.
- **No personal data collection:** There are no user accounts, sign-ins, cookies, tracking pixels, advertising IDs, or fingerprinting mechanisms.
- **No publisher or third-party reporting:** No data about you, your device, or the applications you manage is ever sent to Rubens Rainelli or any third-party analytics/data-broker service.

### 2. Local On-Device Data Access & Processing

All core functionality operates strictly on your local computer. To provide app discovery, launcher management, status monitoring, and process control, Simple App Manager accesses the following local information only on your device:

- **Filesystem scanning:** Reads common `AppImage` directories on Linux (`~/Applications`, `~/AppImages`, `~/.local/bin`, `~/Downloads`, `~/Scaricati`, XDG download folder, and any folders you add in **Settings**), JavaScript runner caches and global `node_modules` `package.json` metadata (`npx`, `npm`, `bunx`, `pnpx`), Python package `*.dist-info` metadata (`entry_points.txt`, `METADATA`, `pipx_metadata.json`, `uv-receipt.toml`, plus any optional extra bin folders you configure), and existing OS desktop shortcuts (such as `~/.local/share/applications/` and `~/.local/bin/` wrappers on Linux).
- **Local OS process & TCP port inspection:** Inspects running processes (PID, executable path, command line, CPU usage, and memory usage—using Linux PSS from `/proc/<pid>/smaps_rollup` with RSS fallback) and listening local TCP ports (`/proc/net/tcp` and `/proc/net/tcp6` on Linux or OS equivalents) solely to show running status, identify `localhost` web UIs for **Open in Browser**, and perform **Stop** / **Force Kill** on managed apps.
- **Volatile runtime `stdout`/`stderr` URL & token detection:** For non-terminal apps launched directly by Simple App Manager, the app temporarily scans up to the first **64 KiB / 60 seconds** of `stdout`/`stderr` (ANSI-stripped) to detect one-time local web UI URLs containing access tokens. Detected URLs and tokens are held **strictly in volatile RAM**, are **never written** to `apps.json`, `config.toml`, or log files, and are discarded when the process exits or Simple App Manager closes. *(For apps started externally or inside a terminal emulator, random stdout tokens are not captured—only explicit flags visible in the process command line can be inspected.)*
- **Linux headless tray daemon IPC:** On Linux, when running with the headless tray daemon, communication between the daemon and the on-demand GUI window occurs strictly over a local Unix domain socket at `$XDG_RUNTIME_DIR/simple-app-manager/daemon.sock` (file permissions `0600`, restricted to your user; fallback locations: `<data_dir>/daemon.sock` or `/tmp/simple-app-manager-daemon.sock`). No network port is opened.

### 3. Local Persistence, Retention & User Deletion

Simple App Manager stores only the configuration and catalog data needed to function, exclusively in local files owned by your OS user account:

| Artifact | Purpose |
| --- | --- |
| `config.toml` | Language preference, UI scale (`ui_scale_percent`), tray behavior, startup update-check toggle (`check_self_updates_on_startup`), custom scan folders, and optional local PEFL Clause 3 acceptance timestamp (`pefl_accepted_at`, valid for up to 7 days). |
| `apps.json` | Catalog of discovered and manually added apps, launcher metadata, environment overrides, optional preferred port / target URL, and optional `update_url`. |
| `sequences.json` | User-created sequential multi-app launch workflows. |
| `<slug>.pid` | Temporary runtime PID files used to track managed processes. |
| Local icons | Cached or converted launcher icons (`.webp`, optional `.png` compatibility fallback on Linux, companion `.ico` on Windows, `.icns` inside `.app` bundles on macOS, or `.svg`). |
| OS launchers | Generated desktop shortcuts and wrappers (`.desktop` and shell wrappers on Linux; Start Menu `.lnk` shortcuts and `.cmd`/`.vbs` wrappers on Windows; `~/Applications/*.app` bundles on macOS). |

**Default storage locations:**

- **Linux:**
  - Config: `~/.config/simple-app-manager/` (or `$XDG_CONFIG_HOME/simple-app-manager/`)
  - Data: `~/.local/share/simple-app-manager/` (or `$XDG_DATA_HOME/simple-app-manager/`)
  - Runtime PID files & daemon socket: `$XDG_RUNTIME_DIR/simple-app-manager/` (fallback: `<data_dir>/pids/` and `<data_dir>/daemon.sock`)
  - Launchers & icons: `~/.local/share/applications/`, `~/.local/bin/`, `~/.local/share/icons/simple-app-manager/`
- **Windows:**
  - Config: `%APPDATA%\RubensRainelli\simple-app-manager\config\`
  - Data & PID files: `%LOCALAPPDATA%\RubensRainelli\simple-app-manager\data\`
  - Wrappers & companion icons: `%LOCALAPPDATA%\simple-app-manager\wrappers\`
  - Start Menu shortcuts: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\`
- **macOS:**
  - Config, Data & PID files: `~/Library/Application Support/it.RubensRainelli.simple-app-manager/`
  - Icons: `~/Library/Application Support/simple-app-manager/icons/`
  - App bundles: `~/Applications/*.app`

**Retention & Cleanup:** Data remains on your device indefinitely until you modify or delete it. You can remove any managed app entry or OS launcher directly inside Simple App Manager, and you can perform a complete cleanup at any time by deleting the configuration, data, icon, and launcher paths listed above. No remote copy exists to delete.

### 4. Network Communications (Optional / User-Initiated Only)

Simple App Manager makes network requests only in the following clearly defined cases:

1. **Optional startup update check (toggleable):** When enabled in **Settings** (`check_self_updates_on_startup`), Simple App Manager sends a single unauthenticated `GET` request once per startup to the public GitHub Releases API:
   - `https://api.github.com/repos/RubensRainelli/simple-app-manager/releases/latest`
   - Header: `User-Agent: SimpleAppManager/<version> (https://github.com/RubensRainelli/simple-app-manager)`
   - You can disable this check anytime in **Settings**; when disabled, Simple App Manager performs zero network requests on startup.
2. **Explicit user-initiated actions:**
   - Downloading or updating managed `AppImage` files from a direct URL or GitHub Release URL you provide (or performing a one-click self-update of Simple App Manager's own Linux AppImage).
   - Fetching a custom launcher icon from an `http://` or `https://` URL you explicitly enter.
   - Running manual package updates (`npx`, `bunx`, `pnpx`, `pip`, `pipx`, `uv`) only when you click **Update**.

When you trigger any network request or enable the update check, standard HTTP/TLS transport metadata (such as your IP address, TLS handshake parameters, and the `User-Agent` header) is transmitted directly to the destination server you selected (e.g., GitHub or a user-specified host) and is governed by that server's own privacy policy.

### 5. Third-Party Applications Managed by Simple App Manager

External software, CLI tools, JavaScript packages, Python packages, `AppImage` files, and local or remote web services discovered, updated, or launched through Simple App Manager are developed by independent third parties and have their own licenses and privacy policies. Simple App Manager does not control and is not responsible for the privacy practices of third-party applications.

### 6. Changes to This Policy & Contact

Updates to this Privacy Policy are tracked transparently in this repository's Git history, and the effective date at the top of this document will be updated accordingly.

If you have questions or concerns about privacy, please contact:

- **Author:** Rubens Rainelli
- **Email:** [rubens@rainelli.it](mailto:rubens@rainelli.it)
- **GitHub Issues:** [https://github.com/RubensRainelli/simple-app-manager/issues](https://github.com/RubensRainelli/simple-app-manager/issues)
- **Security Vulnerabilities:** Please see [`SECURITY.md`](https://github.com/RubensRainelli/simple-app-manager/blob/main/SECURITY.md) for private reporting instructions.

---

<a id="it"></a>

## 🇮🇹 Informativa sulla Privacy (Italiano)

### 1. Zero Telemetria e Nessuna Raccolta Dati

Simple App Manager è progettata con un'architettura **locale e privacy-by-design**:

- **Nessuna telemetria, analytics o crash reporting:** L'applicazione non raccoglie, non misura e non trasmette statistiche d'uso, diagnostica, report di errore o dati comportamentali.
- **Nessuna raccolta di dati personali:** Non esistono account utente, login, cookie, pixel di tracciamento, identificatori pubblicitari o meccanismi di profiling/fingerprinting.
- **Nessun invio verso l'autore o terze parti:** Nessun dato relativo a te, al tuo computer o alle app gestite viene mai inviato a Rubens Rainelli o a servizi terzi di analisi dati.

### 2. Accesso ed Elaborazione dei Dati in Locale

Tutte le funzionalità principali operano esclusivamente sul tuo dispositivo. Per rilevare le app, creare i launcher, mostrare lo stato in tempo reale e arrestare i processi, Simple App Manager accede solo localmente a:

- **Scansione del filesystem:** Legge le cartelle comuni degli `AppImage` su Linux (`~/Applications`, `~/AppImages`, `~/.local/bin`, `~/Downloads`, `~/Scaricati`, cartella download XDG e cartelle aggiunte nelle **Impostazioni**), le cache dei runner JavaScript e i metadata `package.json` globali (`npx`, `npm`, `bunx`, `pnpx`), i metadata Python `*.dist-info` (`entry_points.txt`, `METADATA`, `pipx_metadata.json`, `uv-receipt.toml`, più eventuali cartelle bin extra configurate dall'utente) e i collegamenti desktop già presenti sul sistema (come `~/.local/share/applications/` e wrapper in `~/.local/bin/` su Linux).
- **Ispezione locale di processi e porte TCP:** Legge i processi attivi (PID, percorso eseguibile, riga di comando, utilizzo CPU e memoria — usando il PSS su Linux tramite `/proc/<pid>/smaps_rollup` con fallback RSS) e le porte TCP in ascolto in locale (`/proc/net/tcp` e `/proc/net/tcp6` su Linux o equivalenti di sistema) esclusivamente per mostrare lo stato di esecuzione, individuare eventuali interfacce web `localhost` per **Apri nel browser** ed eseguire **Arresta** / **Chiusura forzata** sulle app gestite.
- **Rilevamento URL e token in RAM da `stdout`/`stderr`:** Per le app non da terminale avviate direttamente da Simple App Manager, l'applicazione analizza temporaneamente fino ai primi **64 KiB / 60 secondi** di `stdout`/`stderr` (rimuovendo i codici ANSI) per individuare URL locali con token dinamici di accesso. Tali URL e token restano **esclusivamente in memoria volatile (RAM)**, **non vengono mai scritti** in `apps.json`, `config.toml` o file di log e vengono eliminati alla chiusura del processo o di Simple App Manager. *(Per le app avviate esternamente o in un emulatore di terminale non vengono catturati token casuali da stdout — sono visibili solo eventuali flag espliciti nella riga di comando del processo.)*
- **Socket IPC del daemon tray Linux:** Su Linux, quando è attivo il daemon tray headless, la comunicazione tra daemon e finestra grafica avviene esclusivamente tramite un socket Unix locale in `$XDG_RUNTIME_DIR/simple-app-manager/daemon.sock` (permessi `0600`, limitati al tuo utente; fallback: `<data_dir>/daemon.sock` oppure `/tmp/simple-app-manager-daemon.sock`). Non viene aperta alcuna porta di rete.

### 3. Conservazione Locale, Durata ed Eliminazione da Parte dell'Utente

Simple App Manager salva solo i file locali necessari al proprio funzionamento, appartenenti esclusivamente al tuo account utente:

| File / Artefatto | Scopo |
| --- | --- |
| `config.toml` | Preferenza lingua, scala UI (`ui_scale_percent`), comportamento tray, opzione controllo aggiornamenti all'avvio (`check_self_updates_on_startup`), cartelle personalizzate e timestamp opzionale di accettazione locale PEFL Clausola 3 (`pefl_accepted_at`, valido al massimo 7 giorni). |
| `apps.json` | Catalogo delle app rilevate o aggiunte manualmente, metadati launcher, variabili d'ambiente, eventuale porta/URL preferito e `update_url` opzionale. |
| `sequences.json` | Sequenze di avvio multi-app definite dall'utente. |
| `<slug>.pid` | File PID temporanei usati per tracciare i processi gestiti. |
| Icone locali | Icone salvate o convertite (`.webp`, copia `.png` opzionale di compatibilità su Linux, `.ico` su Windows, `.icns` nei bundle `.app` su macOS, oppure `.svg`). |
| Launcher di sistema | Collegamenti e script wrapper generati (`.desktop` e wrapper shell su Linux; `.lnk` nel Menu Start e wrapper `.cmd`/`.vbs` su Windows; bundle `~/Applications/*.app` su macOS). |

**Percorsi predefiniti di archiviazione:**

- **Linux:**
  - Configurazione: `~/.config/simple-app-manager/` (o `$XDG_CONFIG_HOME/simple-app-manager/`)
  - Dati: `~/.local/share/simple-app-manager/` (o `$XDG_DATA_HOME/simple-app-manager/`)
  - File PID runtime e socket daemon: `$XDG_RUNTIME_DIR/simple-app-manager/` (fallback: `<data_dir>/pids/` e `<data_dir>/daemon.sock`)
  - Launcher e icone: `~/.local/share/applications/`, `~/.local/bin/`, `~/.local/share/icons/simple-app-manager/`
- **Windows:**
  - Configurazione: `%APPDATA%\RubensRainelli\simple-app-manager\config\`
  - Dati e file PID: `%LOCALAPPDATA%\RubensRainelli\simple-app-manager\data\`
  - Wrapper e icone `.ico`: `%LOCALAPPDATA%\simple-app-manager\wrappers\`
  - Collegamenti Menu Start: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\`
- **macOS:**
  - Configurazione, Dati e file PID: `~/Library/Application Support/it.RubensRainelli.simple-app-manager/`
  - Icone: `~/Library/Application Support/simple-app-manager/icons/`
  - Bundle app: `~/Applications/*.app`

**Conservazione e Pulizia:** I dati restano sul tuo dispositivo finché non li modifichi o li elimini. Puoi rimuovere qualsiasi launcher o app direttamente dall'interfaccia e puoi cancellare completamente ogni dato locale eliminando le cartelle di configurazione, dati, icone e launcher elencate sopra. Non esiste alcuna copia remota da rimuovere.

### 4. Comunicazioni di Rete (Solo Opzionali o su Richiesta dell'Utente)

Simple App Manager effettua connessioni di rete esclusivamente nei seguenti casi trasparenti:

1. **Controllo opzionale aggiornamenti all'avvio (disattivabile):** Se abilitato in **Impostazioni** (`check_self_updates_on_startup`), effettua una sola richiesta `GET` non autenticata per avvio verso l'API pubblica di GitHub Releases:
   - `https://api.github.com/repos/RubensRainelli/simple-app-manager/releases/latest`
   - Header: `User-Agent: SimpleAppManager/<versione> (https://github.com/RubensRainelli/simple-app-manager)`
   - Puoi disattivare questo controllo in qualsiasi momento dalle **Impostazioni**; quando è disattivato, non viene effettuata alcuna connessione all'avvio.
2. **Azioni esplicite avviate dall'utente:**
   - Download o aggiornamento di file `AppImage` da URL diretti o GitHub Releases indicati dall'utente (incluso l'eventuale auto-aggiornamento dell'AppImage Linux di Simple App Manager).
   - Scaricamento di un'icona personalizzata da un URL `http://` o `https://` inserito esplicitamente dall'utente.
   - Aggiornamenti manuali dei pacchetti JS/Python (`npx`, `bunx`, `pnpx`, `pip`, `pipx`, `uv`) eseguiti solo quando l'utente clicca **Aggiorna**.

Quando esegui una richiesta di rete o mantieni attivo il controllo aggiornamenti, i normali metadati di trasporto HTTP/TLS (come l'indirizzo IP, i parametri TLS e l'header `User-Agent`) vengono trasmessi direttamente al server di destinazione scelto (ad esempio GitHub o l'host specificato dall'utente) e sono soggetti all'informativa privacy di quel server.

### 5. Applicazioni di Terze Parti Gestite tramite Simple App Manager

I software esterni, gli strumenti CLI, i pacchetti JavaScript e Python, i file `AppImage` e i servizi web rilevati, aggiornati o avviati tramite Simple App Manager appartengono a terze parti indipendenti e sono regolati dalle rispettive licenze e informative sulla privacy. Simple App Manager non controlla né è responsabile delle pratiche di trattamento dati delle applicazioni di terze parti.

### 6. Modifiche all'Informativa e Contatti

Le modifiche a questa Informativa sulla Privacy sono tracciate pubblicamente nella cronologia Git del repository, con aggiornamento della data di entrata in vigore in alto.

Per domande o richieste relative alla privacy:

- **Autore:** Rubens Rainelli
- **Email:** [rubens@rainelli.it](mailto:rubens@rainelli.it)
- **GitHub Issues:** [https://github.com/RubensRainelli/simple-app-manager/issues](https://github.com/RubensRainelli/simple-app-manager/issues)
- **Segnalazioni di sicurezza:** Consulta [`SECURITY.md`](https://github.com/RubensRainelli/simple-app-manager/blob/main/SECURITY.md) per le istruzioni di segnalazione privata.
