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

use egui::{Color32, CornerRadius, Margin, RichText, ScrollArea, Stroke, Vec2};

use super::icons::AppIconCache;
use crate::i18n::{pefl_valid_days_notice, t, TextKey};
use crate::license::{
    current_epoch_secs, days_remaining, full_license_text, PEFL_SPEC_URL, PROJECT_REPO_URL,
};
use crate::models::{
    slugify, AppKind, DiscoverySource, JsRunnerKind, Language, ManagedApp, RunnerStatus,
    UpdateConfig, VersionSpec,
};
use crate::scanner::friendly_js_display_name;

fn draw_icon_picker_row(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    lang: Language,
    icon_str: &mut String,
    icon_cache: &mut AppIconCache,
    input_width: f32,
) {
    ui.label(t(lang, TextKey::FieldCustomIcon));
    ui.horizontal(|ui| {
        let trimmed = icon_str.trim();
        if !trimmed.is_empty() {
            let path = PathBuf::from(trimmed);
            if let Some(tex) = icon_cache.get_or_load_path(ctx, &path) {
                ui.add(
                    egui::Image::new(tex)
                        .fit_to_exact_size(Vec2::splat(36.0))
                        .corner_radius(CornerRadius::same(6)),
                );
            }
        }
        ui.add(egui::TextEdit::singleline(icon_str).desired_width(input_width));
        if ui.button(t(lang, TextKey::BtnBrowse)).clicked() {
            if let Some(file) = rfd::FileDialog::new()
                .add_filter(
                    "Icons",
                    &[
                        "png", "svg", "ico", "jpg", "jpeg", "webp", "PNG", "SVG", "ICO", "JPG",
                        "JPEG", "WEBP",
                    ],
                )
                .pick_file()
            {
                *icon_str = file.to_string_lossy().into_owned();
            }
        }
        if ui.button(t(lang, TextKey::BtnClear)).clicked() {
            icon_str.clear();
        }
    });
}

/// State for the PEFL Clause 3 foreground startup EULA check.
pub struct PeflGateState {
    pub agreed_checkbox: bool,
    pub remember_7_days: bool,
    pub view_language: Language,
}

impl PeflGateState {
    pub fn new(lang: Language) -> Self {
        Self {
            agreed_checkbox: false,
            remember_7_days: true,
            view_language: lang,
        }
    }
}

pub enum PeflGateAction {
    None,
    Accepted { remember_7_days: bool },
    Declined,
    SwitchedLanguage(Language),
}

/// Renders the mandatory foreground PEFL v1.0 startup license modal.
pub fn show_pefl_gate(ctx: &egui::Context, state: &mut PeflGateState) -> PeflGateAction {
    let mut action = PeflGateAction::None;
    let lang = state.view_language;

    egui::CentralPanel::default().show(ctx, |ui| {
        ui.vertical_centered(|ui| {
            ui.set_max_width(820.0);
            ui.add_space(12.0);

            ui.horizontal(|ui| {
                ui.heading(
                    RichText::new(t(lang, TextKey::PeflHeaderTitle))
                        .size(22.0)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .selectable_label(state.view_language == Language::It, "Italiano")
                        .clicked()
                    {
                        state.view_language = Language::It;
                        action = PeflGateAction::SwitchedLanguage(Language::It);
                    }
                    if ui
                        .selectable_label(state.view_language == Language::En, "English")
                        .clicked()
                    {
                        state.view_language = Language::En;
                        action = PeflGateAction::SwitchedLanguage(Language::En);
                    }
                });
            });

            ui.add_space(4.0);
            ui.label(t(lang, TextKey::PeflHeaderSubtitle));
            ui.add_space(8.0);

            egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(16, 185, 129, 25))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(16, 185, 129)))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(t(lang, TextKey::PeflPersonalSummary))
                            .color(Color32::from_rgb(16, 185, 129))
                            .strong(),
                    );
                });

            ui.add_space(6.0);
            egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(239, 68, 68, 25))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(239, 68, 68)))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(t(lang, TextKey::PeflCorporateWarning))
                            .color(Color32::from_rgb(239, 68, 68))
                            .strong(),
                    );
                });

            ui.add_space(6.0);
            ui.label(RichText::new(t(lang, TextKey::PeflAuthorAttribution)).small());
            ui.add_space(8.0);

            ui.label(RichText::new(t(lang, TextKey::PeflFullTextHeading)).strong());
            ui.add_space(4.0);

            egui::Frame::group(ui.style())
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .max_height(260.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(full_license_text(lang))
                                    .monospace()
                                    .size(12.0),
                            );
                        });
                });

            ui.add_space(10.0);
            ui.checkbox(
                &mut state.agreed_checkbox,
                RichText::new(t(lang, TextKey::PeflAcceptCheckbox)).strong(),
            );
            ui.checkbox(
                &mut state.remember_7_days,
                t(lang, TextKey::PeflRememberCheckbox),
            );

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button(t(lang, TextKey::PeflBtnDeclineExit)).clicked() {
                    action = PeflGateAction::Declined;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let accept_btn =
                        egui::Button::new(RichText::new(t(lang, TextKey::PeflBtnAccept)).strong());
                    if ui.add_enabled(state.agreed_checkbox, accept_btn).clicked() {
                        action = PeflGateAction::Accepted {
                            remember_7_days: state.remember_7_days,
                        };
                    }
                });
            });
        });
    });

    action
}

