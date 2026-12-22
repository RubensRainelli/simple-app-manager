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

use std::path::{Path, PathBuf};

use egui::{Color32, RichText, ScrollArea};

use crate::i18n::{self, self_update_available_text, self_update_ready_text, t, TextKey};
use crate::models::{AppConfig, Language, LanguagePreference, RunnerStatus};
use crate::scanner::default_appimage_folders;
use crate::updater::{SelfUpdateInfo, SELF_UPDATE_REPO_URL};

#[derive(Default)]
pub struct SettingsViewState {
    pub manual_folder_input: String,
    pub manual_pip_dir_input: String,
}

pub struct SelfUpdateUiStatus<'a> {
    pub current_version: &'a str,
    pub self_appimage_path: Option<&'a Path>,
    pub checking: bool,
    pub downloading: bool,
    pub progress_bytes: u64,
    pub progress_total: Option<u64>,
    pub info: Option<&'a SelfUpdateInfo>,
    pub ready_version: Option<&'a str>,
    pub error: Option<&'a str>,
}

pub enum SettingsAction {
    None,
    ChangedAndRescan,
    ChangedOnly,
    SetUiScale(u16),
    RefreshRunners,
    ApplySelfUpdate,
    RestartAfterSelfUpdate,
    OpenReleasesUrl(String),
}

