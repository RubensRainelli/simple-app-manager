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

use egui::{
    Align, Color32, CornerRadius, FontId, Key, Layout, Margin, RichText, ScrollArea, Sense, Stroke,
    Vec2,
};

use crate::i18n::{t, TextKey};
use crate::models::{
    AppKind, AppSequence, Language, ManagedApp, RunningAppState, SequenceStepTarget,
};
use crate::ui::icons::{accent_color_for_app, AppIconCache};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuickListFilter {
    #[default]
    All,
    Running,
    Sequences,
}

#[derive(Default)]
pub struct QuickListState {
    pub search: String,
    pub focus_search: bool,
    pub filter: QuickListFilter,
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
                AppKind::PipApp {
                    package,
                    installer,
                    executable,
                    ..
                } => format!(
                    "{} {} {}",
                    installer.as_str(),
                    package,
                    executable.display()
                )
                .to_ascii_lowercase(),
                AppKind::AppImage { path, .. } => path.to_string_lossy().to_ascii_lowercase(),
                AppKind::CliCommand { command, .. } => command.to_ascii_lowercase(),
            };
            let url_match = app
                .custom_url
                .as_deref()
                .is_some_and(|u| u.to_ascii_lowercase().contains(&q));
            app.name.to_ascii_lowercase().contains(&q)
                || app.description.to_ascii_lowercase().contains(&q)
                || detail.contains(&q)
                || url_match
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

fn app_initials(name: &str) -> String {
    let mut chars: String = name
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    if chars.is_empty() {
        chars = name.chars().take(2).collect::<String>().to_uppercase();
    }
    if chars.is_empty() {
        "AP".to_string()
    } else {
        chars
    }
}

fn paint_badge_tile(ui: &mut egui::Ui, label: &str, bg: Color32) {
    let size = Vec2::splat(34.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(if label.len() > 2 { 10.5 } else { 13.0 }),
        Color32::WHITE,
    );
}