/// Modal state for creating or editing a system launcher & app options.
pub struct LauncherEditorState {
    pub app_id: String,
    pub is_edit: bool,
    pub name: String,
    pub description: String,
    pub categories_csv: String,
    pub extra_args_str: String,
    pub working_dir_str: String,
    pub custom_icon_str: String,
    pub custom_port_str: String,
    pub custom_url_str: String,
    pub update_url_str: String,
    pub terminal: bool,
    pub is_js_runner: bool,
    pub version_mode_idx: usize, // 0=Default, 1=Latest, 2=Pinned
    pub pinned_version: String,
    pub preview_wrapper: String,
    pub preview_desktop_or_lnk: String,
}

impl LauncherEditorState {
    pub fn from_app(app: &ManagedApp) -> Self {
        let is_edit = app.has_active_launcher();
        let categories_csv = app
            .launcher
            .as_ref()
            .map(|l| l.categories.join(", "))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Utility".to_string());
        let terminal = app.launcher.as_ref().map_or_else(
            || {
                matches!(
                    app.kind,
                    AppKind::CliCommand {
                        run_in_terminal: true,
                        ..
                    }
                )
            },
            |l| l.terminal,
        );
        let extra_args_str = shlex::try_join(app.kind.extra_args().iter().map(String::as_str))
            .unwrap_or_else(|_| app.kind.extra_args().join(" "));
        let working_dir_str = app
            .kind
            .working_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let custom_icon_str = app
            .icon_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let custom_port_str = app.custom_port.map(|p| p.to_string()).unwrap_or_default();
        let custom_url_str = app.custom_url.clone().unwrap_or_default();
        let update_url_str = app.update.update_url.clone().unwrap_or_default();

        let (is_js_runner, version_mode_idx, pinned_version) = match &app.kind {
            AppKind::JsRunner { version_spec, .. } => match version_spec {
                VersionSpec::Default => (true, 0, String::new()),
                VersionSpec::Latest => (true, 1, String::new()),
                VersionSpec::Pinned(v) => (true, 2, v.clone()),
            },
            AppKind::AppImage { .. } | AppKind::CliCommand { .. } => (false, 0, String::new()),
        };

        let preview_wrapper = app
            .launcher
            .as_ref()
            .and_then(|l| l.wrapper_script.as_ref())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let preview_desktop_or_lnk = app
            .launcher
            .as_ref()
            .and_then(|l| {
                l.desktop_file
                    .as_ref()
                    .or(l.windows_lnk.as_ref())
                    .or(l.macos_app_bundle.as_ref())
            })
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();

        Self {
            app_id: app.id.clone(),
            is_edit,
            name: app.name.clone(),
            description: app.description.clone(),
            categories_csv,
            extra_args_str,
            working_dir_str,
            custom_icon_str,
            custom_port_str,
            custom_url_str,
            update_url_str,
            terminal,
            is_js_runner,
            version_mode_idx,
            pinned_version,
            preview_wrapper,
            preview_desktop_or_lnk,
        }
    }

