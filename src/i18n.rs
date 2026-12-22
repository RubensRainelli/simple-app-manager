/*
 * Personal and Educational Free License (PEF License / PEFL)
 * Version 1.0 - 2026-05-26
 * Copyright (c) 2026 Rubens Rainelli
 *
 * Contact Details:
 *   Email: rubens@rainelli.it
 *   GitHub: https://github.com/RubensRainelli/
 *   Tel: (+39) 342 811 5882
 *
 * Personal and educational free use permitted.
 * Corporate, business or enterprise use prohibited without written authorization and fee.
 * The full license can be found in the LICENSE file.
 */

use crate::models::{AppFilter, Language, LanguagePreference};

/// Detects the active OS locale language, defaulting to English if unknown.
pub fn detect_system_language() -> Language {
    if let Some(locale) = sys_locale::get_locale() {
        return parse_locale_to_language(&locale);
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            if !val.trim().is_empty() {
                return parse_locale_to_language(&val);
            }
        }
    }
    Language::En
}

/// Maps a BCP-47 / POSIX locale string (e.g. `it_IT.UTF-8`, `it-CH`, `en_US`) to `Language`.
pub fn parse_locale_to_language(locale: &str) -> Language {
    let normalized = locale.trim().to_ascii_lowercase();
    let base = normalized.split(['.', '@', '_', '-']).next().unwrap_or("");
    if base == "it" {
        Language::It
    } else {
        Language::En
    }
}

/// Resolves the effective UI & tray language from the user preference.
pub fn resolve_language(pref: LanguagePreference) -> Language {
    match pref {
        LanguagePreference::Auto => detect_system_language(),
        LanguagePreference::En => Language::En,
        LanguagePreference::It => Language::It,
    }
}

/// Exhaustive key enum covering all UI, modal, EULA, and System Tray strings in EN & IT.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextKey {
    AppTitle,
    AppSubtitle,

    // Navigation
    TabApps,
    TabTerminalAndSequences,
    TabAddJs,
    TabAddAppImage,
    TabSettings,
    TabLicense,
    BtnRescan,
    QuickLangToggle,

    // Terminal Programs (CLI) & Sequential Launchers Subtabs
    SubtabTerminalApps,
    SubtabSequences,
    CliSectionTitle,
    CliHint,
    FieldCliCommand,
    CliCommandPlaceholder,
    FieldCliArgs,
    CliArgsPlaceholder,
    FieldRunInTerminal,
    BtnCheckCommand,
    BtnAddCliApp,
    BtnSaveCliApp,
    CliStatusAvailable,
    CliStatusMissing,
    CliEmptyHint,
    ErrCommandRequired,

    SeqSectionTitle,
    SeqHint,
    BtnNewSequence,
    BtnSaveSequence,
    BtnRunSequence,
    BtnStopSequence,
    BtnCreateSeqLauncher,
    BtnRemoveSeqLauncher,
    SeqEmptyHint,
    FieldSeqName,
    SeqNamePlaceholder,
    FieldSeqDescription,
    SeqStepsHeading,
    SeqNoStepsHint,
    SeqPickerHeading,
    PickerSourceCli,
    PickerSourceManagedApps,
    PickerSourceDesktopApps,
    PickerSourceUrl,
    BtnAddStep,
    BtnRefreshDesktopApps,
    FieldWaitDelaySecs,
    FieldWaitPort,
    FieldPortTimeoutSecs,
    FieldSkipIfRunning,
    SeqPickerSearchPlaceholder,
    SeqUrlPlaceholder,
    ErrSequenceNameRequired,
    ErrSequenceStepsRequired,

    // Filters & Search
    SearchPlaceholder,
    FilterAll,
    FilterWithLauncher,
    FilterWithoutLauncher,
    FilterRunning,

    // Empty & Status
    EmptyAppsTitle,
    EmptyAppsHint,
    NoMatchingApps,
    ScanningInProgress,
    TrayUnavailableNotice,
    TrayActiveStatus,
    TrayFallbackStatus,

    // App Cards & Actions
    BadgeRunning,
    BadgeStopped,
    BadgeHasLauncher,
    BadgeNoLauncher,
    BadgeSourceNpx,
    BadgeSourceGlobal,
    BadgeSourceFolder,
    BadgeSourceLauncher,
    BadgeSourceManual,
    BtnLaunch,
    BtnOpenBrowser,
    BtnStop,
    BtnForceKill,
    BtnCreateLauncher,
    BtnEditLauncher,
    BtnUpdate,
    BtnUpdating,
    BtnRemoveApp,
    IconTileTooltip,
    MemoryLabel,
    PortLabel,
    VersionModeLabel,
    VersionDefault,
    VersionLatest,
    VersionPinned,

    // PEFL Startup EULA Gate (Clause 3)
    PeflWindowTitle,
    PeflHeaderTitle,
    PeflHeaderSubtitle,
    PeflPersonalSummary,
    PeflCorporateWarning,
    PeflAuthorAttribution,
    PeflFullTextHeading,
    PeflAcceptCheckbox,
    PeflRememberCheckbox,
    PeflBtnAccept,
    PeflBtnDeclineExit,

    // Launcher Editor Modal
    LauncherModalCreateTitle,
    LauncherModalEditTitle,
    FieldDisplayName,
    FieldDescription,
    FieldCategories,
    FieldExtraArgs,
    FieldWorkingDir,
    FieldCustomIcon,
    FieldCustomPort,
    FieldTargetUrl,
    FieldTargetUrlHint,
    BtnDetectTargetUrl,
    TargetUrlPreviewLabel,
    TargetUrlArgOverrideNote,
    BtnEdit,
    FieldUpdateUrl,
    FieldUpdateUrlHint,
    FieldTerminalMode,
    FieldVersionSpec,
    FieldPinnedVersion,
    BtnBrowse,
    BtnClear,
    BtnSaveLauncher,
    BtnRemoveLauncher,
    BtnCancel,
    LauncherPreviewHeading,

    // Add JS App Modal
    AddJsTitle,
    AddJsSubtitle,
    FieldRunner,
    FieldPackageName,
    FieldPackageHint,
    FieldCreateLauncherNow,
    BtnAddApp,
    RunnerUnavailableWarn,

    // Add / Download AppImage Modal
    AddAppImageTitle,
    AddAppImageSubtitle,
    ModeLocalFile,
    ModeDownloadUrl,
    FieldLocalAppImagePath,
    FieldDownloadUrl,
    FieldDownloadUrlHint,
    FieldTargetFolder,
    BtnDownloadInstall,
    BtnAddLocalAppImage,
    DownloadingLabel,
    MacOsAppImageNote,

    // Settings
    SettingsTitle,
    SectionAppearanceLang,
    FieldLanguagePref,
    LangAuto,
    LangEnglish,
    LangItalian,
    FieldDarkTheme,
    SectionBehavior,
    FieldCloseToTray,
    FieldAutoOpenBrowser,
    SectionAppImageFolders,
    BtnAddFolder,
    ManualFolderPlaceholder,
    BtnRemoveFolder,
    SectionDetectedRunners,
    RunnerReady,
    RunnerMissing,
    BtnSaveSettings,

    // Self-Update (Simple App Manager)
    SectionSelfUpdate,
    FieldCheckSelfUpdates,
    SelfUpdateStartupOnlyNote,
    BtnCheckingUpdates,
    BtnUpdateSelfNow,
    BtnRestartNow,
    BtnOpenReleases,
    SelfUpdateUpToDate,
    SelfUpdateAvailableBanner,
    SelfUpdateReadyRestart,
    SelfUpdateAppImageLabel,
    SelfUpdateNonAppImageNote,

    // Move AppImage Confirmation Modal
    MoveAppImageModalTitle,
    MoveAppImageModalBody,
    MoveAppImageCurrentLabel,
    MoveAppImageTargetLabel,
    BtnMoveAndCreateLauncher,
    BtnKeepAndCreateLauncher,

    // About & License View
    AboutTitle,
    AboutDescription,
    AboutRepoLink,
    AboutPeflSpecLink,
    AboutAuthorLabel,
    AboutContactEmail,
    AboutContactPhone,
    AboutAcceptanceStatus,
    AboutReaffirmLicense,

    // System Tray & Quick App List
    TrayShowWindow,
    TrayHideWindow,
    TrayQuickList,
    TrayHideQuickList,
    TrayRunningSubmenu,
    TrayNoRunningApps,
    TrayOpenInBrowser,
    TrayStopApp,
    TrayRescan,
    TrayQuit,

    QuickListTitle,
    QuickListSearchPlaceholder,
    QuickListOpenFull,
    QuickListSectionSequences,
    QuickListSectionApps,
    QuickListEmpty,
    QuickListFilterAll,
    QuickListFilterRunning,
    QuickListFilterSequences,
    QuickListBtnOpen,
    QuickListFooterHint,

    // Toasts / Feedback
    ErrPackageRequired,
    ErrNameRequired,
    ErrPathRequired,
    ErrUrlRequired,

    // Top-bar window controls
    BtnMinimizeToTray,
    BtnMinimizeWindow,
    BtnQuitApp,
    TooltipMinimizeToTray,
    TooltipMinimizeWindow,
    TooltipQuitApp,

    // UI scaling
    FieldUiScale,
    UiScaleHint,
    BtnResetZoom,

    // Pip apps
    FilterPip,
    TabAddJsOrPip,
    AddModeJs,
    AddModePip,
    PipPackageLabel,
    PipExecutableLabel,
    PipInstallerLabel,
    BtnAddPipApp,
    ErrPipPackageOrExecRequired,
    PipEmptyHint,
    PipDetectedListHeading,
    BtnUseDetectedPip,
    SettingExtraPipDirs,

    // Web icon URL & WebP/PNG fallback
    FieldIconUrlHint,
    BtnFetchIcon,
    IconFetchingStatus,
    IconConvertedWebpNote,
    FieldLinuxPngFallback,
    HintLinuxPngFallback,

    // Environment & inline launcher field mini-explanations
    SectionEnvironment,
    FieldCleanLibraryEnv,
    HintCleanLibraryEnv,
    FieldCustomEnvVars,
    HintCustomEnvVars,
    HintDisplayName,
    HintDescription,
    HintCategories,
    HintExtraArgs,
    HintWorkingDir,
    HintCustomIcon,
    HintCustomPort,
    HintTargetUrl,
    HintVersionSpec,
    HintUpdateUrl,
    HintTerminalMode,
}

