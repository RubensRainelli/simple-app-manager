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

use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};

use crate::models::{AppKind, ManagedApp};
use crate::tray::generate_tray_icon_rgba;

/// Returns the application window icon for `eframe::NativeOptions`.
pub fn window_icon_data() -> egui::IconData {
    let (rgba, width, height) = generate_tray_icon_rgba();
    egui::IconData {
        rgba,
        width,
        height,
    }
}

/// Accent colors used on badges and avatar tiles.
pub fn accent_color_for_app(kind: &AppKind) -> Color32 {
    match kind {
        AppKind::AppImage { .. } => Color32::from_rgb(37, 99, 235),
        AppKind::JsRunner { runner, .. } => match runner {
            crate::models::JsRunnerKind::Npx => Color32::from_rgb(16, 150, 96),
            crate::models::JsRunnerKind::Bunx => Color32::from_rgb(217, 119, 6),
            crate::models::JsRunnerKind::Pnpx => Color32::from_rgb(124, 58, 237),
        },
    }
}

/// Lightweight in-memory texture cache for raster icons loaded from disk.
#[derive(Default)]
pub struct AppIconCache {
    textures: HashMap<PathBuf, Option<TextureHandle>>,
}

impl AppIconCache {
    pub fn get_or_load(&mut self, ctx: &Context, app: &ManagedApp) -> Option<&TextureHandle> {
        let path = app
            .icon_path
            .as_ref()
            .or_else(|| app.launcher.as_ref().and_then(|l| l.icon_path.as_ref()))?;

        if !self.textures.contains_key(path) {
            let loaded = load_raster_texture(ctx, path);
            self.textures.insert(path.clone(), loaded);
        }

        self.textures.get(path).and_then(|opt| opt.as_ref())
    }

    pub fn invalidate(&mut self, path: &PathBuf) {
        self.textures.remove(path);
    }
}

fn load_raster_texture(ctx: &Context, path: &PathBuf) -> Option<TextureHandle> {
    if !path.is_file() {
        return None;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "svg" {
        // Fallback SVG icons are rendered cleanly with crisp vector/badge UI or egui_extras URI when needed;
        // raster formats load directly via `image`.
        return None;
    }

    let bytes = std::fs::read(path).ok()?;
    let dyn_img = image::load_from_memory(&bytes).ok()?;
    let rgba = dyn_img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_img = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture(path.to_string_lossy(), color_img, TextureOptions::LINEAR))
}