    pub fn parsed_extra_args(&self) -> Vec<String> {
        shlex::split(self.extra_args_str.trim()).unwrap_or_else(|| {
            self.extra_args_str
                .split_whitespace()
                .map(String::from)
                .collect()
        })
    }

    pub fn parsed_categories(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .categories_csv
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if out.is_empty() {
            out.push("Utility".to_string());
        }
        out
    }

    pub fn parsed_version_spec(&self) -> VersionSpec {
        match self.version_mode_idx {
            1 => VersionSpec::Latest,
            2 => VersionSpec::Pinned(self.pinned_version.trim().to_string()),
            _ => VersionSpec::Default,
        }
    }
}

pub enum LauncherEditorAction {
    None,
    Save,
    RemoveLauncher,
    Cancel,
}

pub fn show_launcher_editor_modal(
    ctx: &egui::Context,
    lang: Language,
    state: &mut LauncherEditorState,
    icon_cache: &mut AppIconCache,
) -> LauncherEditorAction {
    let mut action = LauncherEditorAction::None;
    let title = if state.is_edit {
        t(lang, TextKey::LauncherModalEditTitle)
    } else {
        t(lang, TextKey::LauncherModalCreateTitle)
    };

    egui::Window::new(title)
        .collapsible(false)
        .resizable(true)
        .default_width(540.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                ui.label(t(lang, TextKey::FieldDisplayName));
                ui.text_edit_singleline(&mut state.name);

                ui.add_space(6.0);
                ui.label(t(lang, TextKey::FieldDescription));
                ui.text_edit_singleline(&mut state.description);

                ui.add_space(6.0);
                ui.label(t(lang, TextKey::FieldCategories));
                ui.text_edit_singleline(&mut state.categories_csv);

                ui.add_space(6.0);
                ui.label(t(lang, TextKey::FieldExtraArgs));
                ui.text_edit_singleline(&mut state.extra_args_str);

                ui.add_space(6.0);
                ui.label(t(lang, TextKey::FieldWorkingDir));
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut state.working_dir_str);
                    if ui.button(t(lang, TextKey::BtnBrowse)).clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            state.working_dir_str = dir.to_string_lossy().into_owned();
                        }
                    }
                    if ui.button(t(lang, TextKey::BtnClear)).clicked() {
                        state.working_dir_str.clear();
                    }
                });

                ui.add_space(6.0);
                draw_icon_picker_row(ui, ctx, lang, &mut state.custom_icon_str, icon_cache, 280.0);

                ui.add_space(6.0);
                ui.label(t(lang, TextKey::FieldCustomPort));
                ui.text_edit_singleline(&mut state.custom_port_str);

                ui.add_space(6.0);
                ui.label(t(lang, TextKey::FieldTargetUrl));
                ui.add(
                    egui::TextEdit::singleline(&mut state.custom_url_str)
                        .hint_text(t(lang, TextKey::FieldTargetUrlHint)),
                );
                let preview_port = state
                    .custom_port_str
                    .trim()
                    .parse::<u16>()
                    .ok()
                    .filter(|&p| p > 0);
                let preview_args = state.parsed_extra_args();
                if let Some((preview_url, arg_override)) =
                    crate::process_manager::preview_target_url(
                        preview_port,
                        Some(&state.custom_url_str),
                        &preview_args,
                    )
                {
                    let mut preview_line = format!(
                        "{}: {}",
                        t(lang, TextKey::TargetUrlPreviewLabel),
                        preview_url
                    );
                    if arg_override.is_some() {
                        preview_line.push_str(&format!(
                            "  ({})",
                            t(lang, TextKey::TargetUrlArgOverrideNote)
                        ));
                    }
                    ui.label(
                        RichText::new(preview_line)
                            .small()
                            .monospace()
                            .color(Color32::from_rgb(14, 165, 233)),
                    );
                }

                if state.is_js_runner {
                    ui.add_space(6.0);
                    ui.label(t(lang, TextKey::FieldVersionSpec));
                    ui.horizontal(|ui| {
                        ui.radio_value(
                            &mut state.version_mode_idx,
                            0,
                            t(lang, TextKey::VersionDefault),
                        );
                        ui.radio_value(
                            &mut state.version_mode_idx,
                            1,
                            t(lang, TextKey::VersionLatest),
                        );
                        ui.radio_value(
                            &mut state.version_mode_idx,
                            2,
                            t(lang, TextKey::VersionPinned),
                        );
                    });
                    if state.version_mode_idx == 2 {
                        ui.label(t(lang, TextKey::FieldPinnedVersion));
                        ui.text_edit_singleline(&mut state.pinned_version);
                    }
                } else {
                    ui.add_space(6.0);
                    ui.label(t(lang, TextKey::FieldUpdateUrl));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.update_url_str)
                            .hint_text(t(lang, TextKey::FieldUpdateUrlHint)),
                    );
                }

                ui.add_space(6.0);
                ui.checkbox(&mut state.terminal, t(lang, TextKey::FieldTerminalMode));

                if !state.preview_wrapper.is_empty() || !state.preview_desktop_or_lnk.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(t(lang, TextKey::LauncherPreviewHeading))
                            .small()
                            .strong(),
                    );
                    if !state.preview_desktop_or_lnk.is_empty() {
                        ui.label(
                            RichText::new(&state.preview_desktop_or_lnk)
                                .small()
                                .monospace(),
                        );
                    }
                    if !state.preview_wrapper.is_empty() {
                        ui.label(RichText::new(&state.preview_wrapper).small().monospace());
                    }
                }
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(t(lang, TextKey::BtnCancel)).clicked() {
                    action = LauncherEditorAction::Cancel;
                }
                if state.is_edit && ui.button(t(lang, TextKey::BtnRemoveLauncher)).clicked() {
                    action = LauncherEditorAction::RemoveLauncher;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button(RichText::new(t(lang, TextKey::BtnSaveLauncher)).strong())
                        .clicked()
                    {
                        action = LauncherEditorAction::Save;
                    }
                });
            });
        });

    action
}