/// Returns the localized string for `key` in `lang`.
pub fn t(lang: Language, key: TextKey) -> &'static str {
    match (lang, key) {
        (Language::En, TextKey::AppTitle) => "Simple App Manager",
        (Language::It, TextKey::AppTitle) => "Simple App Manager",
        (Language::En, TextKey::AppSubtitle) => "Launch, organize, and stop npx & AppImage apps without the terminal",
        (Language::It, TextKey::AppSubtitle) => "Avvia, organizza e chiudi app npx e AppImage con un clic, senza terminale",

        (Language::En, TextKey::TabApps) => "My Apps",
        (Language::It, TextKey::TabApps) => "Le Mie App",
        (Language::En, TextKey::TabTerminalAndSequences) => "Terminal & Sequences",
        (Language::It, TextKey::TabTerminalAndSequences) => "Terminale & Sequenze",
        (Language::En, TextKey::TabAddJs) => "+ Add JS App",
        (Language::It, TextKey::TabAddJs) => "+ Aggiungi App JS",
        (Language::En, TextKey::TabAddAppImage) => "+ Add AppImage",
        (Language::It, TextKey::TabAddAppImage) => "+ Aggiungi AppImage",
        (Language::En, TextKey::TabSettings) => "Settings",
        (Language::It, TextKey::TabSettings) => "Impostazioni",
        (Language::En, TextKey::TabLicense) => "PEFL License",
        (Language::It, TextKey::TabLicense) => "Licenza PEFL",
        (Language::En, TextKey::BtnRescan) => "Rescan",
        (Language::It, TextKey::BtnRescan) => "Aggiorna lista",
        (Language::En, TextKey::QuickLangToggle) => "EN / IT",
        (Language::It, TextKey::QuickLangToggle) => "IT / EN",

        // Terminal Programs (CLI) & Sequential Launchers
        (Language::En, TextKey::SubtabTerminalApps) => "Terminal Programs (CLI)",
        (Language::It, TextKey::SubtabTerminalApps) => "Programmi da Terminale (CLI)",
        (Language::En, TextKey::SubtabSequences) => "Sequential Launchers",
        (Language::It, TextKey::SubtabSequences) => "Launcher Sequenziali",

        (Language::En, TextKey::CliSectionTitle) => "Terminal & Background CLI Programs",
        (Language::It, TextKey::CliSectionTitle) => "Programmi da Terminale e Servizi CLI",
        (Language::En, TextKey::CliHint) => "Verify whether command-line tools or daemons (like lemond, ollama, llama-server) exist on your system and start, monitor, or stop them without cluttering My Apps.",
        (Language::It, TextKey::CliHint) => "Verifica se programmi o demoni da terminale (come lemond, ollama, llama-server) sono installati sul sistema e avviali, monitorali o chiudili senza affollare Le Mie App.",
        (Language::En, TextKey::FieldCliCommand) => "Command or Executable Path",
        (Language::It, TextKey::FieldCliCommand) => "Comando o Percorso Eseguibile",
        (Language::En, TextKey::CliCommandPlaceholder) => "e.g. lemond or /usr/local/bin/lemond",
        (Language::It, TextKey::CliCommandPlaceholder) => "es. lemond oppure /usr/local/bin/lemond",
        (Language::En, TextKey::FieldCliArgs) => "Command Arguments",
        (Language::It, TextKey::FieldCliArgs) => "Argomenti Comando",
        (Language::En, TextKey::CliArgsPlaceholder) => "e.g. serve --port 8000",
        (Language::It, TextKey::CliArgsPlaceholder) => "es. serve --port 8000",
        (Language::En, TextKey::FieldRunInTerminal) => "Open inside a visible terminal window",
        (Language::It, TextKey::FieldRunInTerminal) => "Avvia dentro una finestra di terminale visibile",
        (Language::En, TextKey::BtnCheckCommand) => "Verify",
        (Language::It, TextKey::BtnCheckCommand) => "Verifica",
        (Language::En, TextKey::BtnAddCliApp) => "Add Terminal Program",
        (Language::It, TextKey::BtnAddCliApp) => "Aggiungi Programma CLI",
        (Language::En, TextKey::BtnSaveCliApp) => "Save Changes",
        (Language::It, TextKey::BtnSaveCliApp) => "Salva Modifiche",
        (Language::En, TextKey::CliStatusAvailable) => "Installed",
        (Language::It, TextKey::CliStatusAvailable) => "Installato",
        (Language::En, TextKey::CliStatusMissing) => "Missing",
        (Language::It, TextKey::CliStatusMissing) => "Non trovato",
        (Language::En, TextKey::CliEmptyHint) => "No terminal CLI programs added yet. Add a daemon like lemond above to verify and manage it here.",
        (Language::It, TextKey::CliEmptyHint) => "Nessun programma da terminale ancora aggiunto. Aggiungi un comando come lemond qui sopra per verificarlo e gestirlo.",
        (Language::En, TextKey::ErrCommandRequired) => "Please enter a command name or executable path.",
        (Language::It, TextKey::ErrCommandRequired) => "Inserisci un comando o il percorso dell'eseguibile.",

        (Language::En, TextKey::SeqSectionTitle) => "Sequential App Launchers",
        (Language::It, TextKey::SeqSectionTitle) => "Launcher Sequenziali",
        (Language::En, TextKey::SeqHint) => "Chain multiple programs in order with a picker (e.g. start lemond -> wait for port 8000 -> open Web UI or Lemonade Desktop) and optionally create a single OS launcher icon.",
        (Language::It, TextKey::SeqHint) => "Collega più programmi in sequenza tramite il picker (es. avvia lemond -> attendi porta 8000 -> apri Web UI o app desktop) con possibilità di creare un launcher di sistema dedicato.",
        (Language::En, TextKey::BtnNewSequence) => "+ New Sequence",
        (Language::It, TextKey::BtnNewSequence) => "+ Nuova Sequenza",
        (Language::En, TextKey::BtnSaveSequence) => "Save Sequence",
        (Language::It, TextKey::BtnSaveSequence) => "Salva Sequenza",
        (Language::En, TextKey::BtnRunSequence) => "Run Sequence",
        (Language::It, TextKey::BtnRunSequence) => "Avvia Sequenza",
        (Language::En, TextKey::BtnStopSequence) => "Stop Sequence Apps",
        (Language::It, TextKey::BtnStopSequence) => "Arresta App Sequenza",
        (Language::En, TextKey::BtnCreateSeqLauncher) => "Create OS Launcher",
        (Language::It, TextKey::BtnCreateSeqLauncher) => "Crea Launcher Sistema",
        (Language::En, TextKey::BtnRemoveSeqLauncher) => "Remove OS Launcher",
        (Language::It, TextKey::BtnRemoveSeqLauncher) => "Rimuovi Launcher",
        (Language::En, TextKey::SeqEmptyHint) => "No launch sequences created yet. Click '+ New Sequence' to pick apps that should start one after another.",
        (Language::It, TextKey::SeqEmptyHint) => "Nessuna sequenza creata. Clicca '+ Nuova Sequenza' per scegliere dal picker le app da avviare una dopo l'altra.",
        (Language::En, TextKey::FieldSeqName) => "Sequence Name",
        (Language::It, TextKey::FieldSeqName) => "Nome Sequenza",
        (Language::En, TextKey::SeqNamePlaceholder) => "e.g. Lemonade AI Suite",
        (Language::It, TextKey::SeqNamePlaceholder) => "es. Lemonade AI Suite",
        (Language::En, TextKey::FieldSeqDescription) => "Description",
        (Language::It, TextKey::FieldSeqDescription) => "Descrizione",
        (Language::En, TextKey::SeqStepsHeading) => "Launch Order (executed top to bottom)",
        (Language::It, TextKey::SeqStepsHeading) => "Ordine di Avvio (eseguito dall'alto verso il basso)",
        (Language::En, TextKey::SeqNoStepsHint) => "No steps yet. Add programs, desktop apps, or URLs from the picker below.",
        (Language::It, TextKey::SeqNoStepsHint) => "Nessuno step ancora aggiunto. Seleziona programmi CLI, app gestite, app desktop o URL dal picker qui sotto.",
        (Language::En, TextKey::SeqPickerHeading) => "App Picker — Pick What Runs Next",
        (Language::It, TextKey::SeqPickerHeading) => "Picker Applicazioni — Scegli cosa avviare dopo",
        (Language::En, TextKey::PickerSourceCli) => "Terminal CLI",
        (Language::It, TextKey::PickerSourceCli) => "Programmi CLI",
        (Language::En, TextKey::PickerSourceManagedApps) => "My Apps",
        (Language::It, TextKey::PickerSourceManagedApps) => "Le Mie App",
        (Language::En, TextKey::PickerSourceDesktopApps) => "System Desktop Apps",
        (Language::It, TextKey::PickerSourceDesktopApps) => "App di Sistema",
        (Language::En, TextKey::PickerSourceUrl) => "Web URL",
        (Language::It, TextKey::PickerSourceUrl) => "URL Web",
        (Language::En, TextKey::BtnAddStep) => "+ Add Step",
        (Language::It, TextKey::BtnAddStep) => "+ Aggiungi Step",
        (Language::En, TextKey::BtnRefreshDesktopApps) => "Refresh List",
        (Language::It, TextKey::BtnRefreshDesktopApps) => "Ricarica Lista",
        (Language::En, TextKey::FieldWaitDelaySecs) => "Delay after (s):",
        (Language::It, TextKey::FieldWaitDelaySecs) => "Attesa dopo (s):",
        (Language::En, TextKey::FieldWaitPort) => "Wait TCP port:",
        (Language::It, TextKey::FieldWaitPort) => "Attendi porta TCP:",
        (Language::En, TextKey::FieldPortTimeoutSecs) => "Port timeout (s):",
        (Language::It, TextKey::FieldPortTimeoutSecs) => "Timeout porta (s):",
        (Language::En, TextKey::FieldSkipIfRunning) => "Skip if already running",
        (Language::It, TextKey::FieldSkipIfRunning) => "Salta se già avviato",
        (Language::En, TextKey::SeqPickerSearchPlaceholder) => "Filter picker list...",
        (Language::It, TextKey::SeqPickerSearchPlaceholder) => "Filtra applicazioni...",
        (Language::En, TextKey::SeqUrlPlaceholder) => "http://localhost:8000",
        (Language::It, TextKey::SeqUrlPlaceholder) => "http://localhost:8000",
        (Language::En, TextKey::ErrSequenceNameRequired) => "Please enter a name for the sequence.",
        (Language::It, TextKey::ErrSequenceNameRequired) => "Inserisci un nome per la sequenza.",
        (Language::En, TextKey::ErrSequenceStepsRequired) => "Add at least one step to the sequence.",
        (Language::It, TextKey::ErrSequenceStepsRequired) => "Aggiungi almeno uno step alla sequenza.",

        (Language::En, TextKey::SearchPlaceholder) => "Search apps by name, package, or folder...",
        (Language::It, TextKey::SearchPlaceholder) => "Cerca app per nome, pacchetto o cartella...",
        (Language::En, TextKey::FilterAll) => "All",
        (Language::It, TextKey::FilterAll) => "Tutti",
        (Language::En, TextKey::FilterWithLauncher) => "With Launcher",
        (Language::It, TextKey::FilterWithLauncher) => "Con Launcher",
        (Language::En, TextKey::FilterWithoutLauncher) => "Without Launcher",
        (Language::It, TextKey::FilterWithoutLauncher) => "Senza Launcher",
        (Language::En, TextKey::FilterRunning) => "Running",
        (Language::It, TextKey::FilterRunning) => "In Esecuzione",

        (Language::En, TextKey::EmptyAppsTitle) => "No apps found yet",
        (Language::It, TextKey::EmptyAppsTitle) => "Nessuna app trovata al momento",
        (Language::En, TextKey::EmptyAppsHint) => "Use '+ Add JS App' for npx/bunx/pnpx tools, '+ Add AppImage' to install an AppImage, or add a folder in Settings.",
        (Language::It, TextKey::EmptyAppsHint) => "Usa '+ Aggiungi App JS' per strumenti npx/bunx/pnpx, '+ Aggiungi AppImage' per installare un AppImage, oppure aggiungi una cartella nelle Impostazioni.",
        (Language::En, TextKey::NoMatchingApps) => "No apps match the current search or filter.",
        (Language::It, TextKey::NoMatchingApps) => "Nessuna app corrisponde alla ricerca o al filtro selezionato.",
        (Language::En, TextKey::ScanningInProgress) => "Scanning folders and JS runners...",
        (Language::It, TextKey::ScanningInProgress) => "Scansione cartelle e runner JS in corso...",
        (Language::En, TextKey::TrayUnavailableNotice) => "System tray icon is unavailable on this desktop session. The app will close normally when you close the window.",
        (Language::It, TextKey::TrayUnavailableNotice) => "L'icona nella barra di sistema non è disponibile in questa sessione. Chiudendo la finestra l'app terminerà normalmente.",
        (Language::En, TextKey::TrayActiveStatus) => "System tray icon active",
        (Language::It, TextKey::TrayActiveStatus) => "Icona nella barra di sistema attiva",
        (Language::En, TextKey::TrayFallbackStatus) => "Tray unavailable (safe fallback active)",
        (Language::It, TextKey::TrayFallbackStatus) => "Tray non disponibile (modalità fallback attiva)",

        (Language::En, TextKey::BadgeRunning) => "Running",
        (Language::It, TextKey::BadgeRunning) => "In Esecuzione",
        (Language::En, TextKey::BadgeStopped) => "Ready",
        (Language::It, TextKey::BadgeStopped) => "Pronta",
        (Language::En, TextKey::BadgeHasLauncher) => "In System Menu",
        (Language::It, TextKey::BadgeHasLauncher) => "Nel Menu di Sistema",
        (Language::En, TextKey::BadgeNoLauncher) => "No Launcher",
        (Language::It, TextKey::BadgeNoLauncher) => "Senza Launcher",
        (Language::En, TextKey::BadgeSourceNpx) => "npx cache",
        (Language::It, TextKey::BadgeSourceNpx) => "cache npx",
        (Language::En, TextKey::BadgeSourceGlobal) => "global pkg",
        (Language::It, TextKey::BadgeSourceGlobal) => "pacchetto globale",
        (Language::En, TextKey::BadgeSourceFolder) => "folder scan",
        (Language::It, TextKey::BadgeSourceFolder) => "cartella locale",
        (Language::En, TextKey::BadgeSourceLauncher) => "system launcher",
        (Language::It, TextKey::BadgeSourceLauncher) => "launcher di sistema",
        (Language::En, TextKey::BadgeSourceManual) => "added manually",
        (Language::It, TextKey::BadgeSourceManual) => "aggiunta manuale",

        (Language::En, TextKey::BtnLaunch) => "Launch",
        (Language::It, TextKey::BtnLaunch) => "Avvia",
        (Language::En, TextKey::BtnOpenBrowser) => "Open in Browser",
        (Language::It, TextKey::BtnOpenBrowser) => "Apri nel browser",
        (Language::En, TextKey::BtnStop) => "Stop",
        (Language::It, TextKey::BtnStop) => "Arresta",
        (Language::En, TextKey::BtnForceKill) => "Force Kill",
        (Language::It, TextKey::BtnForceKill) => "Chiusura forzata",
        (Language::En, TextKey::BtnCreateLauncher) => "Create Launcher",
        (Language::It, TextKey::BtnCreateLauncher) => "Crea Launcher",
        (Language::En, TextKey::BtnEditLauncher) => "Edit Launcher",
        (Language::It, TextKey::BtnEditLauncher) => "Modifica Launcher",
        (Language::En, TextKey::BtnUpdate) => "Update",
        (Language::It, TextKey::BtnUpdate) => "Aggiorna",
        (Language::En, TextKey::BtnUpdating) => "Updating...",
        (Language::It, TextKey::BtnUpdating) => "Aggiornamento...",
        (Language::En, TextKey::BtnRemoveApp) => "Remove",
        (Language::It, TextKey::BtnRemoveApp) => "Rimuovi",
        (Language::En, TextKey::IconTileTooltip) => "Click to edit launcher & icon",
        (Language::It, TextKey::IconTileTooltip) => "Clicca per modificare launcher e icona",
        (Language::En, TextKey::MemoryLabel) => "RAM",
        (Language::It, TextKey::MemoryLabel) => "RAM",
        (Language::En, TextKey::PortLabel) => "Local Web UI",
        (Language::It, TextKey::PortLabel) => "Web UI locale",
        (Language::En, TextKey::VersionModeLabel) => "Version mode",
        (Language::It, TextKey::VersionModeLabel) => "Modalità versione",
        (Language::En, TextKey::VersionDefault) => "Default (use installed/cached)",
        (Language::It, TextKey::VersionDefault) => "Predefinita (usa versione locale/cache)",
        (Language::En, TextKey::VersionLatest) => "Always latest (@latest)",
        (Language::It, TextKey::VersionLatest) => "Sempre più recente (@latest)",
        (Language::En, TextKey::VersionPinned) => "Pinned version",
        (Language::It, TextKey::VersionPinned) => "Versione fissata",

        (Language::En, TextKey::PeflWindowTitle) => "Simple App Manager — PEFL v1.0 License Agreement",
        (Language::It, TextKey::PeflWindowTitle) => "Simple App Manager — Accettazione Licenza PEFL v1.0",
        (Language::En, TextKey::PeflHeaderTitle) => "Personal and Educational Free License (PEFL v1.0)",
        (Language::It, TextKey::PeflHeaderTitle) => "Personal and Educational Free License (PEFL v1.0)",
        (Language::En, TextKey::PeflHeaderSubtitle) => "Please review and explicitly accept the license before using Simple App Manager (PEFL Clause 3).",
        (Language::It, TextKey::PeflHeaderSubtitle) => "Leggi e approva esplicitamente la licenza prima di utilizzare Simple App Manager (Clausola 3 PEFL).",
        (Language::En, TextKey::PeflPersonalSummary) => "FREE for Personal, Domestic, Educational, Academic & Non-Profit/Third-Sector use.",
        (Language::It, TextKey::PeflPersonalSummary) => "GRATUITA per uso Privato, Domestico, Didattico, Accademico ed Enti del Terzo Settore / No-Profit.",
        (Language::En, TextKey::PeflCorporateWarning) => "PROHIBITED for Corporate, Business, Enterprise, or Religious Organization use without written authorization and fee.",
        (Language::It, TextKey::PeflCorporateWarning) => "VIETATA per uso Aziendale, Professionale, Business o da parte di Enti di Culto senza autorizzazione scritta e fee.",
        (Language::En, TextKey::PeflAuthorAttribution) => "Author: Rubens Rainelli — rubens@rainelli.it — https://github.com/RubensRainelli/",
        (Language::It, TextKey::PeflAuthorAttribution) => "Autore: Rubens Rainelli — rubens@rainelli.it — https://github.com/RubensRainelli/",
        (Language::En, TextKey::PeflFullTextHeading) => "Full Verbatim License Text (LICENSE):",
        (Language::It, TextKey::PeflFullTextHeading) => "Testo Integrale della Licenza (LICENSE.it):",
        (Language::En, TextKey::PeflAcceptCheckbox) => "I have read and agree to the Personal and Educational Free License (PEFL v1.0), and confirm my use complies with its terms.",
        (Language::It, TextKey::PeflAcceptCheckbox) => "Ho letto e accetto integralmente la Personal and Educational Free License (PEFL v1.0) e confermo che il mio utilizzo rispetta i termini.",
        (Language::En, TextKey::PeflRememberCheckbox) => "Remember my acceptance locally for 7 days (PEFL Clause 3)",
        (Language::It, TextKey::PeflRememberCheckbox) => "Ricorda la mia accettazione in locale per 7 giorni (Clausola 3 PEFL)",
        (Language::En, TextKey::PeflBtnAccept) => "Accept & Continue",
        (Language::It, TextKey::PeflBtnAccept) => "Accetta e Continua",
        (Language::En, TextKey::PeflBtnDeclineExit) => "Decline & Exit",
        (Language::It, TextKey::PeflBtnDeclineExit) => "Rifiuta ed Esci",

        (Language::En, TextKey::LauncherModalCreateTitle) => "Create System Launcher",
        (Language::It, TextKey::LauncherModalCreateTitle) => "Crea Launcher di Sistema",
        (Language::En, TextKey::LauncherModalEditTitle) => "Edit System Launcher & Options",
        (Language::It, TextKey::LauncherModalEditTitle) => "Modifica Launcher e Opzioni",
        (Language::En, TextKey::FieldDisplayName) => "Display Name",
        (Language::It, TextKey::FieldDisplayName) => "Nome visualizzato",
        (Language::En, TextKey::FieldDescription) => "Short Description",
        (Language::It, TextKey::FieldDescription) => "Descrizione breve",
        (Language::En, TextKey::FieldCategories) => "Menu Categories (comma-separated)",
        (Language::It, TextKey::FieldCategories) => "Categorie menu (separate da virgola)",
        (Language::En, TextKey::FieldExtraArgs) => "Extra Arguments (optional)",
        (Language::It, TextKey::FieldExtraArgs) => "Argomenti extra (opzionale)",
        (Language::En, TextKey::FieldWorkingDir) => "Working Folder (optional)",
        (Language::It, TextKey::FieldWorkingDir) => "Cartella di lavoro (opzionale)",
        (Language::En, TextKey::FieldCustomIcon) => "Custom Icon (.png/.svg/.ico/.jpg/.webp, optional)",
        (Language::It, TextKey::FieldCustomIcon) => "Icona personalizzata (.png/.svg/.ico/.jpg/.webp, opzionale)",
        (Language::En, TextKey::FieldCustomPort) => "Preferred Local Port (optional, e.g. 3000)",
        (Language::It, TextKey::FieldCustomPort) => "Porta locale preferita (opzionale, es. 3000)",
        (Language::En, TextKey::FieldTargetUrl) => "Target URL or path (optional)",
        (Language::It, TextKey::FieldTargetUrl) => "Link o percorso di destinazione (opzionale)",
        (Language::En, TextKey::FieldTargetUrlHint) => "e.g. http://localhost:13305/lemonade or /lemonade",
        (Language::It, TextKey::FieldTargetUrlHint) => "es. http://localhost:13305/lemonade oppure /lemonade",
        (Language::En, TextKey::BtnDetectTargetUrl) => "Detect Port / URL",
        (Language::It, TextKey::BtnDetectTargetUrl) => "Rileva porta / link",
        (Language::En, TextKey::TargetUrlPreviewLabel) => "Effective URL",
        (Language::It, TextKey::TargetUrlPreviewLabel) => "Link effettivo",
        (Language::En, TextKey::TargetUrlArgOverrideNote) => "port overridden by CLI args",
        (Language::It, TextKey::TargetUrlArgOverrideNote) => "porta sovrascritta dagli argomenti",
        (Language::En, TextKey::BtnEdit) => "Edit",
        (Language::It, TextKey::BtnEdit) => "Modifica",
        (Language::En, TextKey::FieldUpdateUrl) => "Optional AppImage Update Link",
        (Language::It, TextKey::FieldUpdateUrl) => "Link opzionale per aggiornamento AppImage",
        (Language::En, TextKey::FieldUpdateUrlHint) => "Direct .AppImage URL or GitHub repository / releases URL",
        (Language::It, TextKey::FieldUpdateUrlHint) => "URL diretto a .AppImage oppure URL repository / release GitHub",
        (Language::En, TextKey::FieldTerminalMode) => "Run inside a terminal window (useful for CLI-only tools)",
        (Language::It, TextKey::FieldTerminalMode) => "Esegui in una finestra terminale (utile per strumenti da riga di comando)",
        (Language::En, TextKey::FieldVersionSpec) => "JS Package Version Mode",
        (Language::It, TextKey::FieldVersionSpec) => "Modalità versione pacchetto JS",
        (Language::En, TextKey::FieldPinnedVersion) => "Pinned Version (e.g. 1.2.3)",
        (Language::It, TextKey::FieldPinnedVersion) => "Versione fissata (es. 1.2.3)",
        (Language::En, TextKey::BtnBrowse) => "Browse...",
        (Language::It, TextKey::BtnBrowse) => "Sfoglia...",
        (Language::En, TextKey::BtnClear) => "Clear",
        (Language::It, TextKey::BtnClear) => "Pulisci",
        (Language::En, TextKey::BtnSaveLauncher) => "Save & Create Launcher",
        (Language::It, TextKey::BtnSaveLauncher) => "Salva e Crea Launcher",
        (Language::En, TextKey::BtnRemoveLauncher) => "Remove Launcher",
        (Language::It, TextKey::BtnRemoveLauncher) => "Rimuovi Launcher",
        (Language::En, TextKey::BtnCancel) => "Cancel",
        (Language::It, TextKey::BtnCancel) => "Annulla",
        (Language::En, TextKey::LauncherPreviewHeading) => "Launcher Files",
        (Language::It, TextKey::LauncherPreviewHeading) => "File del Launcher",

        (Language::En, TextKey::AddJsTitle) => "Add a JS Runner App (npx / bunx / pnpx)",
        (Language::It, TextKey::AddJsTitle) => "Aggiungi un'App JS (npx / bunx / pnpx)",
        (Language::En, TextKey::AddJsSubtitle) => "Turn any npm/bun/pnpm app into a clickable desktop app without opening a terminal.",
        (Language::It, TextKey::AddJsSubtitle) => "Trasforma qualsiasi app npm/bun/pnpm in un'app desktop avviabile con un clic, senza aprire il terminale.",
        (Language::En, TextKey::FieldRunner) => "Runner",
        (Language::It, TextKey::FieldRunner) => "Runner",
        (Language::En, TextKey::FieldPackageName) => "Package Name",
        (Language::It, TextKey::FieldPackageName) => "Nome Pacchetto",
        (Language::En, TextKey::FieldPackageHint) => "Example: @modelcontextprotocol/inspector or open-webui",
        (Language::It, TextKey::FieldPackageHint) => "Esempio: @modelcontextprotocol/inspector oppure http-server",
        (Language::En, TextKey::FieldCreateLauncherNow) => "Create system menu launcher immediately",
        (Language::It, TextKey::FieldCreateLauncherNow) => "Crea subito il launcher nel menu di sistema",
        (Language::En, TextKey::BtnAddApp) => "Add App",
        (Language::It, TextKey::BtnAddApp) => "Aggiungi App",
        (Language::En, TextKey::RunnerUnavailableWarn) => "Warning: this runner was not found on your system yet. You can still save the app and install the runner later.",
        (Language::It, TextKey::RunnerUnavailableWarn) => "Attenzione: questo runner non è stato rilevato sul sistema. Puoi comunque salvare l'app e installare il runner in seguito.",

        (Language::En, TextKey::AddAppImageTitle) => "Add or Download an AppImage",
        (Language::It, TextKey::AddAppImageTitle) => "Aggiungi o Scarica un AppImage",
        (Language::En, TextKey::AddAppImageSubtitle) => "Register an existing AppImage from your computer or download one directly from a URL or GitHub Release.",
        (Language::It, TextKey::AddAppImageSubtitle) => "Registra un AppImage già presente sul PC oppure scaricane uno da un URL diretto o da una GitHub Release.",
        (Language::En, TextKey::ModeLocalFile) => "Local .AppImage File",
        (Language::It, TextKey::ModeLocalFile) => "File .AppImage locale",
        (Language::En, TextKey::ModeDownloadUrl) => "Download from Link / GitHub",
        (Language::It, TextKey::ModeDownloadUrl) => "Scarica da Link / GitHub",
        (Language::En, TextKey::FieldLocalAppImagePath) => "AppImage File Path",
        (Language::It, TextKey::FieldLocalAppImagePath) => "Percorso File AppImage",
        (Language::En, TextKey::FieldDownloadUrl) => "Download Link or GitHub Repository URL",
        (Language::It, TextKey::FieldDownloadUrl) => "Link di download o URL Repository GitHub",
        (Language::En, TextKey::FieldDownloadUrlHint) => "Example: https://github.com/owner/app or direct .AppImage link",
        (Language::It, TextKey::FieldDownloadUrlHint) => "Esempio: https://github.com/owner/app oppure link diretto .AppImage",
        (Language::En, TextKey::FieldTargetFolder) => "Save into Folder",
        (Language::It, TextKey::FieldTargetFolder) => "Salva nella cartella",
        (Language::En, TextKey::BtnDownloadInstall) => "Download & Install",
        (Language::It, TextKey::BtnDownloadInstall) => "Scarica e Installa",
        (Language::En, TextKey::BtnAddLocalAppImage) => "Register AppImage",
        (Language::It, TextKey::BtnAddLocalAppImage) => "Registra AppImage",
        (Language::En, TextKey::DownloadingLabel) => "Downloading...",
        (Language::It, TextKey::DownloadingLabel) => "Download in corso...",
        (Language::En, TextKey::MacOsAppImageNote) => "Note: .AppImage files are native to Linux. On macOS you can still organize them or focus on JS Runner apps (npx, bunx, pnpx) with native ~/Applications/*.app launchers.",
        (Language::It, TextKey::MacOsAppImageNote) => "Nota: i file .AppImage sono nativi di Linux. Su macOS puoi comunque catalogarli oppure usare le app JS (npx, bunx, pnpx) con launcher nativi in ~/Applications/*.app.",

        (Language::En, TextKey::SettingsTitle) => "Settings & Environment",
        (Language::It, TextKey::SettingsTitle) => "Impostazioni e Ambiente",
        (Language::En, TextKey::SectionAppearanceLang) => "Language & Theme",
        (Language::It, TextKey::SectionAppearanceLang) => "Lingua e Aspetto",
        (Language::En, TextKey::FieldLanguagePref) => "Interface & Tray Language",
        (Language::It, TextKey::FieldLanguagePref) => "Lingua Interfaccia e Tray",
        (Language::En, TextKey::LangAuto) => "Automatic (System Language)",
        (Language::It, TextKey::LangAuto) => "Automatica (Lingua di Sistema)",
        (Language::En, TextKey::LangEnglish) => "English",
        (Language::It, TextKey::LangEnglish) => "English (Inglese)",
        (Language::En, TextKey::LangItalian) => "Italiano",
        (Language::It, TextKey::LangItalian) => "Italiano",
        (Language::En, TextKey::FieldDarkTheme) => "Use Dark Theme",
        (Language::It, TextKey::FieldDarkTheme) => "Usa Tema Scuro",
        (Language::En, TextKey::SectionBehavior) => "Window, Tray & Browser Behavior",
        (Language::It, TextKey::SectionBehavior) => "Comportamento Finestra, Tray e Browser",
        (Language::En, TextKey::FieldCloseToTray) => "Minimize to System Tray when closing the window (when tray is available)",
        (Language::It, TextKey::FieldCloseToTray) => "Riduci nella barra di sistema (Tray) alla chiusura della finestra (se disponibile)",
        (Language::En, TextKey::FieldAutoOpenBrowser) => "Automatically open browser when a launched app starts a local web server",
        (Language::It, TextKey::FieldAutoOpenBrowser) => "Apri automaticamente il browser quando un'app avviata apre un server web locale",
        (Language::En, TextKey::SectionAppImageFolders) => "Monitored AppImage Folders",
        (Language::It, TextKey::SectionAppImageFolders) => "Cartelle AppImage Monitorate",
        (Language::En, TextKey::BtnAddFolder) => "Add Folder...",
        (Language::It, TextKey::BtnAddFolder) => "Aggiungi Cartella...",
        (Language::En, TextKey::ManualFolderPlaceholder) => "Or paste folder path...",
        (Language::It, TextKey::ManualFolderPlaceholder) => "Oppure incolla il percorso di una cartella...",
        (Language::En, TextKey::BtnRemoveFolder) => "Remove",
        (Language::It, TextKey::BtnRemoveFolder) => "Rimuovi",
        (Language::En, TextKey::SectionDetectedRunners) => "Detected JS Runners & Version Managers",
        (Language::It, TextKey::SectionDetectedRunners) => "Runner JS e Version Manager Rilevati",
        (Language::En, TextKey::RunnerReady) => "Available",
        (Language::It, TextKey::RunnerReady) => "Disponibile",
        (Language::En, TextKey::RunnerMissing) => "Not found",
        (Language::It, TextKey::RunnerMissing) => "Non trovato",
        (Language::En, TextKey::BtnSaveSettings) => "Save Settings",
        (Language::It, TextKey::BtnSaveSettings) => "Salva Impostazioni",

        (Language::En, TextKey::SectionSelfUpdate) => "Simple App Manager Updates",
        (Language::It, TextKey::SectionSelfUpdate) => "Aggiornamenti Simple App Manager",
        (Language::En, TextKey::FieldCheckSelfUpdates) => "Check for new Simple App Manager releases on startup",
        (Language::It, TextKey::FieldCheckSelfUpdates) => "Controlla automaticamente nuove versioni di Simple App Manager all'avvio",
        (Language::En, TextKey::SelfUpdateStartupOnlyNote) => "Update checks run automatically once at app startup only (zero background polling).",
        (Language::It, TextKey::SelfUpdateStartupOnlyNote) => "Il controllo degli aggiornamenti viene eseguito solo una volta all'avvio dell'app (nessun controllo in background).",
        (Language::En, TextKey::BtnCheckingUpdates) => "Checking...",
        (Language::It, TextKey::BtnCheckingUpdates) => "Controllo in corso...",
        (Language::En, TextKey::BtnUpdateSelfNow) => "Update AppImage Now",
        (Language::It, TextKey::BtnUpdateSelfNow) => "Aggiorna AppImage Ora",
        (Language::En, TextKey::BtnRestartNow) => "Restart App Now",
        (Language::It, TextKey::BtnRestartNow) => "Riavvia App Ora",
        (Language::En, TextKey::BtnOpenReleases) => "Open Releases Page",
        (Language::It, TextKey::BtnOpenReleases) => "Apri Pagina Release",
        (Language::En, TextKey::SelfUpdateUpToDate) => "You are running the latest version.",
        (Language::It, TextKey::SelfUpdateUpToDate) => "Stai usando l'ultima versione disponibile.",
        (Language::En, TextKey::SelfUpdateAvailableBanner) => "A new version of Simple App Manager is available.",
        (Language::It, TextKey::SelfUpdateAvailableBanner) => "È disponibile una nuova versione di Simple App Manager.",
        (Language::En, TextKey::SelfUpdateReadyRestart) => "AppImage updated cleanly! Restart to use the new version.",
        (Language::It, TextKey::SelfUpdateReadyRestart) => "AppImage aggiornato! Riavvia per usare la nuova versione.",
        (Language::En, TextKey::SelfUpdateAppImageLabel) => "Running as AppImage",
        (Language::It, TextKey::SelfUpdateAppImageLabel) => "In esecuzione come AppImage",
        (Language::En, TextKey::SelfUpdateNonAppImageNote) => "Automatic 1-click self-update is available when running from SimpleAppManager.AppImage (or download the latest build from Releases).",
        (Language::It, TextKey::SelfUpdateNonAppImageNote) => "L'auto-aggiornamento con un clic è disponibile quando avvii Simple App Manager come .AppImage (altrimenti scarica l'ultima build dalle Release).",

        (Language::En, TextKey::MoveAppImageModalTitle) => "Move AppImage to Dedicated Applications Folder?",
        (Language::It, TextKey::MoveAppImageModalTitle) => "Spostare l'AppImage nella cartella Applicazioni dedicata?",
        (Language::En, TextKey::MoveAppImageModalBody) => "This AppImage is currently inside your Downloads folder. Moving it to ~/Applications keeps your launchers working reliably even if you clean Downloads.",
        (Language::It, TextKey::MoveAppImageModalBody) => "Questo AppImage si trova nella cartella Scaricati/Downloads. Spostarlo in ~/Applications evita che il launcher smetta di funzionare se svuoti i download.",
        (Language::En, TextKey::MoveAppImageCurrentLabel) => "Current location",
        (Language::It, TextKey::MoveAppImageCurrentLabel) => "Posizione attuale",
        (Language::En, TextKey::MoveAppImageTargetLabel) => "Dedicated folder destination",
        (Language::It, TextKey::MoveAppImageTargetLabel) => "Destinazione consigliata",
        (Language::En, TextKey::BtnMoveAndCreateLauncher) => "Move to ~/Applications & Create Launcher",
        (Language::It, TextKey::BtnMoveAndCreateLauncher) => "Sposta in ~/Applications e Crea Launcher",
        (Language::En, TextKey::BtnKeepAndCreateLauncher) => "Keep in Downloads & Create Launcher",
        (Language::It, TextKey::BtnKeepAndCreateLauncher) => "Mantieni qui e Crea Launcher",

        (Language::En, TextKey::AboutTitle) => "About & PEFL v1.0 License",
        (Language::It, TextKey::AboutTitle) => "Informazioni e Licenza PEFL v1.0",
        (Language::En, TextKey::AboutDescription) => "Simple App Manager is a 100% Rust desktop utility built for anyone who wants to organize, launch, update, and stop terminal-based JS tools and AppImages with one click.",
        (Language::It, TextKey::AboutDescription) => "Simple App Manager è un'utility desktop 100% Rust pensata per chiunque voglia organizzare, avviare, aggiornare e chiudere strumenti JS da terminale e AppImage con un clic.",
        (Language::En, TextKey::AboutRepoLink) => "GitHub Repository: https://github.com/RubensRainelli/simple-app-manager",
        (Language::It, TextKey::AboutRepoLink) => "Repository GitHub: https://github.com/RubensRainelli/simple-app-manager",
        (Language::En, TextKey::AboutPeflSpecLink) => "PEFL v1.0 Specification: https://github.com/RubensRainelli/pefl-license-spec",
        (Language::It, TextKey::AboutPeflSpecLink) => "Specifica PEFL v1.0: https://github.com/RubensRainelli/pefl-license-spec",
        (Language::En, TextKey::AboutAuthorLabel) => "Copyright (c) 2026 Rubens Rainelli",
        (Language::It, TextKey::AboutAuthorLabel) => "Copyright (c) 2026 Rubens Rainelli",
        (Language::En, TextKey::AboutContactEmail) => "Email: rubens@rainelli.it",
        (Language::It, TextKey::AboutContactEmail) => "Email: rubens@rainelli.it",
        (Language::En, TextKey::AboutContactPhone) => "Phone: (+39) 342 811 5882",
        (Language::It, TextKey::AboutContactPhone) => "Telefono: (+39) 342 811 5882",
        (Language::En, TextKey::AboutAcceptanceStatus) => "PEFL Clause 3 Acceptance Status",
        (Language::It, TextKey::AboutAcceptanceStatus) => "Stato Accettazione Clausola 3 PEFL",
        (Language::En, TextKey::AboutReaffirmLicense) => "Review EULA Prompt",
        (Language::It, TextKey::AboutReaffirmLicense) => "Rivedi Schermata EULA",

        (Language::En, TextKey::TrayShowWindow) => "Show Simple App Manager",
        (Language::It, TextKey::TrayShowWindow) => "Mostra Simple App Manager",
        (Language::En, TextKey::TrayHideWindow) => "Hide Window",
        (Language::It, TextKey::TrayHideWindow) => "Nascondi Finestra",
        (Language::En, TextKey::TrayQuickList) => "Quick App List",
        (Language::It, TextKey::TrayQuickList) => "Lista App Rapida",
        (Language::En, TextKey::TrayHideQuickList) => "Hide Quick App List",
        (Language::It, TextKey::TrayHideQuickList) => "Nascondi Lista Rapida",
        (Language::En, TextKey::TrayRunningSubmenu) => "Running Apps",
        (Language::It, TextKey::TrayRunningSubmenu) => "App in Esecuzione",
        (Language::En, TextKey::TrayNoRunningApps) => "No apps currently running",
        (Language::It, TextKey::TrayNoRunningApps) => "Nessuna app in esecuzione",
        (Language::En, TextKey::TrayOpenInBrowser) => "Open in Browser",
        (Language::It, TextKey::TrayOpenInBrowser) => "Apri nel browser",
        (Language::En, TextKey::TrayStopApp) => "Stop",
        (Language::It, TextKey::TrayStopApp) => "Arresta",
        (Language::En, TextKey::TrayRescan) => "Rescan Apps",
        (Language::It, TextKey::TrayRescan) => "Aggiorna Lista App",
        (Language::En, TextKey::TrayQuit) => "Quit Simple App Manager",
        (Language::It, TextKey::TrayQuit) => "Esci da Simple App Manager",

        (Language::En, TextKey::QuickListTitle) => "Quick App List",
        (Language::It, TextKey::QuickListTitle) => "Lista App Rapida",
        (Language::En, TextKey::QuickListSearchPlaceholder) => "Search apps, CLI tools, or sequences...",
        (Language::It, TextKey::QuickListSearchPlaceholder) => "Cerca app, CLI o sequenze...",
        (Language::En, TextKey::QuickListOpenFull) => "Full Window",
        (Language::It, TextKey::QuickListOpenFull) => "Finestra completa",
        (Language::En, TextKey::QuickListSectionSequences) => "Sequential Launchers",
        (Language::It, TextKey::QuickListSectionSequences) => "Launcher Sequenziali",
        (Language::En, TextKey::QuickListSectionApps) => "Apps & Terminal",
        (Language::It, TextKey::QuickListSectionApps) => "App e Terminale",
        (Language::En, TextKey::QuickListEmpty) => "No apps found.",
        (Language::It, TextKey::QuickListEmpty) => "Nessuna app trovata.",
        (Language::En, TextKey::QuickListFilterAll) => "All",
        (Language::It, TextKey::QuickListFilterAll) => "Tutte",
        (Language::En, TextKey::QuickListFilterRunning) => "Running",
        (Language::It, TextKey::QuickListFilterRunning) => "In esecuzione",
        (Language::En, TextKey::QuickListFilterSequences) => "Sequences",
        (Language::It, TextKey::QuickListFilterSequences) => "Sequenze",
        (Language::En, TextKey::QuickListBtnOpen) => "Open",
        (Language::It, TextKey::QuickListBtnOpen) => "Apri",
        (Language::En, TextKey::QuickListFooterHint) => "Left-click tray to toggle • Esc to close",
        (Language::It, TextKey::QuickListFooterHint) => "Click sinistro tray per aprire/chiudere • Esc per chiudere",

        (Language::En, TextKey::ErrPackageRequired) => "Please enter a package name.",
        (Language::It, TextKey::ErrPackageRequired) => "Inserisci il nome del pacchetto.",
        (Language::En, TextKey::ErrNameRequired) => "Please enter a display name.",
        (Language::It, TextKey::ErrNameRequired) => "Inserisci un nome visualizzato.",
        (Language::En, TextKey::ErrPathRequired) => "Please select a valid file path.",
        (Language::It, TextKey::ErrPathRequired) => "Seleziona un percorso file valido.",
        (Language::En, TextKey::ErrUrlRequired) => "Please enter a valid http:// or https:// URL.",
        (Language::It, TextKey::ErrUrlRequired) => "Inserisci un URL http:// o https:// valido.",

        // Top-bar window controls
        (Language::En, TextKey::BtnMinimizeToTray) => "Tray",
        (Language::It, TextKey::BtnMinimizeToTray) => "Tray",
        (Language::En, TextKey::BtnMinimizeWindow) => "Min",
        (Language::It, TextKey::BtnMinimizeWindow) => "Riduci",
        (Language::En, TextKey::BtnQuitApp) => "Quit",
        (Language::It, TextKey::BtnQuitApp) => "Esci",
        (Language::En, TextKey::TooltipMinimizeToTray) => "Hide window to the system tray (keeps background monitoring active)",
        (Language::It, TextKey::TooltipMinimizeToTray) => "Nascondi la finestra nella barra di sistema (mantiene attivo il monitoraggio)",
        (Language::En, TextKey::TooltipMinimizeWindow) => "Minimize window to the taskbar",
        (Language::It, TextKey::TooltipMinimizeWindow) => "Riduci a icona nella barra delle applicazioni",
        (Language::En, TextKey::TooltipQuitApp) => "Quit Simple App Manager completely",
        (Language::It, TextKey::TooltipQuitApp) => "Chiudi completamente Simple App Manager",

        // UI scaling
        (Language::En, TextKey::FieldUiScale) => "Interface Scale (%)",
        (Language::It, TextKey::FieldUiScale) => "Scala Interfaccia (%)",
        (Language::En, TextKey::UiScaleHint) => "Adjust text and control size between 80% and 160% (Ctrl+Plus / Ctrl+Minus / Ctrl+0).",
        (Language::It, TextKey::UiScaleHint) => "Regola la dimensione di testi e controlli tra 80% e 160% (Ctrl+Più / Ctrl+Meno / Ctrl+0).",
        (Language::En, TextKey::BtnResetZoom) => "Reset 100%",
        (Language::It, TextKey::BtnResetZoom) => "Ripristina 100%",

        // Pip apps
        (Language::En, TextKey::FilterPip) => "Python / Pip",
        (Language::It, TextKey::FilterPip) => "Python / Pip",
        (Language::En, TextKey::TabAddJsOrPip) => "+ Add JS / Pip",
        (Language::It, TextKey::TabAddJsOrPip) => "+ Aggiungi JS / Pip",
        (Language::En, TextKey::AddModeJs) => "JS Runner (npx / bunx / pnpx)",
        (Language::It, TextKey::AddModeJs) => "Runner JS (npx / bunx / pnpx)",
        (Language::En, TextKey::AddModePip) => "Python / Pip App",
        (Language::It, TextKey::AddModePip) => "App Python / Pip",
        (Language::En, TextKey::PipPackageLabel) => "Package Name",
        (Language::It, TextKey::PipPackageLabel) => "Nome Pacchetto",
        (Language::En, TextKey::PipExecutableLabel) => "Executable Path",
        (Language::It, TextKey::PipExecutableLabel) => "Percorso Eseguibile",
        (Language::En, TextKey::PipInstallerLabel) => "Installer / Environment",
        (Language::It, TextKey::PipInstallerLabel) => "Installer / Ambiente",
        (Language::En, TextKey::BtnAddPipApp) => "Add Python App",
        (Language::It, TextKey::BtnAddPipApp) => "Aggiungi App Python",
        (Language::En, TextKey::ErrPipPackageOrExecRequired) => "Please enter a Python package name or select an executable path.",
        (Language::It, TextKey::ErrPipPackageOrExecRequired) => "Inserisci un nome di pacchetto Python o seleziona un percorso eseguibile.",
        (Language::En, TextKey::PipEmptyHint) => "No Python/pip apps detected yet. Install a CLI/web tool with pipx, uv tool, or pip, or add extra bin folders in Settings.",
        (Language::It, TextKey::PipEmptyHint) => "Nessuna app Python/pip rilevata. Installa uno strumento con pipx, uv tool o pip, oppure aggiungi cartelle bin extra nelle Impostazioni.",
        (Language::En, TextKey::PipDetectedListHeading) => "Detected Python Executables",
        (Language::It, TextKey::PipDetectedListHeading) => "Eseguibili Python Rilevati",
        (Language::En, TextKey::BtnUseDetectedPip) => "Use",
        (Language::It, TextKey::BtnUseDetectedPip) => "Usa",
        (Language::En, TextKey::SettingExtraPipDirs) => "Extra Python / Pip Bin Folders",
        (Language::It, TextKey::SettingExtraPipDirs) => "Cartelle Bin Python / Pip Aggiuntive",

        // Web icon URL & WebP/PNG fallback
        (Language::En, TextKey::FieldIconUrlHint) => "Paste a local file path or an http(s):// image URL (.png, .jpg, .webp, .gif, .ico, .svg)",
        (Language::It, TextKey::FieldIconUrlHint) => "Incolla un percorso locale o un URL immagine http(s):// (.png, .jpg, .webp, .gif, .ico, .svg)",
        (Language::En, TextKey::BtnFetchIcon) => "Fetch Icon",
        (Language::It, TextKey::BtnFetchIcon) => "Scarica Icona",
        (Language::En, TextKey::IconFetchingStatus) => "Downloading icon...",
        (Language::It, TextKey::IconFetchingStatus) => "Download icona in corso...",
        (Language::En, TextKey::IconConvertedWebpNote) => "Raster icons are converted to lossless WebP; SVG icons are preserved natively as SVG (and exported to .ico/.icns automatically for Windows/macOS launchers).",
        (Language::It, TextKey::IconConvertedWebpNote) => "Le icone raster vengono convertite in WebP lossless; le icone SVG restano nativamente in SVG (ed esportate automaticamente in .ico/.icns per i launcher Windows/macOS).",
        (Language::En, TextKey::FieldLinuxPngFallback) => "Also write PNG copy for Linux launcher compatibility",
        (Language::It, TextKey::FieldLinuxPngFallback) => "Genera anche una copia PNG per compatibilità launcher Linux",
        (Language::En, TextKey::HintLinuxPngFallback) => "Enable this if your desktop menu or dock fails to display WebP icons.",
        (Language::It, TextKey::HintLinuxPngFallback) => "Attiva questa opzione se il menu di sistema o la dock non mostra le icone WebP.",

        // Environment & inline launcher field mini-explanations
        (Language::En, TextKey::SectionEnvironment) => "Launch Environment",
        (Language::It, TextKey::SectionEnvironment) => "Ambiente di Avvio",
        (Language::En, TextKey::FieldCleanLibraryEnv) => "Sanitize inherited library variables (LD_LIBRARY_PATH, etc.)",
        (Language::It, TextKey::FieldCleanLibraryEnv) => "Pulisci le variabili di libreria ereditate (LD_LIBRARY_PATH, ecc.)",
        (Language::En, TextKey::HintCleanLibraryEnv) => "Prevents library conflicts when launching bundled apps (recommended on for AppImages).",
        (Language::It, TextKey::HintCleanLibraryEnv) => "Evita conflitti di librerie all'avvio di app autonome (consigliato per gli AppImage).",
        (Language::En, TextKey::FieldCustomEnvVars) => "Custom Environment Variables (one KEY=VALUE per line)",
        (Language::It, TextKey::FieldCustomEnvVars) => "Variabili d'Ambiente Personalizzate (una CHIAVE=VALORE per riga)",
        (Language::En, TextKey::HintCustomEnvVars) => "Optional overrides passed to this app only, e.g. PORT=8080 or NO_COLOR=1.",
        (Language::It, TextKey::HintCustomEnvVars) => "Override opzionali passati solo a questa app, es. PORT=8080 o NO_COLOR=1.",
        (Language::En, TextKey::HintDisplayName) => "Label shown in My Apps, the system tray, and OS application menus.",
        (Language::It, TextKey::HintDisplayName) => "Etichetta mostrata in Le Mie App, nella tray e nel menu applicazioni.",
        (Language::En, TextKey::HintDescription) => "Short summary displayed under the app title and in desktop menu tooltips.",
        (Language::It, TextKey::HintDescription) => "Breve riepilogo mostrato sotto il titolo e nei suggerimenti del menu.",
        (Language::En, TextKey::HintCategories) => "Comma-separated freedesktop menu categories (e.g. Utility, Development).",
        (Language::It, TextKey::HintCategories) => "Categorie del menu separate da virgola (es. Utility, Development).",
        (Language::En, TextKey::HintExtraArgs) => "Additional command-line flags appended on every launch (shell-quoted).",
        (Language::It, TextKey::HintExtraArgs) => "Argomenti aggiuntivi passati a ogni avvio (sintassi shell).",
        (Language::En, TextKey::HintWorkingDir) => "Folder the process starts inside. Leave empty to use the default directory.",
        (Language::It, TextKey::HintWorkingDir) => "Cartella in cui si avvia il processo. Lascia vuoto per quella predefinita.",
        (Language::En, TextKey::HintCustomIcon) => "Local image path or web URL used for the app card and desktop launcher.",
        (Language::It, TextKey::HintCustomIcon) => "Percorso immagine locale o URL web per la scheda app e il launcher.",
        (Language::En, TextKey::HintCustomPort) => "Port checked to detect a running local web UI if auto-detection misses it.",
        (Language::It, TextKey::HintCustomPort) => "Porta controllata per rilevare la Web UI locale se non trovata automaticamente.",
        (Language::En, TextKey::HintTargetUrl) => "Full URL or path suffix opened when clicking Open in Browser.",
        (Language::It, TextKey::HintTargetUrl) => "URL completo o percorso aperto cliccando Apri nel browser.",
        (Language::En, TextKey::HintVersionSpec) => "Choose cached/default, always @latest, or a pinned npm package version.",
        (Language::It, TextKey::HintVersionSpec) => "Scegli versione in cache, sempre @latest o una versione npm fissata.",
        (Language::En, TextKey::HintUpdateUrl) => "Direct .AppImage download link or GitHub repo URL used by the Update button.",
        (Language::It, TextKey::HintUpdateUrl) => "Link diretto .AppImage o URL repo GitHub usato dal pulsante Aggiorna.",
        (Language::En, TextKey::HintTerminalMode) => "Opens the app inside your desktop terminal emulator for interactive CLI output.",
        (Language::It, TextKey::HintTerminalMode) => "Apre l'app nell'emulatore di terminale per output CLI interattivo.",
    }
}

