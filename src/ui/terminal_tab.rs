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

use std::collections::HashMap;
use std::path::PathBuf;

use egui::{Color32, CornerRadius, Margin, RichText, ScrollArea, Stroke};

use crate::i18n::{format_memory_mb, running_on_port, t, TextKey};
use crate::launcher::is_http_url;
use crate::models::{
    slugify, AppKind, AppSequence, CliCheckStatus, DiscoverySource, Language, ManagedApp,
    RunningAppState, SequenceStep, SequenceStepTarget, SystemDesktopApp, UpdateConfig,
};
use crate::ui::draw_pill;
use crate::ui::icons::AppIconCache;
use crate::ui::modals::{draw_icon_picker_row, field_hint};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TerminalSubTab {
    #[default]
    CliPrograms,
    Sequences,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PickerSource {
    #[default]
    CliPrograms,
    ManagedApps,
    DesktopApps,
    WebUrl,
}

#[derive(Default)]
pub struct CliEditorState {
    pub editing_id: Option<String>,
    pub name: String,
    pub command: String,
    pub args: String,
    pub working_dir: String,
    pub custom_port: String,
    pub custom_url: String,
    pub description: String,
    pub run_in_terminal: bool,
    pub clean_library_env: bool,
    pub custom_env_vars_str: String,
    pub probing: bool,
    pub probe_status: Option<String>,
    pub check_result: Option<CliCheckStatus>,
    pub error: Option<String>,
}

impl CliEditorState {
    pub fn from_app(app: &ManagedApp, status: Option<&CliCheckStatus>) -> Self {
        if let AppKind::CliCommand {
            command,
            extra_args,
            working_dir,
            run_in_terminal,
        } = &app.kind
        {
            Self {
                editing_id: Some(app.id.clone()),
                name: app.name.clone(),
                command: command.clone(),
                args: shlex::try_join(extra_args.iter().map(String::as_str))
                    .unwrap_or_else(|_| extra_args.join(" ")),
                working_dir: working_dir
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                custom_port: app.custom_port.map(|p| p.to_string()).unwrap_or_default(),
                custom_url: app.custom_url.clone().unwrap_or_default(),
                description: app.description.clone(),
                run_in_terminal: *run_in_terminal,
                clean_library_env: app.effective_clean_library_env(),
                custom_env_vars_str: app.custom_env_vars.join("\n"),
                probing: false,
                probe_status: None,
                check_result: status.cloned(),
                error: None,
            }
        } else {
            Self::default()
        }
    }
}

#[derive(Clone)]
pub struct EditableSequenceStep {
    pub target: SequenceStepTarget,
    pub wait_after_secs: u64,
    pub wait_port_str: String,
    pub port_timeout_secs: u64,
    pub skip_if_running: bool,
}

impl EditableSequenceStep {
    pub fn from_step(step: &SequenceStep) -> Self {
        Self {
            target: step.target.clone(),
            wait_after_secs: step.wait_after_secs,
            wait_port_str: step
                .wait_for_port
                .map(|p| p.to_string())
                .unwrap_or_default(),
            port_timeout_secs: step.port_timeout_secs,
            skip_if_running: step.skip_if_running,
        }
    }

    pub fn to_step(&self) -> SequenceStep {
        SequenceStep {
            target: self.target.clone(),
            wait_after_secs: self.wait_after_secs,
            wait_for_port: self
                .wait_port_str
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|&p| p > 0),
            port_timeout_secs: self.port_timeout_secs.max(1),
            skip_if_running: self.skip_if_running,
        }
    }

    pub fn display_label(&self) -> String {
        self.to_step().display_label()
    }
}

pub struct SequenceEditorState {
    pub editing_id: Option<String>,
    pub name: String,
    pub description: String,
    pub custom_icon: String,
    pub icon_fetching: bool,
    pub steps: Vec<EditableSequenceStep>,
    pub picker_source: PickerSource,
    pub picker_search: String,
    pub picker_url: String,
    pub picker_wait_secs: u64,
    pub picker_wait_port: String,
    pub picker_port_timeout: u64,
    pub picker_skip_running: bool,
    pub error: Option<String>,
}

impl Default for SequenceEditorState {
    fn default() -> Self {
        Self {
            editing_id: None,
            name: String::new(),
            description: String::new(),
            custom_icon: String::new(),
            icon_fetching: false,
            steps: Vec::new(),
            picker_source: PickerSource::CliPrograms,
            picker_search: String::new(),
            picker_url: "http://localhost:8000".to_string(),
            picker_wait_secs: 2,
            picker_wait_port: String::new(),
            picker_port_timeout: 20,
            picker_skip_running: true,
            error: None,
        }
    }
}

