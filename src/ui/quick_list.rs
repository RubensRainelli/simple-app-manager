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

use egui::{Color32, CornerRadius, Key, Margin, RichText, ScrollArea, Stroke, Vec2};

use crate::i18n::{t, TextKey};
use crate::models::{
    AppKind, AppSequence, Language, ManagedApp, RunningAppState, SequenceStepTarget,
};
use crate::ui::draw_pill;
use crate::ui::icons::{accent_color_for_app, AppIconCache};

#[derive(Default)]
pub struct QuickListState {
    pub search: String,
    pub focus_search: bool,
}

pub enum QuickListAction {
    None,
    LaunchApp(String),
    StopApp(String),
    OpenUrl(String),
    RunSequence(String),
    StopSequence(String),
    OpenFullWindow,
    HideToTray,
}

/// Filters managed apps (JS runners, AppImages, CLI programs) by query and sorts:
/// running first, then favorites, then alphabetical.
pub fn filter_and_sort_quick_apps<'a>(
    apps: &'a [ManagedApp],
    running_states: &HashMap<String, RunningAppState>,
    query: &str,
) -> Vec<&'a ManagedApp> {
    let q = query.trim().to_ascii_lowercase();
    let mut matched: Vec<&'a ManagedApp> = apps
        .iter()
        .filter(|app| {
            if q.is_empty() {
                return true;
            }
            let detail = match &app.kind {
                AppKind::JsRunner { package, .. } => package.to_ascii_lowercase(),
                AppKind::AppImage { path, .. } => path.to_string_lossy().to_ascii_lowercase(),
                AppKind::CliCommand { command, .. } => command.to_ascii_lowercase(),
            };
            app.name.to_ascii_lowercase().contains(&q)
                || app.description.to_ascii_lowercase().contains(&q)
                || detail.contains(&q)
        })
        .collect();

    matched.sort_by_key(|app| {
        let is_running = running_states.contains_key(&app.id);
        (!is_running, !app.favorite, app.name.to_ascii_lowercase())
    });

    matched
}

/// Filters sequential launchers by name, description, or step labels.
pub fn filter_quick_sequences<'a>(
    sequences: &'a [AppSequence],
    query: &str,
) -> Vec<&'a AppSequence> {
    let q = query.trim().to_ascii_lowercase();
    let mut matched: Vec<&'a AppSequence> = sequences
        .iter()
        .filter(|seq| {
            if q.is_empty() {
                return true;
            }
            seq.name.to_ascii_lowercase().contains(&q)
                || seq.description.to_ascii_lowercase().contains(&q)
                || seq
                    .steps
                    .iter()
                    .any(|st| st.display_label().to_ascii_lowercase().contains(&q))
        })
        .collect();

    matched.sort_by_key(|seq| seq.name.to_ascii_lowercase());
    matched
}