pub fn filter_label_with_count(lang: Language, filter: AppFilter, count: usize) -> String {
    let base = match filter {
        AppFilter::All => t(lang, TextKey::FilterAll),
        AppFilter::WithLauncher => t(lang, TextKey::FilterWithLauncher),
        AppFilter::WithoutLauncher => t(lang, TextKey::FilterWithoutLauncher),
        AppFilter::Running => t(lang, TextKey::FilterRunning),
    };
    format!("{base} ({count})")
}

pub fn running_on_port(lang: Language, port: u16) -> String {
    match lang {
        Language::En => format!("localhost:{port}"),
        Language::It => format!("localhost:{port}"),
    }
}

pub fn tray_tooltip(lang: Language, running_count: usize) -> String {
    match (lang, running_count) {
        (Language::En, 0) => "Simple App Manager — Idle".to_string(),
        (Language::En, n) => format!("Simple App Manager — {n} running"),
        (Language::It, 0) => "Simple App Manager — In attesa".to_string(),
        (Language::It, n) => format!("Simple App Manager — {n} in esecuzione"),
    }
}

pub fn pefl_valid_days_notice(lang: Language, days: Option<u64>) -> String {
    match (lang, days) {
        (Language::En, Some(d)) => {
            format!("Accepted (valid for ~{d} more day(s) before re-prompt)")
        }
        (Language::En, None) => {
            "Acceptance required before use (session or 7-day cache)".to_string()
        }
        (Language::It, Some(d)) => format!(
            "Accettata (valida ancora per ~{d} giorn{suffix})",
            suffix = if d == 1 { "o" } else { "i" }
        ),
        (Language::It, None) => {
            "Accettazione richiesta prima dell'uso (sessione o cache 7 giorni)".to_string()
        }
    }
}