fn draw_inline_tag(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            28,
        ))
        .stroke(Stroke::new(1.0_f32, color))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(color).size(10.5).strong());
        });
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
    let seq_count = sequences.len();
    let all_count = apps.len() + seq_count;

    let card_fill = if ctx.style().visuals.dark_mode {
        Color32::from_rgba_unmultiplied(255, 255, 255, 7)
    } else {
        Color32::from_rgba_unmultiplied(15, 23, 42, 6)
    };
    let active_card_fill = Color32::from_rgba_unmultiplied(16, 185, 129, 14);

    egui::TopBottomPanel::top("quick_list_top")
        .frame(egui::Frame::side_top_panel(&ctx.style()).inner_margin(Margin::symmetric(14, 10)))
        .show(ctx, |ui| {
            // Row 1: Header + window actions
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t(lang, TextKey::QuickListTitle))
                        .size(16.0)
                        .strong(),
                );
                if running_count > 0 {
                    draw_inline_tag(
                        ui,
                        &format!("{running_count} {}", t(lang, TextKey::BadgeRunning)),
                        Color32::from_rgb(16, 185, 129),
                    );
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .small_button("×")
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

            ui.add_space(8.0);

            // Row 2: Search bar
            ui.horizontal(|ui| {
                let clear_reserve = if state.search.is_empty() { 0.0 } else { 26.0 };
                let search_edit = ui.add(
                    egui::TextEdit::singleline(&mut state.search)
                        .desired_width((ui.available_width() - clear_reserve).max(160.0))
                        .hint_text(t(lang, TextKey::QuickListSearchPlaceholder)),
                );
                if state.focus_search {
                    search_edit.request_focus();
                    state.focus_search = false;
                }
                if !state.search.is_empty() && ui.small_button("×").clicked() {
                    state.search.clear();
                    search_edit.request_focus();
                }
            });

            ui.add_space(8.0);

            // Row 3: Compact filter pills
            ui.horizontal(|ui| {
                ui.selectable_value(
                    &mut state.filter,
                    QuickListFilter::All,
                    format!("{} ({all_count})", t(lang, TextKey::QuickListFilterAll)),
                );
                ui.selectable_value(
                    &mut state.filter,
                    QuickListFilter::Running,
                    format!(
                        "{} ({running_count})",
                        t(lang, TextKey::QuickListFilterRunning)
                    ),
                );
                ui.selectable_value(
                    &mut state.filter,
                    QuickListFilter::Sequences,
                    format!(
                        "{} ({seq_count})",
                        t(lang, TextKey::QuickListFilterSequences)
                    ),
                );
            });
        });

    egui::TopBottomPanel::bottom("quick_list_footer")
        .frame(egui::Frame::side_top_panel(&ctx.style()).inner_margin(Margin::symmetric(14, 6)))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t(lang, TextKey::QuickListFooterHint))
                        .small()
                        .weak(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{} app  •  {} seq", apps.len(), sequences.len()))
                            .small()
                            .weak(),
                    );
                });
            });
        });

    egui::CentralPanel::default()
        .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(Margin::symmetric(12, 10)))
        .show(ctx, |ui| {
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
                        20,
                    ))
                    .stroke(Stroke::new(1.0_f32, color))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.label(RichText::new(text).color(color).small());
                    });
                ui.add_space(8.0);
            }

            let all_sequences = filter_quick_sequences(sequences, &state.search);
            let all_apps = filter_and_sort_quick_apps(apps, running_states, &state.search);

            let filtered_sequences: Vec<&AppSequence> = match state.filter {
                QuickListFilter::All | QuickListFilter::Sequences => all_sequences,
                QuickListFilter::Running => all_sequences
                    .into_iter()
                    .filter(|seq| {
                        running_sequences.contains_key(&seq.id)
                            || seq.steps.iter().any(|st| {
                                matches!(&st.target, SequenceStepTarget::ManagedApp { app_id, .. } if running_states.contains_key(app_id))
                            })
                    })
                    .collect(),
            };

            let filtered_apps: Vec<&ManagedApp> = match state.filter {
                QuickListFilter::All => all_apps,
                QuickListFilter::Running => all_apps
                    .into_iter()
                    .filter(|a| running_states.contains_key(&a.id))
                    .collect(),
                QuickListFilter::Sequences => Vec::new(),
            };

            if filtered_sequences.is_empty() && filtered_apps.is_empty() {
                ui.add_space(32.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(t(lang, TextKey::QuickListEmpty)).weak());
                });
                return;
            }

            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let row_inner_w = (ui.available_width() - 28.0).max(220.0);

                    if !filtered_sequences.is_empty() {
                        ui.label(
                            RichText::new(t(lang, TextKey::QuickListSectionSequences))
                                .small()
                                .strong()
                                .weak(),
                        );
                        ui.add_space(5.0);

                        for seq in filtered_sequences {
                            let progress = running_sequences.get(&seq.id);
                            let any_step_running = seq.steps.iter().any(|st| {
                                matches!(&st.target, SequenceStepTarget::ManagedApp { app_id, .. } if running_states.contains_key(app_id))
                            });
                            let is_active = progress.is_some() || any_step_running;
                            let stroke_color = if is_active {
                                Color32::from_rgb(16, 185, 129)
                            } else {
                                ui.visuals().widgets.noninteractive.bg_stroke.color
                            };

                            egui::Frame::group(ui.style())
                                .fill(if is_active {
                                    active_card_fill
                                } else {
                                    card_fill
                                })
                                .stroke(Stroke::new(
                                    if is_active { 1.4_f32 } else { 1.0_f32 },
                                    stroke_color,
                                ))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_min_width(row_inner_w);
                                    ui.horizontal(|ui| {
                                        paint_badge_tile(ui, "SEQ", Color32::from_rgb(124, 58, 237));
                                        ui.add_space(6.0);

                                        let actions_w = if any_step_running { 148.0 } else { 76.0 };
                                        let text_w =
                                            (row_inner_w - 34.0 - 6.0 - actions_w - 10.0).max(90.0);

                                        ui.allocate_ui_with_layout(
                                            Vec2::new(text_w, 38.0),
                                            Layout::top_down(Align::LEFT),
                                            |ui| {
                                                ui.set_max_width(text_w);
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&seq.name)
                                                            .size(13.5)
                                                            .strong(),
                                                    )
                                                    .truncate(),
                                                );
                                                if let Some(prog) = progress {
                                                    ui.horizontal(|ui| {
                                                        ui.spinner();
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(prog)
                                                                    .small()
                                                                    .color(Color32::from_rgb(
                                                                        16, 185, 129,
                                                                    )),
                                                            )
                                                            .truncate(),
                                                        );
                                                    });
                                                } else {
                                                    let step_summary =
                                                        format!("{} step", seq.steps.len());
                                                    ui.horizontal(|ui| {
                                                        draw_inline_tag(
                                                            ui,
                                                            "SEQ",
                                                            Color32::from_rgb(124, 58, 237),
                                                        );
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(step_summary)
                                                                    .small()
                                                                    .weak(),
                                                            )
                                                            .truncate(),
                                                        );
                                                    });
                                                }
                                            },
                                        );

                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if any_step_running {
                                                    let stop_btn = egui::Button::new(
                                                        RichText::new(t(lang, TextKey::BtnStop))
                                                            .small(),
                                                    )
                                                    .stroke(Stroke::new(
                                                        1.0_f32,
                                                        Color32::from_rgb(239, 68, 68),
                                                    ));
                                                    if ui.add_sized([68.0, 26.0], stop_btn).clicked()
                                                    {
                                                        action = QuickListAction::StopSequence(
                                                            seq.id.clone(),
                                                        );
                                                    }
                                                }
                                                if ui
                                                    .add_enabled(
                                                        progress.is_none(),
                                                        egui::Button::new(
                                                            RichText::new(t(
                                                                lang,
                                                                TextKey::BtnLaunch,
                                                            ))
                                                            .small()
                                                            .strong(),
                                                        )
                                                        .min_size(Vec2::new(68.0, 26.0)),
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
                            ui.add_space(6.0);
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
                        ui.add_space(5.0);

                        for app in filtered_apps {
                            let running = running_states.get(&app.id);
                            let accent = accent_color_for_app(&app.kind);
                            let kind_label = match &app.kind {
                                AppKind::JsRunner { runner, .. } => runner.executable_name(),
                                AppKind::PipApp { installer, .. } => installer.badge(),
                                AppKind::AppImage { .. } => "AppImage",
                                AppKind::CliCommand { .. } => "CLI",
                            };

                            let has_url = running.and_then(|st| st.primary_url.as_ref()).is_some();
                            let stroke_color = if running.is_some() {
                                Color32::from_rgb(16, 185, 129)
                            } else {
                                ui.visuals().widgets.noninteractive.bg_stroke.color
                            };

                            egui::Frame::group(ui.style())
                                .fill(if running.is_some() {
                                    active_card_fill
                                } else {
                                    card_fill
                                })
                                .stroke(Stroke::new(
                                    if running.is_some() { 1.4_f32 } else { 1.0_f32 },
                                    stroke_color,
                                ))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_min_width(row_inner_w);
                                    ui.horizontal(|ui| {
                                        let thumb_size = Vec2::splat(34.0);
                                        if let Some(tex) = icon_cache.get_or_load(ctx, app) {
                                            ui.add(
                                                egui::Image::new(tex)
                                                    .fit_to_exact_size(thumb_size)
                                                    .corner_radius(CornerRadius::same(8)),
                                            );
                                        } else {
                                            paint_badge_tile(ui, &app_initials(&app.name), accent);
                                        }
                                        ui.add_space(6.0);

                                        let actions_w = if has_url { 136.0 } else { 76.0 };
                                        let text_w =
                                            (row_inner_w - 34.0 - 6.0 - actions_w - 10.0).max(90.0);

                                        ui.allocate_ui_with_layout(
                                            Vec2::new(text_w, 38.0),
                                            Layout::top_down(Align::LEFT),
                                            |ui| {
                                                ui.set_max_width(text_w);
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&app.name)
                                                            .size(13.5)
                                                            .strong(),
                                                    )
                                                    .truncate(),
                                                );
                                                ui.horizontal(|ui| {
                                                    draw_inline_tag(ui, kind_label, accent);
                                                    if let Some(st) = running {
                                                        if let Some(url) = &st.primary_url {
                                                            let short = url
                                                                .strip_prefix("http://")
                                                                .or_else(|| {
                                                                    url.strip_prefix("https://")
                                                                })
                                                                .unwrap_or(url);
                                                            ui.add(
                                                                egui::Label::new(
                                                                    RichText::new(format!(
                                                                        "● {short}"
                                                                    ))
                                                                    .small()
                                                                    .monospace()
                                                                    .color(Color32::from_rgb(
                                                                        16, 185, 129,
                                                                    )),
                                                                )
                                                                .truncate(),
                                                            )
                                                            .on_hover_text(url);
                                                        } else {
                                                            draw_inline_tag(
                                                                ui,
                                                                t(lang, TextKey::BadgeRunning),
                                                                Color32::from_rgb(16, 185, 129),
                                                            );
                                                        }
                                                    } else if let Some((preview, _)) =
                                                        crate::process_manager::preview_target_url(
                                                            app.custom_port,
                                                            app.custom_url.as_deref(),
                                                            app.kind.extra_args(),
                                                        )
                                                    {
                                                        let short = preview
                                                            .strip_prefix("http://")
                                                            .or_else(|| {
                                                                preview.strip_prefix("https://")
                                                            })
                                                            .unwrap_or(&preview);
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(short)
                                                                    .small()
                                                                    .monospace()
                                                                    .weak(),
                                                            )
                                                            .truncate(),
                                                        );
                                                    }
                                                });
                                            },
                                        );

                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if let Some(st) = running {
                                                    let stop_btn = egui::Button::new(
                                                        RichText::new(t(lang, TextKey::BtnStop))
                                                            .small(),
                                                    )
                                                    .stroke(Stroke::new(
                                                        1.0_f32,
                                                        Color32::from_rgb(239, 68, 68),
                                                    ));
                                                    if ui.add_sized([68.0, 26.0], stop_btn).clicked()
                                                    {
                                                        action =
                                                            QuickListAction::StopApp(app.id.clone());
                                                    }
                                                    if let Some(url) = &st.primary_url {
                                                        let open_btn = egui::Button::new(
                                                            RichText::new(t(
                                                                lang,
                                                                TextKey::QuickListBtnOpen,
                                                            ))
                                                            .small()
                                                            .strong(),
                                                        );
                                                        if ui
                                                            .add_sized([56.0, 26.0], open_btn)
                                                            .on_hover_text(url)
                                                            .clicked()
                                                        {
                                                            action = QuickListAction::OpenUrl(
                                                                url.clone(),
                                                            );
                                                        }
                                                    }
                                                } else {
                                                    let launch_btn = egui::Button::new(
                                                        RichText::new(t(lang, TextKey::BtnLaunch))
                                                            .small()
                                                            .strong(),
                                                    );
                                                    if ui
                                                        .add_sized([68.0, 26.0], launch_btn)
                                                        .clicked()
                                                    {
                                                        action = QuickListAction::LaunchApp(
                                                            app.id.clone(),
                                                        );
                                                    }
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(6.0);
                        }
                    }
                });
        });

    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        DiscoverySource, JsRunnerKind, PipInstallerKind, SequenceStep, UpdateConfig, VersionSpec,
    };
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
            custom_url: None,
            notes: String::new(),
            clean_library_env: None,
            custom_env_vars: Vec::new(),
            linux_png_icon_fallback: false,
        }
    }

    #[test]
    fn quick_list_sorts_running_then_favorite_then_alphabetical() {
        let mut fav_cli = sample_app(
            "f",
            "Fav Tool",
            AppKind::CliCommand {
                command: "lemond".to_string(),
                extra_args: vec![],
                working_dir: None,
                run_in_terminal: false,
            },
            true,
        );
        fav_cli.custom_url = Some("http://localhost:13305/lemonade".to_string());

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
            fav_cli,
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
            sample_app(
                "p",
                "Open WebUI",
                AppKind::PipApp {
                    package: "open-webui".to_string(),
                    executable: PathBuf::from("/home/u/.local/bin/open-webui"),
                    installer: PipInstallerKind::Pipx,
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
        assert_eq!(ids, vec!["r", "f", "a", "p", "z"]);

        let cli_filtered = filter_and_sort_quick_apps(&apps, &running, "lemond");
        assert_eq!(cli_filtered.len(), 1);
        assert_eq!(cli_filtered[0].id, "f");

        let url_filtered = filter_and_sort_quick_apps(&apps, &running, "13305/lemonade");
        assert_eq!(url_filtered.len(), 1);
        assert_eq!(url_filtered[0].id, "f");

        let pkg_filtered = filter_and_sort_quick_apps(&apps, &running, "inspector");
        assert_eq!(pkg_filtered.len(), 1);
        assert_eq!(pkg_filtered[0].id, "r");

        let pip_filtered = filter_and_sort_quick_apps(&apps, &running, "pipx");
        assert_eq!(pip_filtered.len(), 1);
        assert_eq!(pip_filtered[0].id, "p");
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
        assert_eq!(all[0].id, "s2");
    }
}