/// View state for adding a JS Runner app (`npx`, `bunx`, `pnpx`).
pub struct AddJsAppState {
    pub runner: JsRunnerKind,
    pub package: String,
    pub name: String,
    pub description: String,
    pub version_mode_idx: usize,
    pub pinned_version: String,
    pub extra_args: String,
    pub custom_icon: String,
    pub create_launcher_now: bool,
    pub error: Option<String>,
}

impl Default for AddJsAppState {
    fn default() -> Self {
        Self {
            runner: JsRunnerKind::Npx,
            package: String::new(),
            name: String::new(),
            description: String::new(),
            version_mode_idx: 0,
            pinned_version: String::new(),
            extra_args: String::new(),
            custom_icon: String::new(),
            create_launcher_now: true,
            error: None,
        }
    }
}

pub enum AddJsAction {
    None,
    Create(Box<ManagedApp>, bool),
}

pub fn show_add_js_view(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    lang: Language,
    state: &mut AddJsAppState,
    runners: &[RunnerStatus],
    icon_cache: &mut AppIconCache,
) -> AddJsAction {
    let mut action = AddJsAction::None;

    ui.heading(t(lang, TextKey::AddJsTitle));
    ui.label(t(lang, TextKey::AddJsSubtitle));
    ui.add_space(10.0);

    ui.label(RichText::new(t(lang, TextKey::FieldRunner)).strong());
    ui.horizontal(|ui| {
        for &kind in JsRunnerKind::all() {
            let available = runners
                .iter()
                .find(|r| r.kind == kind)
                .is_some_and(|r| r.available);
            let label = if available {
                format!(
                    "{} ({})",
                    kind.display_name(),
                    t(lang, TextKey::RunnerReady)
                )
            } else {
                format!(
                    "{} ({})",
                    kind.display_name(),
                    t(lang, TextKey::RunnerMissing)
                )
            };
            ui.radio_value(&mut state.runner, kind, label);
        }
    });

    let selected_available = runners
        .iter()
        .find(|r| r.kind == state.runner)
        .is_some_and(|r| r.available);
    if !selected_available {
        ui.label(
            RichText::new(t(lang, TextKey::RunnerUnavailableWarn))
                .color(Color32::from_rgb(245, 158, 11))
                .small(),
        );
    }

    ui.add_space(8.0);
    ui.label(RichText::new(t(lang, TextKey::FieldPackageName)).strong());
    let pkg_resp = ui.add(
        egui::TextEdit::singleline(&mut state.package)
            .desired_width(440.0)
            .hint_text(t(lang, TextKey::FieldPackageHint)),
    );
    if pkg_resp.changed() && state.name.trim().is_empty() {
        // Don't overwrite once user typed a custom name; leave name blank for auto-suggestion
    }

    ui.add_space(6.0);
    ui.label(t(lang, TextKey::FieldDisplayName));
    let suggested = if state.package.trim().is_empty() {
        "My Tool".to_string()
    } else {
        friendly_js_display_name(state.package.trim())
    };
    ui.add(
        egui::TextEdit::singleline(&mut state.name)
            .desired_width(440.0)
            .hint_text(suggested),
    );

    ui.add_space(6.0);
    ui.label(t(lang, TextKey::FieldDescription));
    ui.add(egui::TextEdit::singleline(&mut state.description).desired_width(440.0));

    ui.add_space(6.0);
    ui.label(t(lang, TextKey::FieldVersionSpec));
    ui.horizontal(|ui| {
        ui.radio_value(
            &mut state.version_mode_idx,
            0,
            t(lang, TextKey::VersionDefault),
        );
        ui.radio_value(
            &mut state.version_mode_idx,
            1,
            t(lang, TextKey::VersionLatest),
        );
        ui.radio_value(
            &mut state.version_mode_idx,
            2,
            t(lang, TextKey::VersionPinned),
        );
    });
    if state.version_mode_idx == 2 {
        ui.label(t(lang, TextKey::FieldPinnedVersion));
        ui.add(egui::TextEdit::singleline(&mut state.pinned_version).desired_width(220.0));
    }

    ui.add_space(6.0);
    ui.label(t(lang, TextKey::FieldExtraArgs));
    ui.add(egui::TextEdit::singleline(&mut state.extra_args).desired_width(440.0));

    ui.add_space(6.0);
    draw_icon_picker_row(ui, ctx, lang, &mut state.custom_icon, icon_cache, 310.0);

    ui.add_space(8.0);
    ui.checkbox(
        &mut state.create_launcher_now,
        t(lang, TextKey::FieldCreateLauncherNow),
    );

    if let Some(err) = &state.error {
        ui.add_space(6.0);
        ui.label(RichText::new(err).color(Color32::from_rgb(239, 68, 68)));
    }

    ui.add_space(12.0);
    if ui
        .button(RichText::new(t(lang, TextKey::BtnAddApp)).strong())
        .clicked()
    {
        let pkg = state.package.trim().to_string();
        if pkg.is_empty() {
            state.error = Some(t(lang, TextKey::ErrPackageRequired).to_string());
        } else {
            let name = if state.name.trim().is_empty() {
                friendly_js_display_name(&pkg)
            } else {
                state.name.trim().to_string()
            };
            let version_spec = match state.version_mode_idx {
                1 => VersionSpec::Latest,
                2 => VersionSpec::Pinned(state.pinned_version.trim().to_string()),
                _ => VersionSpec::Default,
            };
            let extra_args = shlex::split(state.extra_args.trim()).unwrap_or_else(|| {
                state
                    .extra_args
                    .split_whitespace()
                    .map(String::from)
                    .collect()
            });
            let icon_path = Some(PathBuf::from(state.custom_icon.trim())).filter(|p| p.is_file());

            let app = ManagedApp {
                id: format!("js:{}:{pkg}", state.runner.executable_name()),
                name,
                description: state.description.trim().to_string(),
                kind: AppKind::JsRunner {
                    runner: state.runner,
                    package: pkg.clone(),
                    version_spec,
                    extra_args,
                    binary_name: Some(pkg.rsplit('/').next().unwrap_or(&pkg).to_string()),
                    working_dir: None,
                },
                launcher: None,
                icon_path,
                update: UpdateConfig::default(),
                discovered_source: DiscoverySource::Manual,
                favorite: false,
                custom_port: None,
                custom_url: None,
                notes: String::new(),
            };
            state.error = None;
            action = AddJsAction::Create(Box::new(app), state.create_launcher_now);
        }
    }

    action
}