pub fn launcher_saved_toast(lang: Language, name: &str) -> String {
    match lang {
        Language::En => format!("System launcher created for '{name}'."),
        Language::It => format!("Launcher di sistema creato per '{name}'."),
    }
}

pub fn launcher_removed_toast(lang: Language, name: &str) -> String {
    match lang {
        Language::En => format!("System launcher removed for '{name}'."),
        Language::It => format!("Launcher di sistema rimosso per '{name}'."),
    }
}

pub fn app_launched_toast(lang: Language, name: &str, pid: u32) -> String {
    match lang {
        Language::En => format!("Started '{name}' (PID {pid})."),
        Language::It => format!("Avviata '{name}' (PID {pid})."),
    }
}

pub fn app_stopped_toast(lang: Language, name: &str) -> String {
    match lang {
        Language::En => format!("Stopped '{name}'."),
        Language::It => format!("App '{name}' arrestata."),
    }
}

pub fn app_added_toast(lang: Language, name: &str) -> String {
    match lang {
        Language::En => format!("Added '{name}'."),
        Language::It => format!("App '{name}' aggiunta."),
    }
}

pub fn update_done_toast(lang: Language, detail: &str) -> String {
    match lang {
        Language::En => format!("Update completed: {detail}"),
        Language::It => format!("Aggiornamento completato: {detail}"),
    }
}