impl SequenceEditorState {
    pub fn from_sequence(seq: &AppSequence) -> Self {
        Self {
            editing_id: Some(seq.id.clone()),
            name: seq.name.clone(),
            description: seq.description.clone(),
            custom_icon: seq
                .icon_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            icon_fetching: false,
            steps: seq
                .steps
                .iter()
                .map(EditableSequenceStep::from_step)
                .collect(),
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub struct TerminalTabState {
    pub subtab: TerminalSubTab,
    pub cli_editor: CliEditorState,
    pub seq_editor: Option<SequenceEditorState>,
}

pub enum TerminalTabAction {
    None,
    CheckCliInput(String),
    ProbeCliTarget {
        command: String,
        args: Vec<String>,
        editing_id: Option<String>,
    },
    SaveCliApp(Box<ManagedApp>),
    VerifyCliApp(String),
    LaunchApp(String),
    StopApp(String, bool),
    OpenUrl(String),
    EditAppLauncher(Box<ManagedApp>),
    RemoveCliApp(String),
    RequestDesktopAppsScan,
    FetchSequenceIcon(String),
    SaveSequence {
        seq: Box<AppSequence>,
        custom_icon_url: Option<String>,
    },
    RemoveSequence(String),
    RunSequence(String),
    StopSequence(String),
    CreateSequenceLauncher(String),
    RemoveSequenceLauncher(String),
}

#[allow(clippy::too_many_arguments)]
pub fn show_terminal_and_sequences_tab(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    lang: Language,
    apps: &[ManagedApp],
    cli_statuses: &HashMap<String, CliCheckStatus>,
    running_states: &HashMap<String, RunningAppState>,
    sequences: &[AppSequence],
    running_sequences: &HashMap<String, String>,
    system_desktop_apps: Option<&[SystemDesktopApp]>,
    desktop_apps_scanning: bool,
    icon_cache: &mut AppIconCache,
    state: &mut TerminalTabState,
) -> TerminalTabAction {
    let mut action = TerminalTabAction::None;

    let cli_count = apps.iter().filter(|a| a.kind.is_cli_command()).count();
    let seq_count = sequences.len();

    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(
            &mut state.subtab,
            TerminalSubTab::CliPrograms,
            format!("{} ({cli_count})", t(lang, TextKey::SubtabTerminalApps)),
        );
        ui.selectable_value(
            &mut state.subtab,
            TerminalSubTab::Sequences,
            format!("{} ({seq_count})", t(lang, TextKey::SubtabSequences)),
        );
    });
    ui.separator();
    ui.add_space(6.0);

    match state.subtab {
        TerminalSubTab::CliPrograms => {
            show_cli_programs_subtab(
                ui,
                lang,
                apps,
                cli_statuses,
                running_states,
                state,
                &mut action,
            );
        }
        TerminalSubTab::Sequences => {
            show_sequences_subtab(
                ui,
                ctx,
                lang,
                apps,
                running_states,
                sequences,
                running_sequences,
                system_desktop_apps,
                desktop_apps_scanning,
                icon_cache,
                state,
                &mut action,
            );
        }
    }

    action
}

fn show_cli_programs_subtab(
    ui: &mut egui::Ui,
    lang: Language,
    apps: &[ManagedApp],
    cli_statuses: &HashMap<String, CliCheckStatus>,
    running_states: &HashMap<String, RunningAppState>,
    state: &mut TerminalTabState,
    action: &mut TerminalTabAction,
) {
    ui.heading(t(lang, TextKey::CliSectionTitle));
    ui.label(RichText::new(t(lang, TextKey::CliHint)).small().weak());
    ui.add_space(8.0);

    // Add / Edit CLI Program Form
    egui::Frame::group(ui.style())
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            let ed = &mut state.cli_editor;

            egui::Grid::new("cli_editor_grid")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label(t(lang, TextKey::FieldCliCommand));
                    ui.horizontal(|ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut ed.command)
                                .desired_width(290.0)
                                .hint_text(t(lang, TextKey::CliCommandPlaceholder)),
                        );
                        if resp.changed() {
                            ed.check_result = None;
                        }
                        if ui.button(t(lang, TextKey::BtnCheckCommand)).clicked() {
                            *action = TerminalTabAction::CheckCliInput(ed.command.clone());
                        }
                        if ui.button(t(lang, TextKey::BtnBrowse)).clicked() {
                            if let Some(p) = rfd::FileDialog::new().pick_file() {
                                ed.command = p.to_string_lossy().into_owned();
                                *action = TerminalTabAction::CheckCliInput(ed.command.clone());
                            }
                        }
                    });
                    ui.end_row();

                    if let Some(chk) = &ed.check_result {
                        ui.label("");
                        if chk.available {
                            ui.label(
                                RichText::new(format!(
                                    "✓ {}: {}",
                                    t(lang, TextKey::CliStatusAvailable),
                                    chk.detail
                                ))
                                .color(Color32::from_rgb(16, 185, 129))
                                .small(),
                            );
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "× {}: {}",
                                    t(lang, TextKey::CliStatusMissing),
                                    chk.detail
                                ))
                                .color(Color32::from_rgb(239, 68, 68))
                                .small(),
                            );
                        }
                        ui.end_row();
                    }

                    ui.label(t(lang, TextKey::FieldDisplayName));
                    ui.add(
                        egui::TextEdit::singleline(&mut ed.name)
                            .desired_width(290.0)
                            .hint_text("lemond"),
                    );
                    ui.end_row();

                    ui.label(t(lang, TextKey::FieldCliArgs));
                    ui.add(
                        egui::TextEdit::singleline(&mut ed.args)
                            .desired_width(290.0)
                            .hint_text(t(lang, TextKey::CliArgsPlaceholder)),
                    );
                    ui.end_row();

                    ui.label(t(lang, TextKey::FieldWorkingDir));
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut ed.working_dir).desired_width(290.0),
                        );
                        if ui.button(t(lang, TextKey::BtnBrowse)).clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                ed.working_dir = dir.to_string_lossy().into_owned();
                            }
                        }
                    });
                    ui.end_row();

                    ui.label(t(lang, TextKey::FieldCustomPort));
                    ui.add(
                        egui::TextEdit::singleline(&mut ed.custom_port)
                            .desired_width(100.0)
                            .hint_text("8000"),
                    );
                    ui.end_row();

                    ui.label(t(lang, TextKey::FieldTargetUrl));
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut ed.custom_url)
                                    .desired_width(240.0)
                                    .hint_text(t(lang, TextKey::FieldTargetUrlHint)),
                            );
                            let detect_enabled = !ed.probing && !ed.command.trim().is_empty();
                            ui.add_enabled_ui(detect_enabled, |ui| {
                                if ui.button(t(lang, TextKey::BtnDetectTargetUrl)).clicked() {
                                    let parsed_args = shlex::split(&ed.args).unwrap_or_else(|| {
                                        ed.args.split_whitespace().map(str::to_string).collect()
                                    });
                                    ed.probing = true;
                                    ed.probe_status = None;
                                    *action = TerminalTabAction::ProbeCliTarget {
                                        command: ed.command.trim().to_string(),
                                        args: parsed_args,
                                        editing_id: ed.editing_id.clone(),
                                    };
                                }
                            });
                            if ed.probing {
                                ui.spinner();
                            }
                        });
                        if let Some(status) = &ed.probe_status {
                            ui.label(RichText::new(status).small().weak());
                        }
                        let preview_port = ed.custom_port.trim().parse::<u16>().ok();
                        let preview_url_opt = Some(ed.custom_url.trim()).filter(|s| !s.is_empty());
                        let parsed_args = shlex::split(&ed.args).unwrap_or_else(|| {
                            ed.args.split_whitespace().map(str::to_string).collect()
                        });
                        if let Some((eff, arg_override)) =
                            crate::process_manager::preview_target_url(
                                preview_port,
                                preview_url_opt,
                                &parsed_args,
                            )
                        {
                            let note = if let Some(p) = arg_override {
                                format!(
                                    "{}: {} ({}: {p})",
                                    t(lang, TextKey::TargetUrlPreviewLabel),
                                    eff,
                                    t(lang, TextKey::TargetUrlArgOverrideNote)
                                )
                            } else {
                                format!("{}: {eff}", t(lang, TextKey::TargetUrlPreviewLabel))
                            };
                            ui.label(RichText::new(note).small().weak());
                        }
                    });
                    ui.end_row();

                    ui.label(t(lang, TextKey::FieldDescription));
                    ui.add(egui::TextEdit::singleline(&mut ed.description).desired_width(290.0));
                    ui.end_row();

                    ui.label("");
                    ui.checkbox(
                        &mut ed.run_in_terminal,
                        t(lang, TextKey::FieldRunInTerminal),
                    );
                    ui.end_row();
                });

            ui.add_space(4.0);
            ui.collapsing(t(lang, TextKey::SectionEnvironment), |ui| {
                ui.checkbox(
                    &mut ed.clean_library_env,
                    t(lang, TextKey::FieldCleanLibraryEnv),
                );
                field_hint(ui, t(lang, TextKey::HintCleanLibraryEnv));
                ui.add_space(4.0);
                ui.label(t(lang, TextKey::FieldCustomEnvVars));
                ui.add(
                    egui::TextEdit::multiline(&mut ed.custom_env_vars_str)
                        .desired_rows(3)
                        .desired_width(420.0)
                        .font(egui::TextStyle::Monospace),
                );
                field_hint(ui, t(lang, TextKey::HintCustomEnvVars));
            });

            if let Some(err) = &ed.error {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(err)
                        .color(Color32::from_rgb(239, 68, 68))
                        .small(),
                );
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let save_label = if ed.editing_id.is_some() {
                    t(lang, TextKey::BtnSaveCliApp)
                } else {
                    t(lang, TextKey::BtnAddCliApp)
                };
                if ui.button(RichText::new(save_label).strong()).clicked() {
                    let cmd_trim = ed.command.trim().to_string();
                    if cmd_trim.is_empty() {
                        ed.error = Some(t(lang, TextKey::ErrCommandRequired).to_string());
                    } else {
                        let cmd_base = std::path::Path::new(&cmd_trim)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&cmd_trim);
                        let display_name = if ed.name.trim().is_empty() {
                            cmd_base.to_string()
                        } else {
                            ed.name.trim().to_string()
                        };
                        let id = ed
                            .editing_id
                            .clone()
                            .unwrap_or_else(|| format!("cli:{}", slugify(&display_name)));
                        let existing_app = apps.iter().find(|a| a.id == id);
                        let extra_args = shlex::split(ed.args.trim()).unwrap_or_else(|| {
                            ed.args
                                .split_whitespace()
                                .map(ToString::to_string)
                                .collect()
                        });
                        let working_dir = Some(PathBuf::from(ed.working_dir.trim()))
                            .filter(|p| !p.as_os_str().is_empty());
                        let custom_port =
                            ed.custom_port.trim().parse::<u16>().ok().filter(|&p| p > 0);
                        let desc = if ed.description.trim().is_empty() {
                            format!("CLI ({cmd_trim})")
                        } else {
                            ed.description.trim().to_string()
                        };

                        let custom_url =
                            Some(ed.custom_url.trim().to_string()).filter(|s| !s.is_empty());
                        let custom_env_vars: Vec<String> = ed
                            .custom_env_vars_str
                            .lines()
                            .map(|l| l.trim().to_string())
                            .filter(|l| !l.is_empty())
                            .collect();
                        let app = ManagedApp {
                            id,
                            name: display_name,
                            description: desc,
                            kind: AppKind::CliCommand {
                                command: cmd_trim,
                                extra_args,
                                working_dir,
                                run_in_terminal: ed.run_in_terminal,
                            },
                            launcher: existing_app.and_then(|a| a.launcher.clone()),
                            icon_path: existing_app.and_then(|a| a.icon_path.clone()),
                            update: UpdateConfig::default(),
                            discovered_source: DiscoverySource::Manual,
                            favorite: existing_app.is_some_and(|a| a.favorite),
                            custom_port,
                            custom_url,
                            notes: existing_app.map(|a| a.notes.clone()).unwrap_or_default(),
                            clean_library_env: Some(ed.clean_library_env),
                            custom_env_vars,
                            linux_png_icon_fallback: existing_app
                                .is_some_and(|a| a.linux_png_icon_fallback),
                        };
                        *ed = CliEditorState::default();
                        *action = TerminalTabAction::SaveCliApp(Box::new(app));
                    }
                }

                if ed.editing_id.is_some() && ui.button(t(lang, TextKey::BtnCancel)).clicked() {
                    *ed = CliEditorState::default();
                }
            });
        });

    ui.add_space(10.0);

    let cli_apps: Vec<&ManagedApp> = apps.iter().filter(|a| a.kind.is_cli_command()).collect();
    if cli_apps.is_empty() {
        ui.label(RichText::new(t(lang, TextKey::CliEmptyHint)).weak());
        return;
    }

    ScrollArea::vertical()
        .id_salt("cli_programs_list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for app in cli_apps {
                let running = running_states.get(&app.id);
                let cli_status = cli_statuses.get(&app.id);
                let accent = Color32::from_rgb(13, 148, 136);
                let stroke = if running.is_some() {
                    Color32::from_rgb(16, 185, 129)
                } else {
                    ui.visuals().widgets.noninteractive.bg_stroke.color
                };

                egui::Frame::group(ui.style())
                    .stroke(Stroke::new(
                        if running.is_some() { 1.5_f32 } else { 1.0_f32 },
                        stroke,
                    ))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&app.name).size(15.0).strong());
                            draw_pill(ui, "CLI", accent);

                            if let Some(st) = cli_status {
                                if st.available {
                                    draw_pill(
                                        ui,
                                        t(lang, TextKey::CliStatusAvailable),
                                        Color32::from_rgb(22, 163, 74),
                                    );
                                } else {
                                    draw_pill(
                                        ui,
                                        t(lang, TextKey::CliStatusMissing),
                                        Color32::from_rgb(220, 38, 38),
                                    );
                                }
                            }

                            if app.has_active_launcher() {
                                draw_pill(
                                    ui,
                                    t(lang, TextKey::BadgeHasLauncher),
                                    Color32::from_rgb(37, 99, 235),
                                );
                            }

                            if let Some(st) = running {
                                draw_pill(
                                    ui,
                                    t(lang, TextKey::BadgeRunning),
                                    Color32::from_rgb(16, 185, 129),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "PID {} • {}: {}",
                                        st.root_pid,
                                        t(lang, TextKey::MemoryLabel),
                                        format_memory_mb(st.memory_bytes)
                                    ))
                                    .small(),
                                );
                                if let Some(port) = st.listening_ports.first() {
                                    draw_pill(
                                        ui,
                                        &running_on_port(lang, *port),
                                        Color32::from_rgb(14, 116, 144),
                                    );
                                }
                            }
                        });

                        if let AppKind::CliCommand {
                            command,
                            extra_args,
                            run_in_terminal,
                            ..
                        } = &app.kind
                        {
                            let mut cmd_preview = command.clone();
                            if !extra_args.is_empty() {
                                cmd_preview.push(' ');
                                cmd_preview.push_str(&extra_args.join(" "));
                            }
                            if *run_in_terminal {
                                cmd_preview.push_str("  [terminal]");
                            }
                            ui.label(RichText::new(cmd_preview).small().monospace().weak());
                        }
                        if let Some((preview_url, override_port)) =
                            crate::process_manager::preview_target_url(
                                app.custom_port,
                                app.custom_url.as_deref(),
                                app.kind.extra_args(),
                            )
                        {
                            let target_label = if let Some(override_p) = override_port {
                                format!(
                                    "{}: {} ({}: {override_p})",
                                    t(lang, TextKey::TargetUrlPreviewLabel),
                                    preview_url,
                                    t(lang, TextKey::TargetUrlArgOverrideNote)
                                )
                            } else {
                                format!(
                                    "{}: {preview_url}",
                                    t(lang, TextKey::TargetUrlPreviewLabel)
                                )
                            };
                            ui.label(RichText::new(target_label).small().weak());
                        }
                        if let Some(st) = cli_status {
                            if st.available {
                                ui.label(
                                    RichText::new(&st.detail)
                                        .small()
                                        .monospace()
                                        .color(Color32::from_rgb(16, 185, 129)),
                                );
                            } else {
                                ui.label(
                                    RichText::new(&st.detail)
                                        .small()
                                        .color(Color32::from_rgb(239, 68, 68)),
                                );
                            }
                        }

                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(t(lang, TextKey::BtnCheckCommand)).clicked() {
                                *action = TerminalTabAction::VerifyCliApp(app.id.clone());
                            }
                            if running.is_none() {
                                if ui
                                    .button(
                                        RichText::new(format!("▶ {}", t(lang, TextKey::BtnLaunch)))
                                            .strong(),
                                    )
                                    .clicked()
                                {
                                    *action = TerminalTabAction::LaunchApp(app.id.clone());
                                }
                            } else {
                                if let Some(st) = running {
                                    if let Some(url) = &st.primary_url {
                                        if ui
                                            .button(
                                                RichText::new(format!(
                                                    "🌐 {}",
                                                    t(lang, TextKey::BtnOpenBrowser)
                                                ))
                                                .strong(),
                                            )
                                            .clicked()
                                        {
                                            *action = TerminalTabAction::OpenUrl(url.clone());
                                        }
                                    }
                                }
                                if ui.button(t(lang, TextKey::BtnStop)).clicked() {
                                    *action = TerminalTabAction::StopApp(app.id.clone(), false);
                                }
                                if ui.button(t(lang, TextKey::BtnForceKill)).clicked() {
                                    *action = TerminalTabAction::StopApp(app.id.clone(), true);
                                }
                            }

                            let lbtn = if app.has_active_launcher() {
                                t(lang, TextKey::BtnEditLauncher)
                            } else {
                                t(lang, TextKey::BtnCreateLauncher)
                            };
                            if ui.button(lbtn).clicked() {
                                *action = TerminalTabAction::EditAppLauncher(Box::new(app.clone()));
                            }
                            if ui.button(t(lang, TextKey::BtnEdit)).clicked() {
                                state.cli_editor =
                                    CliEditorState::from_app(app, cli_statuses.get(&app.id));
                            }
                            if running.is_none()
                                && ui.small_button(t(lang, TextKey::BtnRemoveApp)).clicked()
                            {
                                *action = TerminalTabAction::RemoveCliApp(app.id.clone());
                            }
                        });
                    });

                ui.add_space(6.0);
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn show_sequences_subtab(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    lang: Language,
    apps: &[ManagedApp],
    running_states: &HashMap<String, RunningAppState>,
    sequences: &[AppSequence],
    running_sequences: &HashMap<String, String>,
    system_desktop_apps: Option<&[SystemDesktopApp]>,
    desktop_apps_scanning: bool,
    icon_cache: &mut AppIconCache,
    state: &mut TerminalTabState,
    action: &mut TerminalTabAction,
) {
    ui.horizontal_wrapped(|ui| {
        ui.heading(t(lang, TextKey::SeqSectionTitle));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if state.seq_editor.is_none()
                && ui
                    .button(RichText::new(t(lang, TextKey::BtnNewSequence)).strong())
                    .clicked()
            {
                state.seq_editor = Some(SequenceEditorState::default());
            }
        });
    });
    ui.label(RichText::new(t(lang, TextKey::SeqHint)).small().weak());
    ui.add_space(8.0);

    ScrollArea::vertical()
        .id_salt("sequences_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Inline Sequence Builder & Picker
            let mut close_editor = false;
            if let Some(editor) = &mut state.seq_editor {
                egui::Frame::group(ui.style())
                    .stroke(Stroke::new(1.2_f32, Color32::from_rgb(59, 130, 246)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        egui::Grid::new("seq_meta_grid")
                            .num_columns(2)
                            .spacing([12.0, 6.0])
                            .show(ui, |ui| {
                                ui.label(t(lang, TextKey::FieldSeqName));
                                ui.add(
                                    egui::TextEdit::singleline(&mut editor.name)
                                        .desired_width(300.0)
                                        .hint_text(t(lang, TextKey::SeqNamePlaceholder)),
                                );
                                ui.end_row();

                                ui.label(t(lang, TextKey::FieldSeqDescription));
                                ui.add(
                                    egui::TextEdit::singleline(&mut editor.description)
                                        .desired_width(300.0),
                                );
                                ui.end_row();
                            });

                        ui.add_space(4.0);
                        if let Some(url) = draw_icon_picker_row(
                            ui,
                            ctx,
                            lang,
                            &mut editor.custom_icon,
                            icon_cache,
                            280.0,
                            editor.icon_fetching,
                        ) {
                            *action = TerminalTabAction::FetchSequenceIcon(url);
                        }

                        ui.add_space(8.0);
                        ui.label(RichText::new(t(lang, TextKey::SeqStepsHeading)).strong());
                        ui.add_space(4.0);

                        if editor.steps.is_empty() {
                            ui.label(
                                RichText::new(t(lang, TextKey::SeqNoStepsHint))
                                    .small()
                                    .weak(),
                            );
                        } else {
                            let mut move_swap: Option<(usize, usize)> = None;
                            let mut remove_idx: Option<usize> = None;
                            let steps_len = editor.steps.len();

                            for (idx, step) in editor.steps.iter_mut().enumerate() {
                                egui::Frame::group(ui.style())
                                    .inner_margin(Margin::same(6))
                                    .show(ui, |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}. {}",
                                                    idx + 1,
                                                    step.display_label()
                                                ))
                                                .strong(),
                                            );
                                            let badge = match &step.target {
                                                SequenceStepTarget::ManagedApp { .. } => "App",
                                                SequenceStepTarget::DesktopApp { .. } => "Desktop",
                                                SequenceStepTarget::OpenUrl { .. } => "URL",
                                            };
                                            draw_pill(ui, badge, Color32::from_rgb(75, 85, 99));

                                            ui.label(t(lang, TextKey::FieldWaitPort));
                                            ui.add(
                                                egui::TextEdit::singleline(&mut step.wait_port_str)
                                                    .desired_width(54.0)
                                                    .hint_text("8000"),
                                            );

                                            if !step.wait_port_str.trim().is_empty() {
                                                ui.label(t(lang, TextKey::FieldPortTimeoutSecs));
                                                ui.add(
                                                    egui::DragValue::new(
                                                        &mut step.port_timeout_secs,
                                                    )
                                                    .range(1..=300)
                                                    .suffix("s"),
                                                );
                                            }

                                            ui.label(t(lang, TextKey::FieldWaitDelaySecs));
                                            ui.add(
                                                egui::DragValue::new(&mut step.wait_after_secs)
                                                    .range(0..=300)
                                                    .suffix("s"),
                                            );

                                            if !matches!(
                                                step.target,
                                                SequenceStepTarget::OpenUrl { .. }
                                            ) {
                                                ui.checkbox(
                                                    &mut step.skip_if_running,
                                                    t(lang, TextKey::FieldSkipIfRunning),
                                                );
                                            }

                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui.small_button("×").clicked() {
                                                        remove_idx = Some(idx);
                                                    }
                                                    if idx + 1 < steps_len
                                                        && ui.small_button("↓").clicked()
                                                    {
                                                        move_swap = Some((idx, idx + 1));
                                                    }
                                                    if idx > 0 && ui.small_button("↑").clicked() {
                                                        move_swap = Some((idx, idx - 1));
                                                    }
                                                },
                                            );
                                        });
                                    });
                            }

                            if let Some((a, b)) = move_swap {
                                editor.steps.swap(a, b);
                            }
                            if let Some(i) = remove_idx {
                                editor.steps.remove(i);
                            }
                        }

                        ui.add_space(10.0);
                        ui.separator();
                        ui.label(RichText::new(t(lang, TextKey::SeqPickerHeading)).strong());
                        ui.add_space(4.0);

                        // Timing options applied to picked steps
                        ui.horizontal_wrapped(|ui| {
                            ui.label(t(lang, TextKey::FieldWaitPort));
                            ui.add(
                                egui::TextEdit::singleline(&mut editor.picker_wait_port)
                                    .desired_width(60.0)
                                    .hint_text("8000"),
                            );
                            ui.label(t(lang, TextKey::FieldWaitDelaySecs));
                            ui.add(
                                egui::DragValue::new(&mut editor.picker_wait_secs)
                                    .range(0..=300)
                                    .suffix("s"),
                            );
                            ui.checkbox(
                                &mut editor.picker_skip_running,
                                t(lang, TextKey::FieldSkipIfRunning),
                            );
                        });
                        ui.add_space(4.0);

                        // Picker source selector
                        ui.horizontal_wrapped(|ui| {
                            ui.selectable_value(
                                &mut editor.picker_source,
                                PickerSource::CliPrograms,
                                t(lang, TextKey::PickerSourceCli),
                            );
                            ui.selectable_value(
                                &mut editor.picker_source,
                                PickerSource::ManagedApps,
                                t(lang, TextKey::PickerSourceManagedApps),
                            );
                            if ui
                                .selectable_value(
                                    &mut editor.picker_source,
                                    PickerSource::DesktopApps,
                                    t(lang, TextKey::PickerSourceDesktopApps),
                                )
                                .clicked()
                                && system_desktop_apps.is_none()
                                && !desktop_apps_scanning
                            {
                                *action = TerminalTabAction::RequestDesktopAppsScan;
                            }
                            ui.selectable_value(
                                &mut editor.picker_source,
                                PickerSource::WebUrl,
                                t(lang, TextKey::PickerSourceUrl),
                            );
                        });
                        ui.add_space(4.0);

                        match editor.picker_source {
                            PickerSource::CliPrograms | PickerSource::ManagedApps => {
                                let want_cli = editor.picker_source == PickerSource::CliPrograms;
                                ui.add(
                                    egui::TextEdit::singleline(&mut editor.picker_search)
                                        .desired_width(260.0)
                                        .hint_text(t(lang, TextKey::SeqPickerSearchPlaceholder)),
                                );
                                ui.add_space(4.0);
                                let q = editor.picker_search.trim().to_ascii_lowercase();
                                let candidates: Vec<&ManagedApp> = apps
                                    .iter()
                                    .filter(|a| a.kind.is_cli_command() == want_cli)
                                    .filter(|a| {
                                        if q.is_empty() {
                                            return true;
                                        }
                                        let kind_detail = match &a.kind {
                                            AppKind::JsRunner {
                                                runner, package, ..
                                            } => format!("{} {package}", runner.executable_name())
                                                .to_ascii_lowercase(),
                                            AppKind::PipApp {
                                                installer,
                                                package,
                                                executable,
                                                ..
                                            } => format!(
                                                "{} {package} {}",
                                                installer.badge(),
                                                executable.display()
                                            )
                                            .to_ascii_lowercase(),
                                            AppKind::AppImage { path, .. } => {
                                                path.to_string_lossy().to_ascii_lowercase()
                                            }
                                            AppKind::CliCommand { command, .. } => {
                                                command.to_ascii_lowercase()
                                            }
                                        };
                                        a.name.to_ascii_lowercase().contains(&q)
                                            || a.description.to_ascii_lowercase().contains(&q)
                                            || kind_detail.contains(&q)
                                    })
                                    .collect();

                                ScrollArea::vertical()
                                    .id_salt("picker_managed_list")
                                    .max_height(170.0)
                                    .show(ui, |ui| {
                                        for app in candidates {
                                            ui.horizontal(|ui| {
                                                if ui.button(t(lang, TextKey::BtnAddStep)).clicked()
                                                {
                                                    let default_port = if !editor
                                                        .picker_wait_port
                                                        .trim()
                                                        .is_empty()
                                                    {
                                                        editor.picker_wait_port.clone()
                                                    } else {
                                                        crate::process_manager::extract_port_override_from_args(app.kind.extra_args())
                                                            .or(app.custom_port)
                                                            .or_else(|| {
                                                                app.custom_url
                                                                    .as_deref()
                                                                    .and_then(crate::process_manager::extract_port_from_url)
                                                            })
                                                            .map(|p| p.to_string())
                                                            .unwrap_or_default()
                                                    };
                                                    editor.steps.push(EditableSequenceStep {
                                                        target: SequenceStepTarget::ManagedApp {
                                                            app_id: app.id.clone(),
                                                            label: app.name.clone(),
                                                        },
                                                        wait_after_secs: editor.picker_wait_secs,
                                                        wait_port_str: default_port,
                                                        port_timeout_secs: editor
                                                            .picker_port_timeout,
                                                        skip_if_running: editor.picker_skip_running,
                                                    });
                                                }
                                                ui.label(RichText::new(&app.name).strong());
                                                ui.label(
                                                    RichText::new(format!(
                                                        "[{}]",
                                                        app.kind.runner_badge()
                                                    ))
                                                    .small()
                                                    .weak(),
                                                );
                                            });
                                        }
                                    });
                            }
                            PickerSource::DesktopApps => {
                                if system_desktop_apps.is_none() && !desktop_apps_scanning {
                                    *action = TerminalTabAction::RequestDesktopAppsScan;
                                }
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut editor.picker_search)
                                            .desired_width(240.0)
                                            .hint_text(t(
                                                lang,
                                                TextKey::SeqPickerSearchPlaceholder,
                                            )),
                                    );
                                    if ui
                                        .add_enabled(
                                            !desktop_apps_scanning,
                                            egui::Button::new(t(
                                                lang,
                                                TextKey::BtnRefreshDesktopApps,
                                            )),
                                        )
                                        .clicked()
                                    {
                                        *action = TerminalTabAction::RequestDesktopAppsScan;
                                    }
                                    if desktop_apps_scanning {
                                        ui.spinner();
                                    }
                                });
                                ui.add_space(4.0);

                                if let Some(dapps) = system_desktop_apps {
                                    let q = editor.picker_search.trim().to_ascii_lowercase();
                                    ScrollArea::vertical()
                                        .id_salt("picker_desktop_list")
                                        .max_height(180.0)
                                        .show(ui, |ui| {
                                            for dapp in dapps.iter().filter(|d| {
                                                q.is_empty()
                                                    || d.name.to_ascii_lowercase().contains(&q)
                                                    || d.exec.to_ascii_lowercase().contains(&q)
                                            }) {
                                                ui.horizontal(|ui| {
                                                    if ui
                                                        .button(t(lang, TextKey::BtnAddStep))
                                                        .clicked()
                                                    {
                                                        editor.steps.push(EditableSequenceStep {
                                                            target:
                                                                SequenceStepTarget::DesktopApp {
                                                                    name: dapp.name.clone(),
                                                                    exec: dapp.exec.clone(),
                                                                    desktop_file: dapp
                                                                        .desktop_file
                                                                        .clone(),
                                                                },
                                                            wait_after_secs: editor
                                                                .picker_wait_secs,
                                                            wait_port_str: editor
                                                                .picker_wait_port
                                                                .clone(),
                                                            port_timeout_secs: editor
                                                                .picker_port_timeout,
                                                            skip_if_running: editor
                                                                .picker_skip_running,
                                                        });
                                                    }
                                                    ui.label(RichText::new(&dapp.name).strong());
                                                    ui.label(
                                                        RichText::new(&dapp.exec)
                                                            .small()
                                                            .monospace()
                                                            .weak(),
                                                    );
                                                });
                                            }
                                        });
                                }
                            }
                            PickerSource::WebUrl => {
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut editor.picker_url)
                                            .desired_width(280.0)
                                            .hint_text(t(lang, TextKey::SeqUrlPlaceholder)),
                                    );
                                    if ui.button(t(lang, TextKey::BtnAddStep)).clicked() {
                                        let url = editor.picker_url.trim().to_string();
                                        if url.starts_with("http://") || url.starts_with("https://")
                                        {
                                            editor.steps.push(EditableSequenceStep {
                                                target: SequenceStepTarget::OpenUrl { url },
                                                wait_after_secs: editor.picker_wait_secs,
                                                wait_port_str: String::new(),
                                                port_timeout_secs: editor.picker_port_timeout,
                                                skip_if_running: false,
                                            });
                                        } else {
                                            editor.error =
                                                Some(t(lang, TextKey::ErrUrlRequired).to_string());
                                        }
                                    }
                                });
                            }
                        }

                        if let Some(err) = &editor.error {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(err)
                                    .color(Color32::from_rgb(239, 68, 68))
                                    .small(),
                            );
                        }

                        ui.add_space(8.0);
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui
                                .button(RichText::new(t(lang, TextKey::BtnSaveSequence)).strong())
                                .clicked()
                            {
                                let name = editor.name.trim().to_string();
                                if name.is_empty() {
                                    editor.error =
                                        Some(t(lang, TextKey::ErrSequenceNameRequired).to_string());
                                } else if editor.steps.is_empty() {
                                    editor.error = Some(
                                        t(lang, TextKey::ErrSequenceStepsRequired).to_string(),
                                    );
                                } else {
                                    let id = editor
                                        .editing_id
                                        .clone()
                                        .unwrap_or_else(|| format!("seq:{}", slugify(&name)));
                                    let existing_seq = sequences.iter().find(|s| s.id == id);
                                    let icon_trim = editor.custom_icon.trim();
                                    let custom_icon_url = if is_http_url(icon_trim) {
                                        Some(icon_trim.to_string())
                                    } else {
                                        None
                                    };
                                    let icon_path = if custom_icon_url.is_none() {
                                        Some(PathBuf::from(icon_trim)).filter(|p| p.is_file())
                                    } else {
                                        None
                                    };
                                    let seq = AppSequence {
                                        id,
                                        name,
                                        description: editor.description.trim().to_string(),
                                        steps: editor
                                            .steps
                                            .iter()
                                            .map(EditableSequenceStep::to_step)
                                            .collect(),
                                        launcher: existing_seq.and_then(|s| s.launcher.clone()),
                                        icon_path,
                                    };
                                    *action = TerminalTabAction::SaveSequence {
                                        seq: Box::new(seq),
                                        custom_icon_url,
                                    };
                                    close_editor = true;
                                }
                            }
                            if ui.button(t(lang, TextKey::BtnCancel)).clicked() {
                                close_editor = true;
                            }
                        });
                    });
                ui.add_space(10.0);
            }
            if close_editor {
                state.seq_editor = None;
            }

            if sequences.is_empty() && state.seq_editor.is_none() {
                ui.label(RichText::new(t(lang, TextKey::SeqEmptyHint)).weak());
                return;
            }

            for seq in sequences {
                let progress = running_sequences.get(&seq.id);
                let any_step_running = seq.steps.iter().any(|st| {
                    if let SequenceStepTarget::ManagedApp { app_id, .. } = &st.target {
                        running_states.contains_key(app_id)
                    } else {
                        false
                    }
                });

                let stroke = if progress.is_some() || any_step_running {
                    Color32::from_rgb(16, 185, 129)
                } else {
                    ui.visuals().widgets.noninteractive.bg_stroke.color
                };

                egui::Frame::group(ui.style())
                    .stroke(Stroke::new(
                        if progress.is_some() { 1.5_f32 } else { 1.0_f32 },
                        stroke,
                    ))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&seq.name).size(15.0).strong());
                            if seq.has_active_launcher() {
                                draw_pill(
                                    ui,
                                    t(lang, TextKey::BadgeHasLauncher),
                                    Color32::from_rgb(37, 99, 235),
                                );
                            }
                            if let Some(prog) = progress {
                                ui.spinner();
                                draw_pill(ui, prog, Color32::from_rgb(16, 185, 129));
                            }
                        });

                        if !seq.description.is_empty() {
                            ui.label(RichText::new(&seq.description).small().weak());
                        }

                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            for (i, step) in seq.steps.iter().enumerate() {
                                if i > 0 {
                                    ui.label(RichText::new("→").weak());
                                }
                                let pill_text = if let Some(p) = step.wait_for_port {
                                    format!("{}. {} (:{})", i + 1, step.display_label(), p)
                                } else if step.wait_after_secs > 0 && i + 1 < seq.steps.len() {
                                    format!(
                                        "{}. {} (+{}s)",
                                        i + 1,
                                        step.display_label(),
                                        step.wait_after_secs
                                    )
                                } else {
                                    format!("{}. {}", i + 1, step.display_label())
                                };
                                draw_pill(ui, &pill_text, Color32::from_rgb(55, 65, 81));
                            }
                        });

                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(
                                    progress.is_none(),
                                    egui::Button::new(
                                        RichText::new(format!(
                                            "▶ {}",
                                            t(lang, TextKey::BtnRunSequence)
                                        ))
                                        .strong(),
                                    ),
                                )
                                .clicked()
                            {
                                *action = TerminalTabAction::RunSequence(seq.id.clone());
                            }

                            if any_step_running
                                && ui.button(t(lang, TextKey::BtnStopSequence)).clicked()
                            {
                                *action = TerminalTabAction::StopSequence(seq.id.clone());
                            }

                            if seq.has_active_launcher() {
                                if ui.button(t(lang, TextKey::BtnRemoveSeqLauncher)).clicked() {
                                    *action =
                                        TerminalTabAction::RemoveSequenceLauncher(seq.id.clone());
                                }
                            } else if ui.button(t(lang, TextKey::BtnCreateSeqLauncher)).clicked() {
                                *action = TerminalTabAction::CreateSequenceLauncher(seq.id.clone());
                            }

                            if ui.button(t(lang, TextKey::BtnEdit)).clicked() {
                                state.seq_editor = Some(SequenceEditorState::from_sequence(seq));
                            }

                            if progress.is_none()
                                && ui.small_button(t(lang, TextKey::BtnRemoveApp)).clicked()
                            {
                                *action = TerminalTabAction::RemoveSequence(seq.id.clone());
                            }
                        });
                    });

                ui.add_space(6.0);
            }
        });
}