#[allow(clippy::too_many_arguments)]
pub fn show_settings_view(
    ui: &mut egui::Ui,
    lang: Language,
    config: &mut AppConfig,
    runners: &[RunnerStatus],
    tray_active: bool,
    tray_fallback_reason: Option<&str>,
    state: &mut SettingsViewState,
    self_update: &SelfUpdateUiStatus<'_>,
) -> SettingsAction {
    let mut action = SettingsAction::None;

    ui.heading(t(lang, TextKey::SettingsTitle));
    ui.add_space(8.0);

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // 1. Language, Theme & UI Scale
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label(RichText::new(t(lang, TextKey::SectionAppearanceLang)).strong());
                ui.add_space(4.0);

                let prev_lang = config.language;
                ui.label(t(lang, TextKey::FieldLanguagePref));
                ui.horizontal(|ui| {
                    ui.radio_value(
                        &mut config.language,
                        LanguagePreference::Auto,
                        t(lang, TextKey::LangAuto),
                    );
                    ui.radio_value(
                        &mut config.language,
                        LanguagePreference::En,
                        t(lang, TextKey::LangEnglish),
                    );
                    ui.radio_value(
                        &mut config.language,
                        LanguagePreference::It,
                        t(lang, TextKey::LangItalian),
                    );
                });
                if config.language != prev_lang {
                    action = SettingsAction::ChangedOnly;
                }

                ui.add_space(4.0);
                if ui
                    .checkbox(&mut config.theme_dark, t(lang, TextKey::FieldDarkTheme))
                    .changed()
                {
                    action = SettingsAction::ChangedOnly;
                }

                ui.add_space(8.0);
                let current_scale = config.clamped_ui_scale_percent();
                let mut next_scale = current_scale;
                ui.horizontal(|ui| {
                    ui.label(t(lang, TextKey::FieldUiScale));
                    ui.label(
                        RichText::new(format!("{current_scale}%"))
                            .monospace()
                            .strong(),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::Slider::new(&mut next_scale, 80..=160)
                            .step_by(5.0)
                            .suffix("%"),
                    );
                    for preset in [85u16, 100, 115, 125, 150] {
                        if ui
                            .selectable_label(current_scale == preset, format!("{preset}%"))
                            .clicked()
                        {
                            next_scale = preset;
                        }
                    }
                    if ui.small_button(t(lang, TextKey::BtnResetZoom)).clicked() {
                        next_scale = 100;
                    }
                });
                ui.label(RichText::new(t(lang, TextKey::UiScaleHint)).small().weak());
                let clamped_next = next_scale.clamp(80, 160);
                if clamped_next != current_scale {
                    config.ui_scale_percent = clamped_next;
                    action = SettingsAction::SetUiScale(clamped_next);
                }
            });

            ui.add_space(10.0);

            // 2. Simple App Manager Self-Update
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t(lang, TextKey::SectionSelfUpdate)).strong());
                    ui.label(
                        RichText::new(format!("(v{})", self_update.current_version))
                            .small()
                            .monospace()
                            .weak(),
                    );
                });
                ui.add_space(4.0);

                if let Some(appimage_path) = self_update.self_appimage_path {
                    ui.label(
                        RichText::new(format!(
                            "✓ {}: {}",
                            t(lang, TextKey::SelfUpdateAppImageLabel),
                            appimage_path.display()
                        ))
                        .color(Color32::from_rgb(16, 185, 129))
                        .small(),
                    );
                } else {
                    ui.label(
                        RichText::new(t(lang, TextKey::SelfUpdateNonAppImageNote))
                            .small()
                            .weak(),
                    );
                }

                ui.add_space(4.0);
                if ui
                    .checkbox(
                        &mut config.check_self_updates_on_startup,
                        t(lang, TextKey::FieldCheckSelfUpdates),
                    )
                    .changed()
                {
                    action = SettingsAction::ChangedOnly;
                }
                ui.label(
                    RichText::new(t(lang, TextKey::SelfUpdateStartupOnlyNote))
                        .small()
                        .weak(),
                );

                ui.add_space(6.0);
                if let Some(ready_ver) = self_update.ready_version {
                    ui.label(
                        RichText::new(self_update_ready_text(lang, ready_ver))
                            .color(Color32::from_rgb(16, 185, 129))
                            .strong(),
                    );
                } else if self_update.checking {
                    ui.label(
                        RichText::new(t(lang, TextKey::BtnCheckingUpdates))
                            .small()
                            .weak(),
                    );
                } else if let Some(info) = self_update.info {
                    if info.is_update_available {
                        ui.label(
                            RichText::new(self_update_available_text(lang, &info.latest_version))
                                .color(Color32::from_rgb(96, 165, 250))
                                .strong(),
                        );
                    } else {
                        ui.label(
                            RichText::new(t(lang, TextKey::SelfUpdateUpToDate))
                                .color(Color32::from_rgb(16, 185, 129))
                                .small(),
                        );
                    }
                }

                if self_update.downloading {
                    ui.add_space(4.0);
                    let frac = self_update
                        .progress_total
                        .filter(|&tot| tot > 0)
                        .map(|tot| (self_update.progress_bytes as f32 / tot as f32).clamp(0.0, 1.0))
                        .unwrap_or(0.0);
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .text(format!(
                                "{} ({:.1} MB)",
                                i18n::t(lang, TextKey::DownloadingLabel),
                                self_update.progress_bytes as f64 / (1024.0 * 1024.0)
                            ))
                            .animate(true),
                    );
                }

                if let Some(err) = self_update.error {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(err)
                            .color(Color32::from_rgb(239, 68, 68))
                            .small(),
                    );
                }

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if self_update.ready_version.is_some() {
                        if ui
                            .button(RichText::new(t(lang, TextKey::BtnRestartNow)).strong())
                            .clicked()
                        {
                            action = SettingsAction::RestartAfterSelfUpdate;
                        }
                    } else if let Some(info) = self_update.info {
                        if info.is_update_available
                            && self_update.self_appimage_path.is_some()
                            && info.appimage_download_url.is_some()
                            && ui
                                .add_enabled(
                                    !self_update.downloading,
                                    egui::Button::new(
                                        RichText::new(t(lang, TextKey::BtnUpdateSelfNow)).strong(),
                                    ),
                                )
                                .clicked()
                        {
                            action = SettingsAction::ApplySelfUpdate;
                        }
                        if ui.button(t(lang, TextKey::BtnOpenReleases)).clicked() {
                            action = SettingsAction::OpenReleasesUrl(info.release_url.clone());
                        }
                    } else if ui.button(t(lang, TextKey::BtnOpenReleases)).clicked() {
                        action = SettingsAction::OpenReleasesUrl(format!(
                            "{SELF_UPDATE_REPO_URL}/releases"
                        ));
                    }
                });
            });

            ui.add_space(10.0);

            // 3. Tray & Browser Behavior
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label(RichText::new(t(lang, TextKey::SectionBehavior)).strong());
                ui.add_space(4.0);

                if ui
                    .checkbox(
                        &mut config.close_to_tray,
                        t(lang, TextKey::FieldCloseToTray),
                    )
                    .changed()
                {
                    action = SettingsAction::ChangedOnly;
                }
                if ui
                    .checkbox(
                        &mut config.auto_open_browser_on_launch,
                        t(lang, TextKey::FieldAutoOpenBrowser),
                    )
                    .changed()
                {
                    action = SettingsAction::ChangedOnly;
                }

                ui.add_space(4.0);
                if tray_active {
                    ui.label(
                        RichText::new(format!("● {}", t(lang, TextKey::TrayActiveStatus)))
                            .color(Color32::from_rgb(16, 185, 129))
                            .small(),
                    );
                } else {
                    let msg = match tray_fallback_reason {
                        Some(reason) => {
                            format!("○ {} ({reason})", t(lang, TextKey::TrayFallbackStatus))
                        }
                        None => format!("○ {}", t(lang, TextKey::TrayFallbackStatus)),
                    };
                    ui.label(
                        RichText::new(msg)
                            .color(Color32::from_rgb(245, 158, 11))
                            .small(),
                    );
                }
            });

            ui.add_space(10.0);

            // 4. Monitored AppImage Folders
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label(RichText::new(t(lang, TextKey::SectionAppImageFolders)).strong());
                ui.add_space(4.0);

                for def_dir in default_appimage_folders() {
                    ui.label(
                        RichText::new(format!("• {} (default)", def_dir.display()))
                            .small()
                            .weak(),
                    );
                }

                let mut remove_idx: Option<usize> = None;
                for (idx, folder) in config.appimage_folders.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("• {}", folder.display()));
                        if ui.small_button(t(lang, TextKey::BtnRemoveFolder)).clicked() {
                            remove_idx = Some(idx);
                        }
                    });
                }
                if let Some(idx) = remove_idx {
                    config.appimage_folders.remove(idx);
                    action = SettingsAction::ChangedAndRescan;
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(t(lang, TextKey::BtnAddFolder)).clicked() {
                        if let Some(picked) = rfd::FileDialog::new().pick_folder() {
                            if !config.appimage_folders.contains(&picked) {
                                config.appimage_folders.push(picked);
                                action = SettingsAction::ChangedAndRescan;
                            }
                        }
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut state.manual_folder_input)
                            .desired_width(260.0)
                            .hint_text(t(lang, TextKey::ManualFolderPlaceholder)),
                    );
                    if ui.button("+").clicked() {
                        let trimmed = state.manual_folder_input.trim();
                        if !trimmed.is_empty() {
                            let p = PathBuf::from(trimmed);
                            if !config.appimage_folders.contains(&p) {
                                config.appimage_folders.push(p);
                                state.manual_folder_input.clear();
                                action = SettingsAction::ChangedAndRescan;
                            }
                        }
                    }
                });
            });

            ui.add_space(10.0);

            // 4b. Extra Python / Pip Bin Folders
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label(RichText::new(t(lang, TextKey::SettingExtraPipDirs)).strong());
                ui.add_space(4.0);

                let mut remove_pip_idx: Option<usize> = None;
                for (idx, folder) in config.extra_pip_dirs.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("• {}", folder.display()));
                        if ui.small_button(t(lang, TextKey::BtnRemoveFolder)).clicked() {
                            remove_pip_idx = Some(idx);
                        }
                    });
                }
                if let Some(idx) = remove_pip_idx {
                    config.extra_pip_dirs.remove(idx);
                    action = SettingsAction::ChangedAndRescan;
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(t(lang, TextKey::BtnAddFolder)).clicked() {
                        if let Some(picked) = rfd::FileDialog::new().pick_folder() {
                            if !config.extra_pip_dirs.contains(&picked) {
                                config.extra_pip_dirs.push(picked);
                                action = SettingsAction::ChangedAndRescan;
                            }
                        }
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut state.manual_pip_dir_input)
                            .desired_width(260.0)
                            .hint_text(t(lang, TextKey::ManualFolderPlaceholder)),
                    );
                    if ui.button("+").clicked() {
                        let trimmed = state.manual_pip_dir_input.trim();
                        if !trimmed.is_empty() {
                            let p = PathBuf::from(trimmed);
                            if !config.extra_pip_dirs.contains(&p) {
                                config.extra_pip_dirs.push(p);
                                state.manual_pip_dir_input.clear();
                                action = SettingsAction::ChangedAndRescan;
                            }
                        }
                    }
                });
            });

            ui.add_space(10.0);

            // 5. Detected JS Runners
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t(lang, TextKey::SectionDetectedRunners)).strong());
                    if ui.small_button(t(lang, TextKey::BtnRescan)).clicked() {
                        action = SettingsAction::RefreshRunners;
                    }
                });
                ui.add_space(4.0);

                for r in runners {
                    ui.horizontal(|ui| {
                        if r.available {
                            ui.label(
                                RichText::new(format!(
                                    "✓ {} — {}",
                                    r.kind.display_name(),
                                    t(lang, TextKey::RunnerReady)
                                ))
                                .color(Color32::from_rgb(16, 185, 129))
                                .strong(),
                            );
                            if let Some(path) = &r.executable_path {
                                ui.label(
                                    RichText::new(format!(
                                        "[{}] {}",
                                        r.source_hint,
                                        path.display()
                                    ))
                                    .small()
                                    .monospace(),
                                );
                            }
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "× {} — {}",
                                    r.kind.display_name(),
                                    t(lang, TextKey::RunnerMissing)
                                ))
                                .color(Color32::from_rgb(156, 163, 175)),
                            );
                        }
                    });
                }
            });
        });

    action
}