pub fn self_update_available_text(lang: Language, latest_version: &str) -> String {
    match lang {
        Language::En => {
            format!("Simple App Manager {latest_version} is available for download.")
        }
        Language::It => {
            format!("È disponibile Simple App Manager {latest_version}.")
        }
    }
}

pub fn self_update_ready_text(lang: Language, version: &str) -> String {
    match lang {
        Language::En => {
            format!("Simple App Manager updated to {version}! Restart to launch the new version.")
        }
        Language::It => {
            format!(
                "Simple App Manager aggiornato a {version}! Riavvia per usare la nuova versione."
            )
        }
    }
}

pub fn appimage_moved_toast(lang: Language, name: &str, dest_path: &std::path::Path) -> String {
    match lang {
        Language::En => {
            format!(
                "Moved '{name}' to {} and created launcher.",
                dest_path.display()
            )
        }
        Language::It => {
            format!(
                "'{name}' spostato in {} e launcher creato.",
                dest_path.display()
            )
        }
    }
}

pub fn seq_step_progress_text(lang: Language, idx: usize, total: usize, label: &str) -> String {
    match lang {
        Language::En => format!("Step {idx}/{total}: {label}"),
        Language::It => format!("Passo {idx}/{total}: {label}"),
    }
}

pub fn seq_completed_toast(lang: Language, name: &str) -> String {
    match lang {
        Language::En => format!("Sequence '{name}' completed."),
        Language::It => format!("Sequenza '{name}' completata."),
    }
}

