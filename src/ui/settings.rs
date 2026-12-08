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

use std::path::PathBuf;

use egui::{Color32, RichText, ScrollArea};

use crate::i18n::{t, TextKey};
use crate::models::{AppConfig, Language, LanguagePreference, RunnerStatus};
use crate::scanner::default_appimage_folders;

#[derive(Default)]
pub struct SettingsViewState {
    pub manual_folder_input: String,
}

pub enum SettingsAction {
    None,
    ChangedAndRescan,
    ChangedOnly,
    RefreshRunners,
}

pub fn show_settings_view(
    ui: &mut egui::Ui,
    lang: Language,
    config: &mut AppConfig,
    runners: &[RunnerStatus],
    tray_active: bool,
    tray_fallback_reason: Option<&str>,
    state: &mut SettingsViewState,
) -> SettingsAction {
    let mut action = SettingsAction::None;

    ui.heading(t(lang, TextKey::SettingsTitle));
    ui.add_space(8.0);

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // 1. Language & Theme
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
            });

            ui.add_space(10.0);

            // 2. Tray & Browser Behavior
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

            // 3. Monitored AppImage Folders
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

            // 4. Detected JS Runners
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
                                    "✕ {} — {}",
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