/// View state for adding a local AppImage or downloading one from a direct/GitHub URL.
pub struct AddAppImageState {
    pub download_mode: bool,
    pub local_path: String,
    pub download_url: String,
    pub target_folder: String,
    pub name: String,
    pub update_url: String,
    pub custom_icon: String,
    pub create_launcher_now: bool,
    pub downloading: bool,
    pub progress_bytes: u64,
    pub progress_total: Option<u64>,
    pub error: Option<String>,
}

impl AddAppImageState {
    pub fn with_default_folder(default_folder: PathBuf) -> Self {
        Self {
            download_mode: false,
            local_path: String::new(),
            download_url: String::new(),
            target_folder: default_folder.to_string_lossy().into_owned(),
            name: String::new(),
            update_url: String::new(),
            custom_icon: String::new(),
            create_launcher_now: true,
            downloading: false,
            progress_bytes: 0,
            progress_total: None,
            error: None,
        }
    }
}

pub enum AddAppImageAction {
    None,
    RegisterLocal(Box<ManagedApp>, bool),
    StartDownload {
        url: String,
        target_folder: PathBuf,
        display_name: String,
        save_update_url: String,
        custom_icon: Option<PathBuf>,
        create_launcher: bool,
    },
}

pub fn show_add_appimage_view(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    lang: Language,
    state: &mut AddAppImageState,
    icon_cache: &mut AppIconCache,
) -> AddAppImageAction {
    let mut action = AddAppImageAction::None;

    ui.heading(t(lang, TextKey::AddAppImageTitle));
    ui.label(t(lang, TextKey::AddAppImageSubtitle));
    #[cfg(target_os = "macos")]
    {
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(59, 130, 246, 20))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(59, 130, 246)))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(t(lang, TextKey::MacOsAppImageNote))
                        .color(Color32::from_rgb(96, 165, 250))
                        .small(),
                );
            });
    }
    ui.add_space(10.0);

    ui.horizontal(|ui| {
        ui.selectable_value(
            &mut state.download_mode,
            false,
            t(lang, TextKey::ModeLocalFile),
        );
        ui.selectable_value(
            &mut state.download_mode,
            true,
            t(lang, TextKey::ModeDownloadUrl),
        );
    });
    ui.add_space(8.0);

    if !state.download_mode {
        ui.label(RichText::new(t(lang, TextKey::FieldLocalAppImagePath)).strong());
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut state.local_path).desired_width(400.0));
            if ui.button(t(lang, TextKey::BtnBrowse)).clicked() {
                if let Some(file) = rfd::FileDialog::new()
                    .add_filter("AppImage", &["AppImage", "appimage"])
                    .pick_file()
                {
                    if state.name.trim().is_empty() {
                        if let Some(fname) = file.file_name().and_then(|n| n.to_str()) {
                            state.name = crate::scanner::clean_appimage_display_name(fname);
                        }
                    }
                    state.local_path = file.to_string_lossy().into_owned();
                }
            }
        });

        ui.add_space(6.0);
        ui.label(t(lang, TextKey::FieldDisplayName));
        ui.add(egui::TextEdit::singleline(&mut state.name).desired_width(400.0));

        ui.add_space(6.0);
        ui.label(t(lang, TextKey::FieldUpdateUrl));
        ui.add(
            egui::TextEdit::singleline(&mut state.update_url)
                .desired_width(400.0)
                .hint_text(t(lang, TextKey::FieldUpdateUrlHint)),
        );

        ui.add_space(6.0);
        draw_icon_picker_row(ui, ctx, lang, &mut state.custom_icon, icon_cache, 310.0);

        ui.add_space(8.0);
        ui.checkbox(
            &mut state.create_launcher_now,
            t(lang, TextKey::FieldCreateLauncherNow),
        );

        if let Some(err) = &state.error {
            ui.add_space(6.0);
            ui.label(RichText::new(err).color(Color32::from_rgb(239, 68, 68)));
        }

        ui.add_space(12.0);
        if ui
            .button(RichText::new(t(lang, TextKey::BtnAddLocalAppImage)).strong())
            .clicked()
        {
            let p = PathBuf::from(state.local_path.trim());
            if state.local_path.trim().is_empty() || !p.is_file() {
                state.error = Some(t(lang, TextKey::ErrPathRequired).to_string());
            } else {
                let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("AppImage");
                let display = if state.name.trim().is_empty() {
                    crate::scanner::clean_appimage_display_name(fname)
                } else {
                    state.name.trim().to_string()
                };
                let update_url =
                    Some(state.update_url.trim().to_string()).filter(|s| !s.is_empty());
                let icon_path =
                    Some(PathBuf::from(state.custom_icon.trim())).filter(|p| p.is_file());

                let app = ManagedApp {
                    id: format!("appimage:{}", slugify(fname)),
                    name: display,
                    description: format!("AppImage ({})", p.display()),
                    kind: AppKind::AppImage {
                        path: p,
                        extra_args: Vec::new(),
                        working_dir: None,
                    },
                    launcher: None,
                    icon_path,
                    update: UpdateConfig {
                        update_url,
                        ..UpdateConfig::default()
                    },
                    discovered_source: DiscoverySource::Manual,
                    favorite: false,
                    custom_port: None,
                    custom_url: None,
                    notes: String::new(),
                };
                state.error = None;
                action = AddAppImageAction::RegisterLocal(Box::new(app), state.create_launcher_now);
            }
        }
    } else {
        ui.label(RichText::new(t(lang, TextKey::FieldDownloadUrl)).strong());
        ui.add(
            egui::TextEdit::singleline(&mut state.download_url)
                .desired_width(460.0)
                .hint_text(t(lang, TextKey::FieldDownloadUrlHint)),
        );

        ui.add_space(6.0);
        ui.label(t(lang, TextKey::FieldTargetFolder));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut state.target_folder).desired_width(380.0));
            if ui.button(t(lang, TextKey::BtnBrowse)).clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    state.target_folder = dir.to_string_lossy().into_owned();
                }
            }
        });

        ui.add_space(6.0);
        ui.label(t(lang, TextKey::FieldDisplayName));
        ui.add(egui::TextEdit::singleline(&mut state.name).desired_width(400.0));

        ui.add_space(6.0);
        draw_icon_picker_row(ui, ctx, lang, &mut state.custom_icon, icon_cache, 310.0);

        ui.add_space(8.0);
        ui.checkbox(
            &mut state.create_launcher_now,
            t(lang, TextKey::FieldCreateLauncherNow),
        );

        if state.downloading {
            ui.add_space(8.0);
            let frac = state
                .progress_total
                .filter(|&tot| tot > 0)
                .map(|tot| (state.progress_bytes as f32 / tot as f32).clamp(0.0, 1.0))
                .unwrap_or(0.0);
            ui.add(
                egui::ProgressBar::new(frac)
                    .text(format!(
                        "{} ({:.1} MB)",
                        t(lang, TextKey::DownloadingLabel),
                        state.progress_bytes as f64 / (1024.0 * 1024.0)
                    ))
                    .animate(true),
            );
        }

        if let Some(err) = &state.error {
            ui.add_space(6.0);
            ui.label(RichText::new(err).color(Color32::from_rgb(239, 68, 68)));
        }

        ui.add_space(12.0);
        let btn = egui::Button::new(RichText::new(t(lang, TextKey::BtnDownloadInstall)).strong());
        if ui.add_enabled(!state.downloading, btn).clicked() {
            let url = state.download_url.trim().to_string();
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                state.error = Some(t(lang, TextKey::ErrUrlRequired).to_string());
            } else {
                let custom_icon =
                    Some(PathBuf::from(state.custom_icon.trim())).filter(|p| p.is_file());
                state.error = None;
                state.downloading = true;
                state.progress_bytes = 0;
                state.progress_total = None;
                action = AddAppImageAction::StartDownload {
                    url: url.clone(),
                    target_folder: PathBuf::from(state.target_folder.trim()),
                    display_name: state.name.trim().to_string(),
                    save_update_url: url,
                    custom_icon,
                    create_launcher: state.create_launcher_now,
                };
            }
        }
    }

    action
}

