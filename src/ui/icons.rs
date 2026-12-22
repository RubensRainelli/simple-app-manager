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
use std::path::{Path, PathBuf};

use egui::{Color32, ColorImage, Context, SizeHint, TextureHandle, TextureOptions};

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
        AppKind::PipApp { .. } => Color32::from_rgb(55, 118, 171),
        AppKind::CliCommand { .. } => Color32::from_rgb(13, 148, 136),
    }
}

const MAX_CACHED_ICONS: usize = 64;

/// Lightweight in-memory texture cache for raster and SVG icons loaded from disk.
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

        self.get_or_load_path(ctx, path)
    }

    pub fn get_or_load_path(&mut self, ctx: &Context, path: &Path) -> Option<&TextureHandle> {
        if !path.is_file() {
            return None;
        }
        if !self.textures.contains_key(path) {
            if self.textures.len() >= MAX_CACHED_ICONS {
                self.textures.clear();
            }
            let loaded = load_icon_texture(ctx, path);
            self.textures.insert(path.to_path_buf(), loaded);
        }

        self.textures.get(path).and_then(|opt| opt.as_ref())
    }

    pub fn invalidate(&mut self, path: &Path) {
        self.textures.remove(path);
    }

    pub fn clear(&mut self) {
        self.textures.clear();
    }
}

fn load_icon_texture(ctx: &Context, path: &Path) -> Option<TextureHandle> {
    if !path.is_file() {
        return None;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let bytes = std::fs::read(path).ok()?;
    let color_img = if ext == "svg" {
        egui_extras::image::load_svg_bytes_with_size(&bytes, Some(SizeHint::Size(64, 64))).ok()?
    } else {
        let dyn_img = image::load_from_memory(&bytes).ok()?;
        let resized = if dyn_img.width() > 64 || dyn_img.height() > 64 {
            dyn_img.thumbnail(64, 64)
        } else {
            dyn_img
        };
        let rgba = resized.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
    };
    Some(ctx.load_texture(path.to_string_lossy(), color_img, TextureOptions::LINEAR))
}