pub fn format_memory_mb(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else {
        format!("{mb:.1} MB")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_italian_and_other_locales_correctly() {
        assert_eq!(parse_locale_to_language("it"), Language::It);
        assert_eq!(parse_locale_to_language("it_IT.UTF-8"), Language::It);
        assert_eq!(parse_locale_to_language("it-CH"), Language::It);
        assert_eq!(parse_locale_to_language("IT"), Language::It);
        assert_eq!(parse_locale_to_language("en_US.UTF-8"), Language::En);
        assert_eq!(parse_locale_to_language("fr_FR"), Language::En);
        assert_eq!(parse_locale_to_language(""), Language::En);
    }

    #[test]
    fn explicit_language_preferences_override_system_locale() {
        assert_eq!(resolve_language(LanguagePreference::En), Language::En);
        assert_eq!(resolve_language(LanguagePreference::It), Language::It);
    }

    #[test]
    fn all_translation_keys_are_non_empty() {
        let keys = [
            TextKey::AppTitle,
            TextKey::AppSubtitle,
            TextKey::TabApps,
            TextKey::TabTerminalAndSequences,
            TextKey::TabAddJs,
            TextKey::TabAddAppImage,
            TextKey::TabSettings,
            TextKey::TabLicense,
            TextKey::SubtabTerminalApps,
            TextKey::SubtabSequences,
            TextKey::BtnCheckCommand,
            TextKey::BtnRunSequence,
            TextKey::SeqPickerHeading,
            TextKey::BtnRescan,
            TextKey::FilterAll,
            TextKey::FilterWithLauncher,
            TextKey::FilterWithoutLauncher,
            TextKey::FilterRunning,
            TextKey::BadgeSourceLauncher,
            TextKey::IconTileTooltip,
            TextKey::BtnLaunch,
            TextKey::BtnOpenBrowser,
            TextKey::BtnStop,
            TextKey::BtnForceKill,
            TextKey::BtnUpdate,
            TextKey::SectionSelfUpdate,
            TextKey::SelfUpdateStartupOnlyNote,
            TextKey::BtnUpdateSelfNow,
            TextKey::BtnRestartNow,
            TextKey::MoveAppImageModalTitle,
            TextKey::BtnMoveAndCreateLauncher,
            TextKey::BtnKeepAndCreateLauncher,
            TextKey::PeflHeaderTitle,
            TextKey::PeflBtnAccept,
            TextKey::PeflBtnDeclineExit,
            TextKey::TrayShowWindow,
            TextKey::TrayQuickList,
            TextKey::TrayHideQuickList,
            TextKey::TrayQuit,
            TextKey::QuickListTitle,
            TextKey::QuickListSearchPlaceholder,
            TextKey::QuickListOpenFull,
            TextKey::QuickListSectionSequences,
            TextKey::QuickListSectionApps,
            TextKey::QuickListEmpty,
            TextKey::FieldTargetUrl,
            TextKey::FieldTargetUrlHint,
            TextKey::BtnDetectTargetUrl,
            TextKey::TargetUrlPreviewLabel,
            TextKey::TargetUrlArgOverrideNote,
            TextKey::BtnEdit,
            TextKey::QuickListFilterAll,
            TextKey::QuickListFilterRunning,
            TextKey::QuickListFilterSequences,
            TextKey::QuickListBtnOpen,
            TextKey::QuickListFooterHint,
            TextKey::BtnMinimizeToTray,
            TextKey::BtnMinimizeWindow,
            TextKey::BtnQuitApp,
            TextKey::TooltipMinimizeToTray,
            TextKey::TooltipMinimizeWindow,
            TextKey::TooltipQuitApp,
            TextKey::FieldUiScale,
            TextKey::UiScaleHint,
            TextKey::BtnResetZoom,
            TextKey::FilterPip,
            TextKey::TabAddJsOrPip,
            TextKey::AddModeJs,
            TextKey::AddModePip,
            TextKey::PipPackageLabel,
            TextKey::PipExecutableLabel,
            TextKey::PipInstallerLabel,
            TextKey::BtnAddPipApp,
            TextKey::ErrPipPackageOrExecRequired,
            TextKey::PipEmptyHint,
            TextKey::PipDetectedListHeading,
            TextKey::BtnUseDetectedPip,
            TextKey::SettingExtraPipDirs,
            TextKey::FieldIconUrlHint,
            TextKey::BtnFetchIcon,
            TextKey::IconFetchingStatus,
            TextKey::IconConvertedWebpNote,
            TextKey::FieldLinuxPngFallback,
            TextKey::HintLinuxPngFallback,
            TextKey::SectionEnvironment,
            TextKey::FieldCleanLibraryEnv,
            TextKey::HintCleanLibraryEnv,
            TextKey::FieldCustomEnvVars,
            TextKey::HintCustomEnvVars,
            TextKey::HintDisplayName,
            TextKey::HintDescription,
            TextKey::HintCategories,
            TextKey::HintExtraArgs,
            TextKey::HintWorkingDir,
            TextKey::HintCustomIcon,
            TextKey::HintCustomPort,
            TextKey::HintTargetUrl,
            TextKey::HintVersionSpec,
            TextKey::HintUpdateUrl,
            TextKey::HintTerminalMode,
        ];
        for key in keys {
            assert!(!t(Language::En, key).is_empty());
            assert!(!t(Language::It, key).is_empty());
        }
        assert_ne!(
            t(Language::En, TextKey::FilterRunning),
            t(Language::It, TextKey::FilterRunning)
        );
        assert_ne!(
            t(Language::En, TextKey::BtnLaunch),
            t(Language::It, TextKey::BtnLaunch)
        );
    }

    #[test]
    fn formats_memory_in_mb_and_gb() {
        assert_eq!(format_memory_mb(512 * 1024 * 1024), "512.0 MB");
        assert_eq!(format_memory_mb(1024 * 1024 * 1024), "1.00 GB");
        assert_eq!(format_memory_mb(1536 * 1024 * 1024), "1.50 GB");
        assert_eq!(format_memory_mb(100 * 1024 * 1024 + 512 * 1024), "100.5 MB");
    }
}