pub enum AboutAction {
    None,
    ReviewEulaPrompt,
}

/// Renders the About & PEFL v1.0 License view inside the main window.
pub fn show_about_license_view(
    ui: &mut egui::Ui,
    lang: Language,
    pefl_accepted_at: Option<u64>,
) -> AboutAction {
    let mut action = AboutAction::None;

    ui.heading(t(lang, TextKey::AboutTitle));
    ui.add_space(6.0);
    ui.label(t(lang, TextKey::AboutDescription));
    ui.add_space(8.0);

    ui.horizontal(|ui| {
        ui.hyperlink_to(t(lang, TextKey::AboutRepoLink), PROJECT_REPO_URL);
        ui.separator();
        ui.hyperlink_to(t(lang, TextKey::AboutPeflSpecLink), PEFL_SPEC_URL);
    });

    ui.add_space(6.0);
    ui.label(RichText::new(t(lang, TextKey::AboutAuthorLabel)).strong());
    ui.horizontal(|ui| {
        ui.label(t(lang, TextKey::AboutContactEmail));
        ui.separator();
        ui.label(t(lang, TextKey::AboutContactPhone));
    });

    ui.add_space(8.0);
    let rem = days_remaining(pefl_accepted_at, current_epoch_secs());
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{}:", t(lang, TextKey::AboutAcceptanceStatus))).strong());
        ui.label(pefl_valid_days_notice(lang, rem));
        if ui.button(t(lang, TextKey::AboutReaffirmLicense)).clicked() {
            action = AboutAction::ReviewEulaPrompt;
        }
    });

    ui.add_space(10.0);
    egui::Frame::group(ui.style())
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .max_height(360.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(full_license_text(lang))
                            .monospace()
                            .size(12.0),
                    );
                });
        });

    action
}