#[allow(clippy::too_many_arguments)]
pub fn show_quick_list_view(
    ctx: &egui::Context,
    lang: Language,
    apps: &[ManagedApp],
    running_states: &HashMap<String, RunningAppState>,
    sequences: &[AppSequence],
    running_sequences: &HashMap<String, String>,
    toast_info: Option<(&str, bool)>,
    icon_cache: &mut AppIconCache,
    state: &mut QuickListState,
) -> QuickListAction {
    let mut action = QuickListAction::None;

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        if !state.search.trim().is_empty() {
            state.search.clear();
        } else {
            return QuickListAction::HideToTray;
        }
    }

    let running_count = running_states.len();

    egui::TopBottomPanel::top("quick_list_top")
        .frame(egui::Frame::side_top_panel(&ctx.style()).inner_margin(Margin::symmetric(12, 10)))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t(lang, TextKey::QuickListTitle))
                        .size(16.0)
                        .strong(),
                );
                if running_count > 0 {
                    draw_pill(
                        ui,
                        &format!("{running_count} {}", t(lang, TextKey::BadgeRunning)),
                        Color32::from_rgb(16, 185, 129),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("✕")
                        .on_hover_text(t(lang, TextKey::TrayHideQuickList))
                        .clicked()
                    {
                        action = QuickListAction::HideToTray;
                    }
                    if ui.button(t(lang, TextKey::QuickListOpenFull)).clicked() {
                        action = QuickListAction::OpenFullWindow;
                    }
                });
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let search_edit = ui.add(
                    egui::TextEdit::singleline(&mut state.search)
                        .desired_width((ui.available_width() - 28.0).max(160.0))
                        .hint_text(t(lang, TextKey::QuickListSearchPlaceholder)),
                );
                if state.focus_search {
                    search_edit.request_focus();
                    state.focus_search = false;
                }
                if !state.search.is_empty() && ui.small_button("✕").clicked() {
                    state.search.clear();
                    search_edit.request_focus();
                }
            });
        });

    egui::CentralPanel::default().show(ctx, |ui| {
        if let Some((text, is_error)) = toast_info {
            let color = if is_error {
                Color32::from_rgb(239, 68, 68)
            } else {
                Color32::from_rgb(16, 185, 129)
            };
            egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(
                    color.r(),
                    color.g(),
                    color.b(),
                    22,
                ))
                .stroke(Stroke::new(1.0_f32, color))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.label(RichText::new(text).color(color).small());
                });
            ui.add_space(6.0);
        }

        let filtered_sequences = filter_quick_sequences(sequences, &state.search);
        let filtered_apps = filter_and_sort_quick_apps(apps, running_states, &state.search);

        if filtered_sequences.is_empty() && filtered_apps.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(t(lang, TextKey::QuickListEmpty)).weak());
            });
            return;
        }

        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if !filtered_sequences.is_empty() {
                    ui.label(
                        RichText::new(t(lang, TextKey::QuickListSectionSequences))
                            .small()
                            .strong()
                            .weak(),
                    );
                    ui.add_space(4.0);

                    for seq in filtered_sequences {
                        let progress = running_sequences.get(&seq.id);
                        let any_step_running = seq.steps.iter().any(|st| {
                            matches!(&st.target, SequenceStepTarget::ManagedApp { app_id, .. } if running_states.contains_key(app_id))
                        });

                        let stroke = if progress.is_some() || any_step_running {
                            Color32::from_rgb(16, 185, 129)
                        } else {
                            ui.visuals().widgets.noninteractive.bg_stroke.color
                        };

                        egui::Frame::group(ui.style())
                            .stroke(Stroke::new(1.0_f32, stroke))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("⚡").size(15.0));
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(&seq.name).strong());
                                        if let Some(prog) = progress {
                                            ui.horizontal(|ui| {
                                                ui.spinner();
                                                ui.label(
                                                    RichText::new(prog)
                                                        .small()
                                                        .color(Color32::from_rgb(16, 185, 129)),
                                                );
                                            });
                                        } else {
                                            ui.label(
                                                RichText::new(format!("{} step", seq.steps.len()))
                                                    .small()
                                                    .weak(),
                                            );
                                        }
                                    });

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if any_step_running
                                                && ui
                                                    .button("⏹")
                                                    .on_hover_text(t(lang, TextKey::BtnStopSequence))
                                                    .clicked()
                                            {
                                                action =
                                                    QuickListAction::StopSequence(seq.id.clone());
                                            }
                                            if ui
                                                .add_enabled(
                                                    progress.is_none(),
                                                    egui::Button::new("▶"),
                                                )
                                                .on_hover_text(t(lang, TextKey::BtnRunSequence))
                                                .clicked()
                                            {
                                                action =
                                                    QuickListAction::RunSequence(seq.id.clone());
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(4.0);
                    }

                    ui.add_space(6.0);
                }

                if !filtered_apps.is_empty() {
                    ui.label(
                        RichText::new(t(lang, TextKey::QuickListSectionApps))
                            .small()
                            .strong()
                            .weak(),
                    );
                    ui.add_space(4.0);

                    for app in filtered_apps {
                        let running = running_states.get(&app.id);
                        let accent = accent_color_for_app(&app.kind);
                        let kind_label = match &app.kind {
                            AppKind::JsRunner { runner, .. } => runner.executable_name(),
                            AppKind::AppImage { .. } => "AppImage",
                            AppKind::CliCommand { .. } => "CLI",
                        };

                        let stroke = if running.is_some() {
                            Color32::from_rgb(16, 185, 129)
                        } else {
                            ui.visuals().widgets.noninteractive.bg_stroke.color
                        };

                        egui::Frame::group(ui.style())
                            .stroke(Stroke::new(1.0_f32, stroke))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let thumb_size = Vec2::splat(28.0);
                                    if let Some(tex) = icon_cache.get_or_load(ctx, app) {
                                        ui.add(egui::Image::new((tex.id(), thumb_size)).corner_radius(CornerRadius::same(6)));
                                    } else {
                                        let initial = app
                                            .name
                                            .chars()
                                            .next()
                                            .unwrap_or('A')
                                            .to_uppercase()
                                            .to_string();
                                        egui::Frame::new()
                                            .fill(accent)
                                            .corner_radius(CornerRadius::same(6))
                                            .show(ui, |ui| {
                                                ui.set_min_size(thumb_size);
                                                ui.centered_and_justified(|ui| {
                                                    ui.label(
                                                        RichText::new(initial)
                                                            .color(Color32::WHITE)
                                                            .strong(),
                                                    );
                                                });
                                            });
                                    }

                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(&app.name).strong());
                                        ui.horizontal(|ui| {
                                            draw_pill(ui, kind_label, accent);
                                            if let Some(st) = running {
                                                if let Some(port) = st.listening_ports.first() {
                                                    draw_pill(
                                                        ui,
                                                        &format!(":{port}"),
                                                        Color32::from_rgb(16, 185, 129),
                                                    );
                                                } else {
                                                    draw_pill(
                                                        ui,
                                                        t(lang, TextKey::BadgeRunning),
                                                        Color32::from_rgb(16, 185, 129),
                                                    );
                                                }
                                            }
                                        });
                                    });

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if let Some(st) = running {
                                                if ui
                                                    .button("⏹")
                                                    .on_hover_text(t(lang, TextKey::BtnStop))
                                                    .clicked()
                                                {
                                                    action =
                                                        QuickListAction::StopApp(app.id.clone());
                                                }
                                                if let Some(url) = &st.primary_url {
                                                    if ui
                                                        .button("🌐")
                                                        .on_hover_text(t(
                                                            lang,
                                                            TextKey::BtnOpenBrowser,
                                                        ))
                                                        .clicked()
                                                    {
                                                        action =
                                                            QuickListAction::OpenUrl(url.clone());
                                                    }
                                                }
                                            } else if ui
                                                .button("▶")
                                                .on_hover_text(t(lang, TextKey::BtnLaunch))
                                                .clicked()
                                            {
                                                action =
                                                    QuickListAction::LaunchApp(app.id.clone());
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(4.0);
                    }
                }
            });
    });

    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DiscoverySource, JsRunnerKind, SequenceStep, UpdateConfig, VersionSpec};
    use std::path::PathBuf;

    fn sample_app(id: &str, name: &str, kind: AppKind, favorite: bool) -> ManagedApp {
        ManagedApp {
            id: id.to_string(),
            name: name.to_string(),
            description: String::new(),
            kind,
            launcher: None,
            icon_path: None,
            update: UpdateConfig::default(),
            discovered_source: DiscoverySource::Manual,
            favorite,
            custom_port: None,
            notes: String::new(),
        }
    }

    #[test]
    fn quick_list_sorts_running_then_favorite_then_alphabetical() {
        let apps = vec![
            sample_app(
                "z",
                "Zebra App",
                AppKind::AppImage {
                    path: PathBuf::from("/tmp/zebra.AppImage"),
                    extra_args: vec![],
                    working_dir: None,
                },
                false,
            ),
            sample_app(
                "f",
                "Fav Tool",
                AppKind::CliCommand {
                    command: "lemond".to_string(),
                    extra_args: vec![],
                    working_dir: None,
                    run_in_terminal: false,
                },
                true,
            ),
            sample_app(
                "r",
                "Running JS",
                AppKind::JsRunner {
                    runner: JsRunnerKind::Npx,
                    package: "@scope/inspector".to_string(),
                    version_spec: VersionSpec::Default,
                    binary_name: None,
                    extra_args: vec![],
                    working_dir: None,
                },
                false,
            ),
            sample_app(
                "a",
                "Alpha Tool",
                AppKind::CliCommand {
                    command: "alpha-cli".to_string(),
                    extra_args: vec![],
                    working_dir: None,
                    run_in_terminal: false,
                },
                false,
            ),
        ];

        let mut running = HashMap::new();
        running.insert(
            "r".to_string(),
            RunningAppState {
                app_id: "r".to_string(),
                root_pid: 4242,
                pids: vec![4242],
                listening_ports: vec![3000],
                primary_url: Some("http://localhost:3000".to_string()),
                memory_bytes: 1024,
                cpu_percent: 0.1,
                started_by_manager: true,
            },
        );

        let ordered = filter_and_sort_quick_apps(&apps, &running, "");
        let ids: Vec<&str> = ordered.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["r", "f", "a", "z"]);

        let cli_filtered = filter_and_sort_quick_apps(&apps, &running, "lemond");
        assert_eq!(cli_filtered.len(), 1);
        assert_eq!(cli_filtered[0].id, "f");

        let pkg_filtered = filter_and_sort_quick_apps(&apps, &running, "inspector");
        assert_eq!(pkg_filtered.len(), 1);
        assert_eq!(pkg_filtered[0].id, "r");
    }

    #[test]
    fn quick_sequences_filter_by_name_and_step() {
        let seqs = vec![
            AppSequence {
                id: "s1".to_string(),
                name: "Lemonade Stack".to_string(),
                description: "Backend + Web".to_string(),
                steps: vec![SequenceStep {
                    target: SequenceStepTarget::ManagedApp {
                        app_id: "cli:lemond".to_string(),
                        label: "lemond".to_string(),
                    },
                    wait_after_secs: 1,
                    wait_for_port: Some(8000),
                    port_timeout_secs: 10,
                    skip_if_running: true,
                }],
                launcher: None,
                icon_path: None,
            },
            AppSequence {
                id: "s2".to_string(),
                name: "Dev Preview".to_string(),
                description: "Opens Vite".to_string(),
                steps: vec![],
                launcher: None,
                icon_path: None,
            },
        ];

        let by_step = filter_quick_sequences(&seqs, "lemond");
        assert_eq!(by_step.len(), 1);
        assert_eq!(by_step[0].id, "s1");

        let all = filter_quick_sequences(&seqs, "");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, "s2"); // alphabetical: Dev Preview before Lemonade Stack
    }
}