/// Deferred launcher creation payload awaiting user confirmation to move a Downloads AppImage.
pub enum PendingLauncherCreation {
    FromEditor(Box<LauncherEditorState>),
    FromRegisterLocal(Box<ManagedApp>),
}

/// Modal state asking whether to relocate an AppImage from Downloads into `~/Applications`.
pub struct MoveAppImagePromptState {
    pub app_name: String,
    pub current_path: PathBuf,
    pub target_dir: PathBuf,
    pub target_path: PathBuf,
    pub pending: PendingLauncherCreation,
}

pub enum MoveAppImageAction {
    None,
    MoveAndCreate,
    KeepInDownloadsAndCreate,
    Cancel,
}

pub fn show_move_appimage_prompt(
    ctx: &egui::Context,
    lang: Language,
    state: &MoveAppImagePromptState,
) -> MoveAppImageAction {
    let mut action = MoveAppImageAction::None;

    egui::Window::new(t(lang, TextKey::MoveAppImageModalTitle))
        .collapsible(false)
        .resizable(false)
        .default_width(520.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.label(RichText::new(&state.app_name).size(15.0).strong());
            ui.add_space(6.0);
            ui.label(t(lang, TextKey::MoveAppImageModalBody));
            ui.add_space(8.0);

            egui::Frame::group(ui.style())
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("{}:", t(lang, TextKey::MoveAppImageCurrentLabel)))
                            .small()
                            .strong(),
                    );
                    ui.label(
                        RichText::new(state.current_path.to_string_lossy().as_ref())
                            .small()
                            .monospace(),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("{}:", t(lang, TextKey::MoveAppImageTargetLabel)))
                            .small()
                            .strong(),
                    );
                    ui.label(
                        RichText::new(state.target_path.to_string_lossy().as_ref())
                            .small()
                            .monospace()
                            .color(Color32::from_rgb(16, 185, 129)),
                    );
                });

            ui.add_space(10.0);
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if ui.button(t(lang, TextKey::BtnCancel)).clicked() {
                    action = MoveAppImageAction::Cancel;
                }
                if ui
                    .button(t(lang, TextKey::BtnKeepAndCreateLauncher))
                    .clicked()
                {
                    action = MoveAppImageAction::KeepInDownloadsAndCreate;
                }
                if ui
                    .button(RichText::new(t(lang, TextKey::BtnMoveAndCreateLauncher)).strong())
                    .clicked()
                {
                    action = MoveAppImageAction::MoveAndCreate;
                }
            });
        });

    action
}
