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

use std::fs;
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::process::{Command, Stdio};
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

use directories::{BaseDirs, UserDirs};

use crate::models::{
    slugify, strip_explicit_version, AppKind, DiscoverySource, JsRunnerKind, LauncherInfo,
    ManagedApp, UpdateConfig, VersionSpec,
};
use crate::storage::atomic_write;

/// Platform directories where OS launchers, wrapper scripts, icons, and PID files live.
#[derive(Debug, Clone)]
pub struct LauncherPaths {
    pub linux_bin_dir: PathBuf,
    pub linux_applications_dir: PathBuf,
    pub linux_icons_dir: PathBuf,
    pub windows_start_menu_dir: PathBuf,
    pub windows_wrappers_dir: PathBuf,
    pub macos_applications_dir: PathBuf,
    pub macos_icons_dir: PathBuf,
    pub pid_dir: PathBuf,
}

impl LauncherPaths {
    pub fn system_default(pid_dir: PathBuf) -> Self {
        let home = UserDirs::new()
            .map(|u| u.home_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let base = BaseDirs::new();

        let linux_bin_dir = home.join(".local").join("bin");
        let linux_applications_dir = base
            .as_ref()
            .map(|b| b.data_local_dir().join("applications"))
            .unwrap_or_else(|| home.join(".local/share/applications"));
        let linux_icons_dir = base
            .as_ref()
            .map(|b| b.data_local_dir().join("icons/simple-app-manager"))
            .unwrap_or_else(|| home.join(".local/share/icons/simple-app-manager"));

        let windows_start_menu_dir = base
            .as_ref()
            .map(|b| b.data_dir().join("Microsoft/Windows/Start Menu/Programs"))
            .unwrap_or_else(|| home.join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs"));
        let windows_wrappers_dir = base
            .as_ref()
            .map(|b| b.data_local_dir().join("simple-app-manager/wrappers"))
            .unwrap_or_else(|| home.join("AppData/Local/simple-app-manager/wrappers"));

        let macos_applications_dir = home.join("Applications");
        let macos_icons_dir = base
            .as_ref()
            .map(|b| b.data_local_dir().join("simple-app-manager/icons"))
            .unwrap_or_else(|| home.join("Library/Application Support/simple-app-manager/icons"));

        Self {
            linux_bin_dir,
            linux_applications_dir,
            linux_icons_dir,
            windows_start_menu_dir,
            windows_wrappers_dir,
            macos_applications_dir,
            macos_icons_dir,
            pid_dir,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_dirs(
        linux_bin_dir: PathBuf,
        linux_applications_dir: PathBuf,
        linux_icons_dir: PathBuf,
        windows_start_menu_dir: PathBuf,
        windows_wrappers_dir: PathBuf,
        macos_applications_dir: PathBuf,
        macos_icons_dir: PathBuf,
        pid_dir: PathBuf,
    ) -> Self {
        Self {
            linux_bin_dir,
            linux_applications_dir,
            linux_icons_dir,
            windows_start_menu_dir,
            windows_wrappers_dir,
            macos_applications_dir,
            macos_icons_dir,
            pid_dir,
        }
    }

    pub fn wrapper_path_for_slug(&self, slug: &str) -> PathBuf {
        self.linux_bin_dir.join(format!("sam-{slug}"))
    }

    pub fn desktop_path_for_slug(&self, slug: &str) -> PathBuf {
        self.linux_applications_dir
            .join(format!("sam-{slug}.desktop"))
    }

    pub fn windows_cmd_for_slug(&self, slug: &str) -> PathBuf {
        self.windows_wrappers_dir.join(format!("sam-{slug}.cmd"))
    }

    pub fn windows_vbs_for_slug(&self, slug: &str) -> PathBuf {
        self.windows_wrappers_dir.join(format!("sam-{slug}.vbs"))
    }

    pub fn windows_lnk_for_name(&self, display_name: &str, slug: &str) -> PathBuf {
        let safe = sanitize_windows_shortcut_name(display_name);
        let final_name = if safe.is_empty() {
            format!("sam-{slug}")
        } else {
            safe
        };
        self.windows_start_menu_dir
            .join(format!("{final_name}.lnk"))
    }

    pub fn macos_app_bundle_for_name(&self, display_name: &str, slug: &str) -> PathBuf {
        let safe = sanitize_macos_bundle_name(display_name);
        let final_name = if safe.is_empty() {
            format!("sam-{slug}")
        } else {
            safe
        };
        self.macos_applications_dir
            .join(format!("{final_name}.app"))
    }
}

fn sanitize_windows_shortcut_name(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            _ => c,
        })
        .collect::<String>()
        .trim()
        .to_string()
}

fn sanitize_macos_bundle_name(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '/' | ':' => '-',
            _ => c,
        })
        .collect::<String>()
        .trim()
        .trim_start_matches('.')
        .to_string()
}

/// Quotes a single POSIX shell argument using single quotes when needed.
pub fn posix_shell_quote(arg: &str) -> String {
    if !arg.is_empty()
        && arg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./:@=+".contains(&b))
    {
        arg.to_string()
    } else {
        let escaped = arg.replace('\'', "'\"'\"'");
        format!("'{escaped}'")
    }
}

/// Renders a POSIX `/bin/sh` wrapper script for launching an AppImage, PipApp, CLI command, or JS runner cleanly.
pub fn render_linux_wrapper(
    app: &ManagedApp,
    slug: &str,
    enriched_path: &str,
    pid_dir: &Path,
) -> String {
    let mut lines = vec![
        "#!/bin/sh".to_string(),
        "# Generated by Simple App Manager (PEFL v1.0)".to_string(),
        format!("export PATH={}", posix_shell_quote(enriched_path)),
        format!(
            "unset {}",
            crate::process_manager::APPIMAGE_ENV_KEYS.join(" ")
        ),
    ];

    if app.effective_clean_library_env() {
        lines.push(format!(
            "unset {}",
            crate::process_manager::LIBRARY_ENV_KEYS.join(" ")
        ));
    }

    let (custom_sets, custom_unsets) =
        crate::process_manager::parse_custom_env_entries(&app.custom_env_vars);
    for key in custom_unsets {
        lines.push(format!("unset {key}"));
    }
    for (key, value) in custom_sets {
        lines.push(format!("export {key}={}", posix_shell_quote(&value)));
    }

    lines.push(format!(
        "mkdir -p {}",
        posix_shell_quote(&pid_dir.to_string_lossy())
    ));
    lines.push(format!(
        "echo $$ > {}",
        posix_shell_quote(&pid_dir.join(format!("{slug}.pid")).to_string_lossy())
    ));

    if let Some(wd) = app.kind.working_dir() {
        lines.push(format!(
            "cd {} || exit 1",
            posix_shell_quote(&wd.to_string_lossy())
        ));
    }

    let exec_cmd = match &app.kind {
        AppKind::AppImage {
            path, extra_args, ..
        } => {
            let mut parts = vec![posix_shell_quote(&path.to_string_lossy())];
            for a in extra_args {
                parts.push(posix_shell_quote(a));
            }
            parts.push("\"$@\"".to_string());
            parts.join(" ")
        }
        AppKind::PipApp {
            executable,
            extra_args,
            ..
        } => {
            let mut parts = vec![posix_shell_quote(&executable.to_string_lossy())];
            for a in extra_args {
                parts.push(posix_shell_quote(a));
            }
            parts.push("\"$@\"".to_string());
            parts.join(" ")
        }
        AppKind::JsRunner {
            runner,
            package,
            version_spec,
            extra_args,
            ..
        } => {
            let mut parts = vec![posix_shell_quote(runner.executable_name())];
            if *runner == JsRunnerKind::Npx {
                parts.push("--yes".to_string());
            }
            parts.push(posix_shell_quote(&version_spec.format_package_arg(package)));
            for a in extra_args {
                parts.push(posix_shell_quote(a));
            }
            parts.push("\"$@\"".to_string());
            parts.join(" ")
        }
        AppKind::CliCommand {
            command,
            extra_args,
            ..
        } => {
            let mut parts = vec![posix_shell_quote(command.trim())];
            for a in extra_args {
                parts.push(posix_shell_quote(a));
            }
            parts.push("\"$@\"".to_string());
            parts.join(" ")
        }
    };

    lines.push(format!("exec {exec_cmd}"));
    lines.join("\n") + "\n"
}

/// Renders a Freedesktop `.desktop` entry pointing to the wrapper script.
pub fn render_desktop_entry(
    app: &ManagedApp,
    wrapper_path: &Path,
    icon_path: Option<&Path>,
    categories: &[String],
    terminal: bool,
) -> String {
    let exec_str = {
        let p = wrapper_path.to_string_lossy();
        if p.contains(' ') {
            format!("\"{}\"", p.replace('"', "\\\""))
        } else {
            p.into_owned()
        }
    };
    let comment = if app.description.trim().is_empty() {
        format!(
            "Launched via Simple App Manager ({})",
            app.kind.runner_badge()
        )
    } else {
        app.description
            .replace(['\n', '\r'], " ")
            .trim()
            .to_string()
    };
    let icon_line = icon_path
        .map(|p| format!("Icon={}", p.to_string_lossy()))
        .unwrap_or_else(|| "Icon=application-x-executable".to_string());

    let mut cats: Vec<String> = categories
        .iter()
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .collect();
    if cats.is_empty() {
        cats.push("Utility".to_string());
    }
    let cat_line = format!("{};", cats.join(";"));

    format!(
        "[Desktop Entry]\n\
         Version=1.0\n\
         Type=Application\n\
         Name={}\n\
         Comment={comment}\n\
         Exec={exec_str}\n\
         {icon_line}\n\
         Terminal={}\n\
         Categories={cat_line}\n\
         StartupNotify=true\n\
         X-SimpleAppManager-Id={}\n",
        app.name.replace(['\n', '\r'], " ").trim(),
        if terminal { "true" } else { "false" },
        app.id
    )
}

/// Renders a Windows `.cmd` helper batch script with enriched PATH.
pub fn render_windows_cmd(app: &ManagedApp, enriched_path: &str) -> String {
    let mut lines = vec![
        "@echo off".to_string(),
        "setlocal".to_string(),
        format!("set \"PATH={enriched_path};%PATH%\""),
    ];

    let (custom_sets, custom_unsets) =
        crate::process_manager::parse_custom_env_entries(&app.custom_env_vars);
    for key in custom_unsets {
        lines.push(format!("set \"{key}=\""));
    }
    for (key, value) in custom_sets {
        lines.push(format!("set \"{key}={value}\""));
    }

    if let Some(wd) = app.kind.working_dir() {
        lines.push(format!("cd /d \"{}\"", wd.to_string_lossy()));
    }

    let cmd = match &app.kind {
        AppKind::AppImage {
            path, extra_args, ..
        } => {
            let mut parts = vec![format!("\"{}\"", path.to_string_lossy())];
            for a in extra_args {
                parts.push(win_quote(a));
            }
            parts.join(" ")
        }
        AppKind::PipApp {
            executable,
            extra_args,
            ..
        } => {
            let mut parts = vec![format!("\"{}\"", executable.to_string_lossy())];
            for a in extra_args {
                parts.push(win_quote(a));
            }
            parts.join(" ")
        }
        AppKind::JsRunner {
            runner,
            package,
            version_spec,
            extra_args,
            ..
        } => {
            let mut parts = vec![runner.executable_name().to_string()];
            if *runner == JsRunnerKind::Npx {
                parts.push("--yes".to_string());
            }
            parts.push(win_quote(&version_spec.format_package_arg(package)));
            for a in extra_args {
                parts.push(win_quote(a));
            }
            parts.join(" ")
        }
        AppKind::CliCommand {
            command,
            extra_args,
            ..
        } => {
            let mut parts = vec![win_quote(command.trim())];
            for a in extra_args {
                parts.push(win_quote(a));
            }
            parts.join(" ")
        }
    };

    lines.push(cmd);
    lines.join("\r\n") + "\r\n"
}

pub(crate) fn win_quote(arg: &str) -> String {
    if arg.contains(' ') || arg.contains('"') || arg.contains('&') {
        format!("\"{}\"", arg.replace('"', "\\\""))
    } else {
        arg.to_string()
    }
}

/// Renders a silent VBScript wrapper so Windows Start Menu `.lnk` launches without a console window.
pub fn render_windows_vbs(cmd_path: &Path) -> String {
    let escaped = cmd_path.to_string_lossy().replace('"', "\"\"");
    format!(
        "Set WshShell = CreateObject(\"WScript.Shell\")\r\n\
         WshShell.Run \"\"\"{escaped}\"\"\", 0, False\r\n"
    )
}

/// Escapes special XML characters for Apple `Info.plist` files.
pub fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Renders an Apple `Contents/Info.plist` XML manifest for a native `.app` launcher bundle.
pub fn render_macos_info_plist(app: &ManagedApp, slug: &str, has_icon: bool) -> String {
    let escaped_name = xml_escape(app.name.trim());
    let escaped_slug = xml_escape(slug);
    let icon_entry = if has_icon {
        "  <key>CFBundleIconFile</key>\n  <string>AppIcon</string>\n"
    } else {
        ""
    };

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
           <key>CFBundleName</key>\n\
           <string>{escaped_name}</string>\n\
           <key>CFBundleDisplayName</key>\n\
           <string>{escaped_name}</string>\n\
           <key>CFBundleIdentifier</key>\n\
           <string>it.rubensrainelli.simple-app-manager.{escaped_slug}</string>\n\
           <key>CFBundleVersion</key>\n\
           <string>1.0</string>\n\
           <key>CFBundleShortVersionString</key>\n\
           <string>1.0</string>\n\
           <key>CFBundleExecutable</key>\n\
           <string>sam-launcher</string>\n\
           <key>CFBundlePackageType</key>\n\
           <string>APPL</string>\n\
           <key>LSUIElement</key>\n\
           <false/>\n\
         {icon_entry}</dict>\n\
         </plist>\n"
    )
}

/// Renders the `Contents/MacOS/sam-launcher` script for a macOS `.app` bundle.
pub fn render_macos_launcher_script(
    app: &ManagedApp,
    slug: &str,
    enriched_path: &str,
    pid_dir: &Path,
    terminal: bool,
) -> String {
    if !terminal {
        return render_linux_wrapper(app, slug, enriched_path, pid_dir);
    }

    let mut cmd_parts = vec![
        format!("export PATH={}", posix_shell_quote(enriched_path)),
        format!(
            "unset {}",
            crate::process_manager::APPIMAGE_ENV_KEYS.join(" ")
        ),
    ];
    if app.effective_clean_library_env() {
        cmd_parts.push(format!(
            "unset {}",
            crate::process_manager::LIBRARY_ENV_KEYS.join(" ")
        ));
    }
    let (custom_sets, custom_unsets) =
        crate::process_manager::parse_custom_env_entries(&app.custom_env_vars);
    for key in custom_unsets {
        cmd_parts.push(format!("unset {key}"));
    }
    for (key, value) in custom_sets {
        cmd_parts.push(format!("export {key}={}", posix_shell_quote(&value)));
    }
    cmd_parts.push(format!(
        "mkdir -p {}",
        posix_shell_quote(&pid_dir.to_string_lossy())
    ));
    if let Some(wd) = app.kind.working_dir() {
        cmd_parts.push(format!(
            "cd {} || exit 1",
            posix_shell_quote(&wd.to_string_lossy())
        ));
    }

    let run_cmd = match &app.kind {
        AppKind::AppImage {
            path, extra_args, ..
        } => {
            let mut parts = vec![posix_shell_quote(&path.to_string_lossy())];
            for a in extra_args {
                parts.push(posix_shell_quote(a));
            }
            parts.join(" ")
        }
        AppKind::PipApp {
            executable,
            extra_args,
            ..
        } => {
            let mut parts = vec![posix_shell_quote(&executable.to_string_lossy())];
            for a in extra_args {
                parts.push(posix_shell_quote(a));
            }
            parts.join(" ")
        }
        AppKind::JsRunner {
            runner,
            package,
            version_spec,
            extra_args,
            ..
        } => {
            let mut parts = vec![posix_shell_quote(runner.executable_name())];
            if *runner == JsRunnerKind::Npx {
                parts.push("--yes".to_string());
            }
            parts.push(posix_shell_quote(&version_spec.format_package_arg(package)));
            for a in extra_args {
                parts.push(posix_shell_quote(a));
            }
            parts.join(" ")
        }
        AppKind::CliCommand {
            command,
            extra_args,
            ..
        } => {
            let mut parts = vec![posix_shell_quote(command.trim())];
            for a in extra_args {
                parts.push(posix_shell_quote(a));
            }
            parts.join(" ")
        }
    };
    cmd_parts.push(run_cmd);
    let full_shell_cmd = cmd_parts.join("; ");
    let applescript_escaped = full_shell_cmd.replace('\\', "\\\\").replace('"', "\\\"");

    format!(
        "#!/bin/sh\n\
         # Generated by Simple App Manager (PEFL v1.0)\n\
         exec /usr/bin/osascript -e 'tell application \"Terminal\"' -e 'activate' -e \"do script \\\"{applescript_escaped}\\\"\" -e 'end tell'\n"
    )
}

/// Generates a crisp 256x256 SVG fallback icon for apps that lack an embedded or custom icon.
pub fn generate_fallback_svg_icon(app_name: &str, is_appimage: bool) -> String {
    let initials: String = app_name
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let badge_text = if initials.is_empty() {
        "APP".to_string()
    } else {
        initials
    };

    let (grad_start, grad_end) = if is_appimage {
        ("#2563EB", "#06B6D4")
    } else {
        ("#7C3AED", "#EC4899")
    };

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">
  <defs>
    <linearGradient id="bg" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="{grad_start}"/>
      <stop offset="100%" stop-color="{grad_end}"/>
    </linearGradient>
  </defs>
  <rect x="16" y="16" width="224" height="224" rx="52" fill="url(#bg)"/>
  <text x="128" y="152" font-family="sans-serif" font-weight="700" font-size="92" text-anchor="middle" fill="#FFFFFF">{badge_text}</text>
</svg>
"##
    )
}

/// Creates a `.lnk` file via `mslnk` on Windows.
#[cfg(target_os = "windows")]
pub fn create_windows_shortcut_file(
    target_exe: &Path,
    args: &str,
    working_dir: Option<&Path>,
    description: &str,
    icon: Option<&Path>,
    dest_lnk: &Path,
) -> Result<(), String> {
    if let Some(parent) = dest_lnk.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating Start Menu dir {}: {e}", parent.display()))?;
    }
    let mut sl =
        mslnk::ShellLink::new(target_exe).map_err(|e| format!("Failed creating ShellLink: {e}"))?;
    if !args.is_empty() {
        sl.set_arguments(Some(args.to_string()));
    }
    if let Some(wd) = working_dir {
        sl.set_working_dir(Some(wd.to_string_lossy().into_owned()));
    }
    if !description.trim().is_empty() {
        sl.set_name(Some(description.trim().to_string()));
    }
    if let Some(icon_p) = icon {
        if icon_p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("ico"))
        {
            sl.set_icon_location(Some(icon_p.to_string_lossy().into_owned()));
        }
    }
    sl.create_lnk(dest_lnk)
        .map_err(|e| format!("Failed writing .lnk {}: {e}", dest_lnk.display()))
}

/// Returns `true` if `value` starts with `http://` or `https://` (case-insensitive).
pub fn is_http_url(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.len() >= 7
        && (trimmed[..7].eq_ignore_ascii_case("http://")
            || (trimmed.len() >= 8 && trimmed[..8].eq_ignore_ascii_case("https://")))
}

/// Hard cap (8 MiB) on downloaded icon payloads to keep RAM and disk bounded.
const MAX_WEB_ICON_BYTES: u64 = 8 * 1024 * 1024;

/// Downloads raw icon bytes from an HTTP(S) URL with a 15-second timeout and 8 MiB hard read cap.
pub fn fetch_icon_bytes_from_url(url: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    use std::time::Duration;

    let trimmed = url.trim();
    if !is_http_url(trimmed) {
        return Err("Icon URL must start with http:// or https://".to_string());
    }

    let agent = crate::updater::build_http_agent();
    let resp = agent
        .get(trimmed)
        .timeout(Duration::from_secs(15))
        .call()
        .map_err(|e| format!("Failed downloading icon from {trimmed}: {e}"))?;

    let mut bytes = Vec::new();
    resp.into_reader()
        .take(MAX_WEB_ICON_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Failed reading icon response: {e}"))?;

    if bytes.len() as u64 > MAX_WEB_ICON_BYTES {
        return Err("Icon download exceeds 8 MiB limit".to_string());
    }
    if bytes.is_empty() {
        return Err("Downloaded icon is empty".to_string());
    }
    Ok(bytes)
}

fn looks_like_svg_bytes(bytes: &[u8]) -> bool {
    let without_bom = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let prefix_len = without_bom.len().min(512);
    let prefix = String::from_utf8_lossy(&without_bom[..prefix_len]);
    let trimmed = prefix.trim_start();
    trimmed.to_ascii_lowercase().contains("<svg")
}

/// Converts raster icon bytes (PNG/JPEG/ICO/WebP/GIF) to lossless WebP (max 256×256) or preserves SVG.
pub fn save_icon_bytes_as_webp(
    bytes: &[u8],
    dest_dir: &Path,
    slug: &str,
) -> Result<PathBuf, String> {
    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed creating icons dir {}: {e}", dest_dir.display()))?;

    if looks_like_svg_bytes(bytes) {
        let svg_dest = dest_dir.join(format!("sam-{slug}.svg"));
        atomic_write(&svg_dest, bytes)?;
        return Ok(svg_dest);
    }

    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("Unsupported or invalid image data: {e}"))?;
    let resized = if img.width() > 256 || img.height() > 256 {
        img.resize(256, 256, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    let mut encoded = Vec::new();
    let encoder = image::codecs::webp::WebPEncoder::new_lossless(&mut encoded);
    encoder
        .encode(
            rgba.as_raw(),
            rgba.width(),
            rgba.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| format!("Failed encoding WebP icon: {e}"))?;

    let dest = dest_dir.join(format!("sam-{slug}.webp"));
    atomic_write(&dest, &encoded)?;
    Ok(dest)
}

/// Fetches an HTTP(S) icon and stores it inside `dest_dir` as `sam-{slug}.webp` (or `.svg` for vector icons).
pub fn fetch_and_save_web_icon(url: &str, dest_dir: &Path, slug: &str) -> Result<PathBuf, String> {
    let bytes = fetch_icon_bytes_from_url(url)?;
    save_icon_bytes_as_webp(&bytes, dest_dir, slug)
}

/// Ensures an icon file on disk is saved inside `dest_dir` as lossless `sam-{slug}.webp` (or preserved as `.svg`).
pub fn ensure_webp_icon(src_path: &Path, dest_dir: &Path, slug: &str) -> Result<PathBuf, String> {
    if !src_path.is_file() {
        return Err(format!("Icon file not found: {}", src_path.display()));
    }
    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed creating icons dir {}: {e}", dest_dir.display()))?;

    let is_svg_ext = src_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    if is_svg_ext {
        let dest_svg = dest_dir.join(format!("sam-{slug}.svg"));
        if !paths_match(src_path, &dest_svg) {
            fs::copy(src_path, &dest_svg)
                .map_err(|e| format!("Failed copying SVG icon {}: {e}", src_path.display()))?;
        }
        return Ok(dest_svg);
    }

    let dest_webp = dest_dir.join(format!("sam-{slug}.webp"));
    if paths_match(src_path, &dest_webp) {
        return Ok(dest_webp);
    }

    let bytes = fs::read(src_path)
        .map_err(|e| format!("Failed reading icon {}: {e}", src_path.display()))?;
    save_icon_bytes_as_webp(&bytes, dest_dir, slug)
}

/// Exports a companion PNG (`sam-{slug}.png`, max 256×256) for Linux desktops lacking WebP icon support.
pub fn export_linux_png_companion(
    icon_path: &Path,
    icons_dir: &Path,
    slug: &str,
) -> Result<PathBuf, String> {
    fs::create_dir_all(icons_dir)
        .map_err(|e| format!("Failed creating icons dir {}: {e}", icons_dir.display()))?;
    let bytes = fs::read(icon_path)
        .map_err(|e| format!("Failed reading icon {}: {e}", icon_path.display()))?;
    let img = image::load_from_memory(&bytes)
        .map_err(|e| format!("Failed decoding icon for PNG export: {e}"))?;
    let resized = if img.width() > 256 || img.height() > 256 {
        img.resize(256, 256, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let mut buf = std::io::Cursor::new(Vec::new());
    resized
        .write_to(&mut buf, image::ImageFormat::Png)
        .map_err(|e| format!("Failed encoding PNG fallback icon: {e}"))?;
    let dest = icons_dir.join(format!("sam-{slug}.png"));
    atomic_write(&dest, buf.get_ref())?;
    Ok(dest)
}

/// Resolves the `Icon=` path written to a Linux `.desktop` entry, honoring `linux_png_icon_fallback`.
pub fn resolve_linux_desktop_icon(
    app: &ManagedApp,
    icon_path: &Path,
    icons_dir: &Path,
    slug: &str,
) -> PathBuf {
    let ext = icon_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let companion_png = icons_dir.join(format!("sam-{slug}.png"));

    if app.linux_png_icon_fallback && ext != "png" && ext != "svg" {
        if let Ok(png_path) = export_linux_png_companion(icon_path, icons_dir, slug) {
            return png_path;
        }
    } else if !app.linux_png_icon_fallback && ext == "webp" && companion_png.is_file() {
        let _ = fs::remove_file(&companion_png);
    }

    icon_path.to_path_buf()
}

/// Rasterizes SVG bytes to an RGBA image targeting `target_size`×`target_size` (preserving aspect ratio).
pub fn rasterize_svg_to_rgba(
    svg_bytes: &[u8],
    target_size: u32,
) -> Result<image::RgbaImage, String> {
    let color_img = egui_extras::image::load_svg_bytes_with_size(
        svg_bytes,
        Some(egui::SizeHint::Size(target_size, target_size)),
    )
    .map_err(|e| format!("Failed rasterizing SVG icon: {e}"))?;
    let width = u32::try_from(color_img.size[0])
        .map_err(|_| "Rasterized SVG width overflow".to_string())?;
    let height = u32::try_from(color_img.size[1])
        .map_err(|_| "Rasterized SVG height overflow".to_string())?;
    let raw_rgba: Vec<u8> = color_img
        .pixels
        .iter()
        .flat_map(|px| px.to_srgba_unmultiplied())
        .collect();
    image::RgbaImage::from_raw(width, height, raw_rgba)
        .ok_or_else(|| "Rasterized SVG pixel buffer size mismatch".to_string())
}

/// Exports a companion Windows `.ico` (`sam-{slug}.ico`, max 256×256 square RGBA) for Start Menu `.lnk` shortcuts.
pub fn export_windows_ico_companion(
    icon_path: &Path,
    icons_dir: &Path,
    slug: &str,
) -> Result<PathBuf, String> {
    if icon_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ico"))
    {
        return Ok(icon_path.to_path_buf());
    }
    fs::create_dir_all(icons_dir)
        .map_err(|e| format!("Failed creating icons dir {}: {e}", icons_dir.display()))?;
    let bytes = fs::read(icon_path)
        .map_err(|e| format!("Failed reading icon {}: {e}", icon_path.display()))?;
    let is_svg = icon_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
        || looks_like_svg_bytes(&bytes);
    let img = if is_svg {
        image::DynamicImage::ImageRgba8(rasterize_svg_to_rgba(&bytes, 128)?)
    } else {
        image::load_from_memory(&bytes)
            .map_err(|e| format!("Failed decoding icon for ICO export: {e}"))?
    };
    let resized = if img.width() > 256 || img.height() > 256 {
        img.resize(256, 256, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    let side = rgba.width().max(rgba.height()).clamp(1, 256);
    let mut canvas = image::RgbaImage::new(side, side);
    let offset_x = i64::from(side - rgba.width()) / 2;
    let offset_y = i64::from(side - rgba.height()) / 2;
    image::imageops::overlay(&mut canvas, &rgba, offset_x, offset_y);

    use image::ImageEncoder;

    let mut encoded = Vec::new();
    let encoder = image::codecs::ico::IcoEncoder::new(&mut encoded);
    encoder
        .write_image(canvas.as_raw(), side, side, image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("Failed encoding Windows ICO icon: {e}"))?;

    let dest = icons_dir.join(format!("sam-{slug}.ico"));
    atomic_write(&dest, &encoded)?;
    Ok(dest)
}

/// Prepares an icon inside `icons_dir` for a named entity (custom icon converted to WebP/SVG, existing path migrated to WebP, or SVG monogram).
pub fn prepare_named_fallback_icon(
    name: &str,
    is_appimage: bool,
    slug: &str,
    icons_dir: &Path,
    existing_icon: Option<&Path>,
    custom_icon: Option<&Path>,
) -> Result<PathBuf, String> {
    fs::create_dir_all(icons_dir)
        .map_err(|e| format!("Failed creating icons dir {}: {e}", icons_dir.display()))?;

    if let Some(src) = custom_icon {
        if src.is_file() {
            return ensure_webp_icon(src, icons_dir, slug);
        }
    }

    if let Some(existing) = existing_icon {
        if existing.is_file() {
            let ext = existing
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let dest_webp = icons_dir.join(format!("sam-{slug}.webp"));
            if ext == "svg" || paths_match(existing, &dest_webp) {
                return Ok(existing.to_path_buf());
            }
            if matches!(
                ext.as_str(),
                "png" | "jpg" | "jpeg" | "ico" | "gif" | "webp"
            ) {
                if let Ok(converted) = ensure_webp_icon(existing, icons_dir, slug) {
                    return Ok(converted);
                }
            }
            return Ok(existing.to_path_buf());
        }
    }

    let svg = generate_fallback_svg_icon(name, is_appimage);
    let svg_path = icons_dir.join(format!("sam-{slug}.svg"));
    atomic_write(&svg_path, svg.as_bytes())?;
    Ok(svg_path)
}

/// Prepares an icon inside `icons_dir` (converts custom/existing raster icons to WebP, extracts `.DirIcon` from AppImage, or writes SVG).
pub fn prepare_launcher_icon(
    app: &ManagedApp,
    slug: &str,
    icons_dir: &Path,
    custom_icon: Option<&Path>,
) -> Result<PathBuf, String> {
    if custom_icon.is_some_and(Path::is_file) || app.icon_path.as_deref().is_some_and(Path::is_file)
    {
        return prepare_named_fallback_icon(
            &app.name,
            app.kind.is_appimage(),
            slug,
            icons_dir,
            app.icon_path.as_deref(),
            custom_icon,
        );
    }

    fs::create_dir_all(icons_dir)
        .map_err(|e| format!("Failed creating icons dir {}: {e}", icons_dir.display()))?;

    if let AppKind::AppImage { path, .. } = &app.kind {
        if let Some(extracted) = try_extract_appimage_icon(path, slug, icons_dir) {
            return Ok(extracted);
        }
    }

    prepare_named_fallback_icon(
        &app.name,
        app.kind.is_appimage(),
        slug,
        icons_dir,
        None,
        None,
    )
}

#[cfg(target_os = "linux")]
fn try_extract_appimage_icon(appimage: &Path, slug: &str, icons_dir: &Path) -> Option<PathBuf> {
    if !appimage.is_file() {
        return None;
    }
    let tmp_dir =
        std::env::temp_dir().join(format!("sam-icon-extract-{slug}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).ok()?;

    let mut cmd = Command::new(appimage);
    cmd.arg("--appimage-extract")
        .arg(".DirIcon")
        .current_dir(&tmp_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::process_manager::apply_clean_env_to_command(&mut cmd, true, &[]);
    let mut child = cmd.spawn().ok()?;

    let deadline = Instant::now() + Duration::from_secs(4);
    let exited_ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };

    let mut saved_path = None;
    if exited_ok {
        let dir_icon = tmp_dir.join("squashfs-root/.DirIcon");
        let resolved = fs::canonicalize(&dir_icon).unwrap_or(dir_icon);
        if resolved.is_file() {
            if let Ok(bytes) = fs::read(&resolved) {
                if let Ok(dest) = save_icon_bytes_as_webp(&bytes, icons_dir, slug) {
                    saved_path = Some(dest);
                } else {
                    let ext = detect_image_extension(&resolved).unwrap_or("png");
                    let dest = icons_dir.join(format!("sam-{slug}.{ext}"));
                    if fs::write(&dest, &bytes).is_ok() {
                        saved_path = Some(dest);
                    }
                }
            }
        }
    }

    let _ = fs::remove_dir_all(&tmp_dir);
    saved_path
}

#[cfg(not(target_os = "linux"))]
fn try_extract_appimage_icon(_appimage: &Path, _slug: &str, _icons_dir: &Path) -> Option<PathBuf> {
    None
}

/// Detects common raster and SVG icon formats from magic bytes.
#[allow(dead_code)]
fn detect_image_extension(path: &Path) -> Option<&'static str> {
    let bytes = fs::read(path).ok()?;
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"\xFF\xD8\xFF") {
        Some("jpg")
    } else if bytes.starts_with(b"\x00\x00\x01\x00") {
        Some("ico")
    } else if bytes.starts_with(b"GIF8") {
        Some("gif")
    } else if looks_like_svg_bytes(&bytes) {
        Some("svg")
    } else {
        None
    }
}

/// Creates or updates OS launcher artifacts (Linux `.desktop` + wrapper, Windows `.lnk` + `.cmd`/`.vbs`, or macOS `.app` bundle).
pub fn create_or_update_launcher(
    app: &mut ManagedApp,
    paths: &LauncherPaths,
    enriched_path: &str,
    categories: Vec<String>,
    terminal: bool,
    custom_icon: Option<&Path>,
) -> Result<LauncherInfo, String> {
    let slug = app.slug();
    let prev_desktop_file = app.launcher.as_ref().and_then(|l| l.desktop_file.clone());
    let prev_wrapper_script = app.launcher.as_ref().and_then(|l| l.wrapper_script.clone());
    let prev_windows_lnk = app.launcher.as_ref().and_then(|l| l.windows_lnk.clone());
    let prev_macos_bundle = app
        .launcher
        .as_ref()
        .and_then(|l| l.macos_app_bundle.clone());
    let _ = (
        &prev_desktop_file,
        &prev_wrapper_script,
        &prev_windows_lnk,
        &prev_macos_bundle,
    );

    #[cfg(target_os = "macos")]
    let icons_dir = &paths.macos_icons_dir;
    #[cfg(not(target_os = "macos"))]
    let icons_dir = &paths.linux_icons_dir;

    let icon_path = prepare_launcher_icon(app, &slug, icons_dir, custom_icon)?;
    app.icon_path = Some(icon_path.clone());

    let mut info = LauncherInfo {
        slug: slug.clone(),
        desktop_file: None,
        wrapper_script: None,
        windows_lnk: None,
        macos_app_bundle: None,
        icon_path: Some(icon_path.clone()),
        categories: categories.clone(),
        terminal,
        exists: false,
    };

    #[cfg(target_os = "windows")]
    {
        fs::create_dir_all(&paths.windows_wrappers_dir)
            .map_err(|e| format!("Failed creating wrapper dir: {e}"))?;
        let cmd_path = paths.windows_cmd_for_slug(&slug);
        let vbs_path = paths.windows_vbs_for_slug(&slug);
        let lnk_path = paths.windows_lnk_for_name(&app.name, &slug);

        let cmd_body = render_windows_cmd(app, enriched_path);
        atomic_write(&cmd_path, cmd_body.as_bytes())?;

        let win_icon_path = {
            let ext = icon_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "ico" {
                Some(icon_path.clone())
            } else if matches!(
                ext.as_str(),
                "svg" | "webp" | "png" | "jpg" | "jpeg" | "gif"
            ) {
                export_windows_ico_companion(&icon_path, icons_dir, &slug).ok()
            } else {
                None
            }
        };

        if terminal {
            create_windows_shortcut_file(
                &cmd_path,
                "",
                app.kind.working_dir().map(PathBuf::as_path),
                &app.description,
                win_icon_path.as_deref(),
                &lnk_path,
            )?;
        } else {
            let vbs_body = render_windows_vbs(&cmd_path);
            atomic_write(&vbs_path, vbs_body.as_bytes())?;
            let wscript = PathBuf::from(r"C:\Windows\System32\wscript.exe");
            let args = format!("//B //Nologo \"{}\"", vbs_path.to_string_lossy());
            create_windows_shortcut_file(
                &wscript,
                &args,
                app.kind.working_dir().map(PathBuf::as_path),
                &app.description,
                win_icon_path.as_deref(),
                &lnk_path,
            )?;
        }

        if let Some(old_lnk) = prev_windows_lnk {
            if old_lnk != lnk_path
                && old_lnk.parent() == Some(paths.windows_start_menu_dir.as_path())
                && old_lnk.is_file()
            {
                let _ = fs::remove_file(old_lnk);
            }
        }

        info.wrapper_script = Some(cmd_path);
        info.windows_lnk = Some(lnk_path);
        info.exists = true;
    }

    #[cfg(target_os = "macos")]
    {
        let bundle_dir = paths.macos_app_bundle_for_name(&app.name, &slug);
        let contents_dir = bundle_dir.join("Contents");
        let macos_dir = contents_dir.join("MacOS");
        let resources_dir = contents_dir.join("Resources");

        fs::create_dir_all(&macos_dir)
            .map_err(|e| format!("Failed creating macOS bundle {}: {e}", macos_dir.display()))?;
        fs::create_dir_all(&resources_dir).map_err(|e| {
            format!(
                "Failed creating macOS Resources {}: {e}",
                resources_dir.display()
            )
        })?;

        let exec_path = macos_dir.join("sam-launcher");
        let script =
            render_macos_launcher_script(app, &slug, enriched_path, &paths.pid_dir, terminal);
        atomic_write(&exec_path, script.as_bytes())?;
        make_executable(&exec_path)?;

        let has_icns = prepare_macos_bundle_icon(&icon_path, &slug, &resources_dir);
        let plist = render_macos_info_plist(app, &slug, has_icns);
        atomic_write(&contents_dir.join("Info.plist"), plist.as_bytes())?;

        if let Some(old_bundle) = prev_macos_bundle {
            if old_bundle != bundle_dir
                && old_bundle.parent() == Some(paths.macos_applications_dir.as_path())
                && old_bundle.is_dir()
            {
                let _ = fs::remove_dir_all(old_bundle);
            }
        }

        info.wrapper_script = Some(exec_path);
        info.macos_app_bundle = Some(bundle_dir);
        info.exists = true;
    }

    #[cfg(target_os = "linux")]
    {
        fs::create_dir_all(&paths.linux_bin_dir).map_err(|e| {
            format!(
                "Failed creating bin dir {}: {e}",
                paths.linux_bin_dir.display()
            )
        })?;
        fs::create_dir_all(&paths.linux_applications_dir).map_err(|e| {
            format!(
                "Failed creating applications dir {}: {e}",
                paths.linux_applications_dir.display()
            )
        })?;

        let wrapper_path = prev_wrapper_script
            .filter(|p| p.parent() == Some(paths.linux_bin_dir.as_path()) && p.is_file())
            .unwrap_or_else(|| paths.wrapper_path_for_slug(&slug));
        let desktop_path = prev_desktop_file
            .filter(|p| p.parent() == Some(paths.linux_applications_dir.as_path()) && p.is_file())
            .unwrap_or_else(|| paths.desktop_path_for_slug(&slug));

        let wrapper_script = render_linux_wrapper(app, &slug, enriched_path, &paths.pid_dir);
        atomic_write(&wrapper_path, wrapper_script.as_bytes())?;
        make_executable(&wrapper_path)?;

        let desktop_icon_path = resolve_linux_desktop_icon(app, &icon_path, icons_dir, &slug);
        let desktop_entry = render_desktop_entry(
            app,
            &wrapper_path,
            Some(&desktop_icon_path),
            &categories,
            terminal,
        );
        atomic_write(&desktop_path, desktop_entry.as_bytes())?;

        refresh_linux_desktop_database(&paths.linux_applications_dir);

        info.wrapper_script = Some(wrapper_path);
        info.desktop_file = Some(desktop_path);
        info.exists = true;
    }

    app.launcher = Some(info.clone());
    Ok(info)
}

#[cfg(target_os = "macos")]
pub(crate) fn prepare_macos_bundle_icon(
    icon_path: &Path,
    slug: &str,
    resources_dir: &Path,
) -> bool {
    let dest_icns = resources_dir.join("AppIcon.icns");
    if icon_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("icns"))
        && fs::copy(icon_path, &dest_icns).is_ok()
    {
        return true;
    }

    let tmp_dir = std::env::temp_dir().join(format!("sam-icns-{slug}-{}", std::process::id()));
    let iconset_dir = tmp_dir.join("AppIcon.iconset");
    let _ = fs::remove_dir_all(&tmp_dir);
    if fs::create_dir_all(&iconset_dir).is_err() {
        return false;
    }

    let base_png = tmp_dir.join("base.png");
    let icon_bytes = fs::read(icon_path).ok();
    let is_svg = icon_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
        || icon_bytes.as_deref().is_some_and(looks_like_svg_bytes);
    let has_base_png = if is_svg {
        if let Some(rgba) = icon_bytes
            .as_deref()
            .and_then(|bytes| rasterize_svg_to_rgba(bytes, 512).ok())
        {
            image::DynamicImage::ImageRgba8(rgba)
                .save(&base_png)
                .is_ok()
        } else {
            let (rgba, w, h) = crate::tray::generate_tray_icon_rgba();
            image::save_buffer(&base_png, &rgba, w, h, image::ColorType::Rgba8).is_ok()
        }
    } else if icon_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("png"))
    {
        fs::copy(icon_path, &base_png).is_ok()
    } else if let Ok(img) = image::open(icon_path) {
        img.save(&base_png).is_ok()
    } else {
        // Fallback crisp raster icon if decoding fails
        let (rgba, w, h) = crate::tray::generate_tray_icon_rgba();
        image::save_buffer(&base_png, &rgba, w, h, image::ColorType::Rgba8).is_ok()
    };

    let mut created = false;
    if has_base_png {
        for (size, name) in [
            (16, "icon_16x16.png"),
            (32, "icon_16x16@2x.png"),
            (32, "icon_32x32.png"),
            (64, "icon_32x32@2x.png"),
            (128, "icon_128x128.png"),
            (256, "icon_128x128@2x.png"),
            (256, "icon_256x256.png"),
            (512, "icon_256x256@2x.png"),
        ] {
            let _ = Command::new("sips")
                .args(["-z", &size.to_string(), &size.to_string()])
                .arg(&base_png)
                .arg("--out")
                .arg(iconset_dir.join(name))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        if Command::new("iconutil")
            .args(["-c", "icns"])
            .arg(&iconset_dir)
            .arg("-o")
            .arg(&dest_icns)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success() && dest_icns.is_file())
        {
            created = true;
        }
    }

    let _ = fs::remove_dir_all(&tmp_dir);
    created
}

#[cfg(unix)]
pub fn make_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(path)
        .map_err(|e| format!("Failed reading permissions for {}: {e}", path.display()))?
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms)
        .map_err(|e| format!("Failed setting chmod +x on {}: {e}", path.display()))
}

#[cfg(not(unix))]
pub fn make_executable(_path: &Path) -> Result<(), String> {
    Ok(())
}

/// Moves an AppImage file to an exact destination path (atomic rename with cross-device `.part` copy fallback) and ensures `+x`.
pub fn move_appimage_to_path(src: &Path, dest: &Path) -> Result<PathBuf, String> {
    if !src.is_file() {
        return Err(format!("AppImage file not found: {}", src.display()));
    }
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "Failed creating destination folder {}: {e}",
                    parent.display()
                )
            })?;
        }
    }

    if paths_match(src, dest) {
        make_executable(dest)?;
        return Ok(dest.to_path_buf());
    }

    if fs::rename(src, dest).is_err() {
        let part = crate::updater::append_path_suffix(dest, ".part");
        fs::copy(src, &part).map_err(|e| {
            let _ = fs::remove_file(&part);
            format!("Failed copying AppImage to {}: {e}", dest.display())
        })?;
        make_executable(&part)?;
        fs::rename(&part, dest).map_err(|e| {
            let _ = fs::remove_file(&part);
            format!("Failed moving AppImage into {}: {e}", dest.display())
        })?;
        fs::remove_file(src).map_err(|e| {
            format!(
                "Copied AppImage to {} but failed removing source {}: {e}",
                dest.display(),
                src.display()
            )
        })?;
    }

    make_executable(dest)?;
    Ok(dest.to_path_buf())
}

/// Moves an AppImage into `target_dir` using the canonical `<slug>.AppImage` filename derived from `display_name` (or `src` filename).
pub fn move_appimage_to_dir_named(
    src: &Path,
    target_dir: &Path,
    display_name: &str,
) -> Result<PathBuf, String> {
    if !src.is_file() {
        return Err(format!("AppImage file not found: {}", src.display()));
    }
    let fallback = src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("Invalid AppImage filename: {}", src.display()))?;
    fs::create_dir_all(target_dir).map_err(|e| {
        format!(
            "Failed creating destination folder {}: {e}",
            target_dir.display()
        )
    })?;

    let canonical_name = crate::scanner::canonical_appimage_filename(display_name, fallback);
    let mut dest = target_dir.join(&canonical_name);
    if dest.exists() && !paths_match(src, &dest) {
        let stem = canonical_name
            .strip_suffix(".AppImage")
            .unwrap_or(&canonical_name);
        for n in 2..=999 {
            let cand = target_dir.join(format!("{stem}-{n}.AppImage"));
            if !cand.exists() || paths_match(src, &cand) {
                dest = cand;
                break;
            }
        }
    }

    move_appimage_to_path(src, &dest)
}

/// Moves an AppImage file into `target_dir` under its canonical `<slug>.AppImage` filename and ensures `+x`.
pub fn move_appimage_to_dir(src: &Path, target_dir: &Path) -> Result<PathBuf, String> {
    move_appimage_to_dir_named(src, target_dir, "")
}

/// Renames a managed AppImage directly inside `managed_apps_dir` to its canonical `<slug>.AppImage` filename if needed.
/// Never touches files outside `managed_apps_dir` and never overwrites a different existing file.
pub fn rename_managed_appimage_if_needed(
    app: &mut ManagedApp,
    managed_apps_dir: &Path,
) -> Result<bool, String> {
    let AppKind::AppImage { path, .. } = &mut app.kind else {
        return Ok(false);
    };
    if !path.is_file() {
        return Ok(false);
    }
    let Some(parent) = path.parent() else {
        return Ok(false);
    };
    if !paths_match(parent, managed_apps_dir) {
        return Ok(false);
    }
    let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
        return Ok(false);
    };
    let canonical = crate::scanner::canonical_appimage_filename(&app.name, fname);
    if fname == canonical {
        return Ok(false);
    }
    let dest = managed_apps_dir.join(&canonical);
    if dest.exists() && !paths_match(path, &dest) {
        return Ok(false);
    }
    let moved = move_appimage_to_path(path, &dest)?;
    *path = moved;
    Ok(true)
}

#[cfg(target_os = "linux")]
pub(crate) fn refresh_linux_desktop_database(apps_dir: &Path) {
    let _ = Command::new("update-desktop-database")
        .arg(apps_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Removes all OS launcher files associated with `app` and clears `app.launcher`.
pub fn remove_launcher(app: &mut ManagedApp, paths: &LauncherPaths) -> Result<(), String> {
    let slug = app.slug();

    if let Some(info) = &app.launcher {
        for maybe_file in [
            info.desktop_file.as_ref(),
            info.wrapper_script.as_ref(),
            info.windows_lnk.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            if maybe_file.exists() {
                let _ = fs::remove_file(maybe_file);
            }
        }
        if let Some(bundle) = &info.macos_app_bundle {
            if bundle.is_dir() {
                let _ = fs::remove_dir_all(bundle);
            }
        }
        if let Some(icon) = &info.icon_path {
            if (icon.starts_with(&paths.linux_icons_dir)
                || icon.starts_with(&paths.macos_icons_dir))
                && icon.exists()
            {
                let _ = fs::remove_file(icon);
            }
        }
    }

    for icons_dir in [&paths.linux_icons_dir, &paths.macos_icons_dir] {
        for ext in ["webp", "png", "ico", "svg"] {
            let p = icons_dir.join(format!("sam-{slug}.{ext}"));
            if p.exists() {
                let _ = fs::remove_file(p);
            }
        }
    }

    for candidate in [
        paths.wrapper_path_for_slug(&slug),
        paths.desktop_path_for_slug(&slug),
        paths.windows_cmd_for_slug(&slug),
        paths.windows_vbs_for_slug(&slug),
        paths.windows_lnk_for_name(&app.name, &slug),
    ] {
        if candidate.exists() {
            let _ = fs::remove_file(candidate);
        }
    }

    let macos_bundle = paths.macos_app_bundle_for_name(&app.name, &slug);
    if macos_bundle.is_dir() {
        let _ = fs::remove_dir_all(macos_bundle);
    }

    #[cfg(target_os = "linux")]
    refresh_linux_desktop_database(&paths.linux_applications_dir);

    app.launcher = None;
    Ok(())
}

/// Target command extracted from an OS launcher (`.desktop` file and/or wrapper script).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedLauncherTarget {
    JsRunner {
        runner: JsRunnerKind,
        package: String,
        version_spec: VersionSpec,
        extra_args: Vec<String>,
    },
    AppImage {
        path: PathBuf,
        extra_args: Vec<String>,
    },
}

/// Metadata parsed from an existing Linux `.desktop` entry and optional POSIX wrapper script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedDesktopEntry {
    pub desktop_path: PathBuf,
    pub slug: String,
    pub name: String,
    pub comment: String,
    pub exec: String,
    pub icon_raw: Option<String>,
    pub resolved_icon: Option<PathBuf>,
    pub categories: Vec<String>,
    pub terminal: bool,
    pub working_dir: Option<PathBuf>,
    pub wrapper_script: Option<PathBuf>,
    pub exec_binary_name: Option<String>,
    pub target: Option<ParsedLauncherTarget>,
}

fn posix_home_dir() -> Option<PathBuf> {
    UserDirs::new()
        .map(|u| u.home_dir().to_path_buf())
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
}

fn expand_posix_home(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(home) = posix_home_dir() {
        if trimmed == "~" {
            return home;
        }
        if let Some(rest) = trimmed.strip_prefix("~/") {
            return home.join(rest);
        }
        if let Some(rest) = trimmed
            .strip_prefix("$HOME/")
            .or_else(|| trimmed.strip_prefix("${HOME}/"))
        {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

fn resolve_desktop_icon(icon_raw: &str, paths: &LauncherPaths) -> Option<PathBuf> {
    let trimmed = icon_raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let expanded = expand_posix_home(trimmed);
    if expanded.is_file() {
        return Some(expanded);
    }

    if trimmed.contains('/') || trimmed.contains('\\') {
        return None;
    }

    let mut dirs = vec![paths.linux_icons_dir.clone()];
    if let Some(icons_root) = paths.linux_icons_dir.parent() {
        dirs.push(icons_root.to_path_buf());
        let hicolor = icons_root.join("hicolor");
        for size_dir in [
            "512x512", "256x256", "128x128", "64x64", "48x48", "scalable",
        ] {
            dirs.push(hicolor.join(size_dir).join("apps"));
        }
        if let Some(share_dir) = icons_root.parent() {
            dirs.push(share_dir.join("pixmaps"));
        }
    }

    for dir in dirs {
        let exact = dir.join(trimmed);
        if exact.is_file() {
            return Some(exact);
        }
        for ext in ["png", "svg", "webp", "ico", "jpg", "jpeg"] {
            let candidate = dir.join(format!("{trimmed}.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

fn is_freedesktop_field_code(tok: &str) -> bool {
    matches!(
        tok,
        "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%i" | "%c" | "%k" | "%v" | "%m"
    )
}

fn split_exec_tokens(exec: &str) -> Vec<String> {
    let raw =
        shlex::split(exec).unwrap_or_else(|| exec.split_whitespace().map(String::from).collect());
    raw.into_iter()
        .filter(|tok| !is_freedesktop_field_code(tok) && tok != "$@" && tok != "$*")
        .collect()
}

fn strip_env_prefix(tokens: &[String]) -> &[String] {
    if tokens.is_empty() {
        return tokens;
    }
    let first_name = Path::new(&tokens[0])
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    if first_name != "env" {
        return tokens;
    }

    let mut i = 1;
    while i < tokens.len() {
        let tok = &tokens[i];
        if tok == "--" {
            i += 1;
            break;
        }
        if matches!(tok.as_str(), "-u" | "-C" | "--chdir" | "--unset") {
            i += 2;
            continue;
        }
        if tok.starts_with('-') {
            i += 1;
            continue;
        }
        if tok.contains('=') && !tok.starts_with('/') && !tok.starts_with("./") {
            i += 1;
            continue;
        }
        break;
    }
    &tokens[i..]
}

fn unwrap_shell_dash_c(tokens: &[String]) -> Option<Vec<String>> {
    let tokens = strip_env_prefix(tokens);
    if tokens.len() < 3 {
        return None;
    }
    let cmd_name = Path::new(&tokens[0])
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    if !matches!(cmd_name, "sh" | "bash" | "zsh" | "dash") {
        return None;
    }
    let flag = tokens[1].as_str();
    if matches!(flag, "-c" | "-lc" | "-ic" | "-cl") {
        let mut inner = shlex::split(&tokens[2])
            .unwrap_or_else(|| tokens[2].split_whitespace().map(String::from).collect());
        inner.retain(|t| t != "$@" && t != "$*");
        return Some(inner);
    }
    None
}

fn parse_package_and_version(raw_pkg: &str) -> (String, VersionSpec) {
    let trimmed = raw_pkg.trim();
    let base = strip_explicit_version(trimmed).to_string();
    if base.len() < trimmed.len() {
        let suffix = trimmed[base.len()..].trim_start_matches('@');
        if suffix.eq_ignore_ascii_case("latest") {
            (base, VersionSpec::Latest)
        } else if !suffix.is_empty() {
            (base, VersionSpec::Pinned(suffix.to_string()))
        } else {
            (base, VersionSpec::Default)
        }
    } else {
        (trimmed.to_string(), VersionSpec::Default)
    }
}

fn parse_js_runner_tokens(tokens: &[String]) -> Option<ParsedLauncherTarget> {
    let clean = strip_env_prefix(tokens);
    let first = clean.first()?;
    let cmd_base = Path::new(first)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(first.as_str())
        .to_ascii_lowercase();
    let cmd_norm = cmd_base
        .strip_suffix(".cmd")
        .or_else(|| cmd_base.strip_suffix(".exe"))
        .or_else(|| cmd_base.strip_suffix(".bat"))
        .unwrap_or(cmd_base.as_str());

    let runner = match cmd_norm {
        "npx" => JsRunnerKind::Npx,
        "bunx" => JsRunnerKind::Bunx,
        "pnpx" => JsRunnerKind::Pnpx,
        _ => return None,
    };

    let mut explicit_pkg: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut after_double_dash = false;
    let mut i = 1usize;

    while i < clean.len() {
        let tok = &clean[i];
        if after_double_dash {
            positional.push(tok.clone());
            i += 1;
            continue;
        }
        if tok == "--" {
            after_double_dash = true;
            i += 1;
            continue;
        }

        let before_pkg = explicit_pkg.is_none() && positional.is_empty();
        if before_pkg {
            if matches!(tok.as_str(), "-h" | "--help" | "-v" | "--version") {
                return None;
            }
            if let Some(pkg) = tok
                .strip_prefix("--package=")
                .or_else(|| tok.strip_prefix("-p="))
            {
                if !pkg.is_empty() {
                    explicit_pkg = Some(pkg.to_string());
                }
                i += 1;
                continue;
            }
            if matches!(tok.as_str(), "-p" | "--package") {
                if let Some(pkg) = clean.get(i + 1) {
                    explicit_pkg = Some(pkg.clone());
                    i += 2;
                    continue;
                }
                return None;
            }
            if matches!(
                tok.as_str(),
                "--cache" | "--userconfig" | "--prefix" | "--registry" | "-C" | "--dir"
            ) {
                i += 2;
                continue;
            }
            if tok.starts_with("--cache=")
                || tok.starts_with("--userconfig=")
                || tok.starts_with("--prefix=")
                || tok.starts_with("--registry=")
                || tok.starts_with("--dir=")
            {
                i += 1;
                continue;
            }
            if matches!(
                tok.as_str(),
                "-y" | "--yes"
                    | "-q"
                    | "--quiet"
                    | "--no"
                    | "--no-install"
                    | "--prefer-online"
                    | "--prefer-offline"
                    | "--ignore-existing"
                    | "--bun"
                    | "-b"
                    | "--silent"
                    | "-s"
                    | "--offline"
            ) {
                i += 1;
                continue;
            }
            if tok.starts_with('-') {
                i += 1;
                continue;
            }
        }

        positional.push(tok.clone());
        i += 1;
    }

    let (raw_pkg, extra_args) = if let Some(pkg) = explicit_pkg {
        (pkg, positional)
    } else {
        let mut it = positional.into_iter();
        let pkg = it.next()?;
        (pkg, it.collect())
    };

    if raw_pkg.trim().is_empty() || raw_pkg.starts_with('-') {
        return None;
    }

    let (package, version_spec) = parse_package_and_version(&raw_pkg);
    Some(ParsedLauncherTarget::JsRunner {
        runner,
        package,
        version_spec,
        extra_args,
    })
}

fn parse_appimage_tokens(tokens: &[String]) -> Option<ParsedLauncherTarget> {
    let clean = strip_env_prefix(tokens);
    let first = clean.first()?;
    let path = expand_posix_home(first);
    let is_appimage = path
        .to_string_lossy()
        .to_ascii_lowercase()
        .ends_with(".appimage");
    if !is_appimage {
        return None;
    }
    Some(ParsedLauncherTarget::AppImage {
        path,
        extra_args: clean[1..].to_vec(),
    })
}

fn parse_direct_target(tokens: &[String]) -> Option<ParsedLauncherTarget> {
    if let Some(target) = parse_js_runner_tokens(tokens).or_else(|| parse_appimage_tokens(tokens)) {
        return Some(target);
    }
    if let Some(shell_tokens) = unwrap_shell_dash_c(tokens) {
        let trimmed: Vec<String> = match shell_tokens.first().map(String::as_str) {
            Some("exec") => shell_tokens[1..].to_vec(),
            _ => shell_tokens,
        };
        return parse_js_runner_tokens(&trimmed).or_else(|| parse_appimage_tokens(&trimmed));
    }
    None
}

fn split_shell_statements(script: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let chars: Vec<char> = script.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if escaped {
            current.push(ch);
            escaped = false;
            i += 1;
            continue;
        }
        if ch == '\\' && !in_single {
            current.push(ch);
            escaped = true;
            i += 1;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            current.push(ch);
            i += 1;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            current.push(ch);
            i += 1;
            continue;
        }

        if !in_single && !in_double {
            if ch == '\n' || ch == ';' {
                let s = current.trim().to_string();
                if !s.is_empty() {
                    statements.push(s);
                }
                current.clear();
                i += 1;
                continue;
            }
            if ch == '&' && chars.get(i + 1) == Some(&'&') {
                let s = current.trim().to_string();
                if !s.is_empty() {
                    statements.push(s);
                }
                current.clear();
                i += 2;
                continue;
            }
        }

        current.push(ch);
        i += 1;
    }

    let tail = current.trim().to_string();
    if !tail.is_empty() {
        statements.push(tail);
    }
    statements
}

fn parse_wrapper_script_target(
    content: &str,
    desktop_extra_args: &[String],
    working_dir: &mut Option<PathBuf>,
) -> Option<ParsedLauncherTarget> {
    for stmt in split_shell_statements(content) {
        let trimmed = stmt.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut tokens = shlex::split(trimmed)
            .unwrap_or_else(|| trimmed.split_whitespace().map(String::from).collect());
        tokens.retain(|t| t != "$@" && t != "$*");
        if tokens.is_empty() {
            continue;
        }

        if tokens[0] == "cd" {
            if working_dir.is_none() {
                if let Some(dir) = tokens.get(1) {
                    if dir != "||" && !dir.starts_with('-') {
                        *working_dir = Some(expand_posix_home(dir));
                    }
                }
            }
            continue;
        }

        if matches!(
            tokens[0].as_str(),
            "set" | "export" | "mkdir" | "echo" | "true" | ":" | "umask" | "source" | "." | "unset"
        ) {
            continue;
        }

        let mut cmd_tokens = if tokens[0] == "exec" {
            tokens[1..].to_vec()
        } else {
            tokens
        };
        if cmd_tokens.is_empty() {
            continue;
        }
        if !desktop_extra_args.is_empty() {
            cmd_tokens.extend(desktop_extra_args.iter().cloned());
        }
        if let Some(target) = parse_direct_target(&cmd_tokens) {
            return Some(target);
        }
    }
    None
}

/// Parses the contents of a `.desktop` file and inspects any referenced local wrapper script.
pub fn parse_desktop_entry_text(
    desktop_path: &Path,
    content: &str,
    paths: &LauncherPaths,
) -> Option<ParsedDesktopEntry> {
    let mut in_main = false;
    let mut entry_type: Option<String> = None;
    let mut no_display = false;
    let mut hidden = false;
    let mut name: Option<String> = None;
    let mut comment = String::new();
    let mut exec: Option<String> = None;
    let mut icon_raw: Option<String> = None;
    let mut terminal = false;
    let mut categories: Vec<String> = Vec::new();
    let mut working_dir: Option<PathBuf> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if key.contains('[') {
            continue;
        }
        match key {
            "Type" => entry_type = Some(val.to_string()),
            "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
            "Name" => {
                if !val.is_empty() {
                    name = Some(val.to_string());
                }
            }
            "Comment" => comment = val.to_string(),
            "Exec" => {
                if !val.is_empty() {
                    exec = Some(val.to_string());
                }
            }
            "Icon" => {
                if !val.is_empty() {
                    icon_raw = Some(val.to_string());
                }
            }
            "Terminal" => terminal = val.eq_ignore_ascii_case("true"),
            "Categories" => {
                categories = val
                    .split(';')
                    .map(|c| c.trim().to_string())
                    .filter(|c| !c.is_empty())
                    .collect();
            }
            "Path" if !val.is_empty() => {
                working_dir = Some(expand_posix_home(val));
            }
            _ => {}
        }
    }

    if !entry_type
        .as_deref()
        .is_some_and(|t| t.eq_ignore_ascii_case("Application"))
    {
        return None;
    }
    if no_display || hidden {
        return None;
    }

    let name = name?;
    let exec = exec?;

    if categories.is_empty() {
        categories.push("Utility".to_string());
    }

    let raw_stem = desktop_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&name);
    let slug_base = raw_stem.strip_prefix("sam-").unwrap_or(raw_stem);
    let slug = {
        let s = slugify(slug_base);
        if s.is_empty() {
            slugify(&name)
        } else {
            s
        }
    };

    let resolved_icon = icon_raw
        .as_deref()
        .and_then(|raw| resolve_desktop_icon(raw, paths));

    let exec_tokens = split_exec_tokens(&exec);
    let cmd_tokens = strip_env_prefix(&exec_tokens);
    let exec_binary_name = cmd_tokens.first().and_then(|first| {
        let p = expand_posix_home(first);
        p.file_name()
            .and_then(|n| n.to_str())
            .map(ToString::to_string)
    });

    let mut wrapper_script: Option<PathBuf> = None;
    let mut target = parse_direct_target(&exec_tokens);

    if target.is_none() {
        if let Some(first_cmd) = cmd_tokens.first() {
            let candidate = if first_cmd.contains('/')
                || first_cmd.contains('\\')
                || first_cmd.starts_with('~')
                || first_cmd.starts_with("$HOME")
            {
                expand_posix_home(first_cmd)
            } else {
                paths.linux_bin_dir.join(first_cmd)
            };
            if candidate.is_file() && fs::metadata(&candidate).is_ok_and(|m| m.len() <= 65_536) {
                if let Ok(script_text) = fs::read_to_string(&candidate) {
                    if script_text.starts_with("#!") {
                        wrapper_script = Some(candidate);
                        let desktop_extra_args = if cmd_tokens.len() > 1 {
                            &cmd_tokens[1..]
                        } else {
                            &[]
                        };
                        target = parse_wrapper_script_target(
                            &script_text,
                            desktop_extra_args,
                            &mut working_dir,
                        );
                    }
                }
            }
        }
    }

    Some(ParsedDesktopEntry {
        desktop_path: desktop_path.to_path_buf(),
        slug,
        name,
        comment,
        exec,
        icon_raw,
        resolved_icon,
        categories,
        terminal,
        working_dir,
        wrapper_script,
        exec_binary_name,
        target,
    })
}

/// Reads and parses a `.desktop` file from disk.
pub fn parse_desktop_entry_file(
    desktop_path: &Path,
    paths: &LauncherPaths,
) -> Option<ParsedDesktopEntry> {
    if !desktop_path.is_file() {
        return None;
    }
    let content = fs::read_to_string(desktop_path).ok()?;
    parse_desktop_entry_text(desktop_path, &content, paths)
}

/// Scans `paths.linux_applications_dir` for valid `Type=Application` `.desktop` launchers.
pub fn scan_existing_linux_launchers(paths: &LauncherPaths) -> Vec<ParsedDesktopEntry> {
    let Ok(read_dir) = fs::read_dir(&paths.linux_applications_dir) else {
        return Vec::new();
    };
    let mut desktop_files: Vec<PathBuf> = read_dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("desktop"))
        })
        .collect();
    desktop_files.sort();

    desktop_files
        .into_iter()
        .filter_map(|p| parse_desktop_entry_file(&p, paths))
        .collect()
}

/// Builds a `LauncherInfo` record from a parsed Linux `.desktop` entry.
pub fn launcher_info_from_desktop_entry(entry: &ParsedDesktopEntry) -> LauncherInfo {
    LauncherInfo {
        slug: entry.slug.clone(),
        desktop_file: Some(entry.desktop_path.clone()),
        wrapper_script: entry.wrapper_script.clone(),
        windows_lnk: None,
        macos_app_bundle: None,
        icon_path: entry.resolved_icon.clone(),
        categories: entry.categories.clone(),
        terminal: entry.terminal,
        exists: true,
    }
}

/// Discovers runnable JS Runner and AppImage apps from pre-existing Linux `.desktop` launchers.
pub fn discover_apps_from_linux_launchers(paths: &LauncherPaths) -> Vec<ManagedApp> {
    let entries = scan_existing_linux_launchers(paths);
    let mut apps: Vec<ManagedApp> = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    for entry in entries {
        let Some(target) = entry.target.clone() else {
            continue;
        };
        let launcher_info = launcher_info_from_desktop_entry(&entry);

        let app = match target {
            ParsedLauncherTarget::JsRunner {
                runner,
                package,
                version_spec,
                extra_args,
            } => {
                let base_pkg = strip_explicit_version(package.trim()).to_string();
                let id = format!("js:{}:{base_pkg}", runner.executable_name());
                let binary_name =
                    Some(base_pkg.rsplit('/').next().unwrap_or(&base_pkg).to_string());
                ManagedApp {
                    id,
                    name: entry.name.clone(),
                    description: entry.comment.clone(),
                    kind: AppKind::JsRunner {
                        runner,
                        package: base_pkg,
                        version_spec,
                        extra_args,
                        binary_name,
                        working_dir: entry.working_dir.clone(),
                    },
                    launcher: Some(launcher_info),
                    icon_path: entry.resolved_icon.clone(),
                    update: UpdateConfig::default(),
                    discovered_source: DiscoverySource::SystemLauncher,
                    favorite: false,
                    custom_port: None,
                    custom_url: None,
                    notes: String::new(),
                    clean_library_env: None,
                    custom_env_vars: Vec::new(),
                    linux_png_icon_fallback: false,
                }
            }
            ParsedLauncherTarget::AppImage { path, extra_args } => {
                let fname = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("AppImage");
                let id = format!("appimage:{}", slugify(fname));
                let description = if entry.comment.is_empty() {
                    format!("AppImage ({})", path.display())
                } else {
                    entry.comment.clone()
                };
                ManagedApp {
                    id,
                    name: entry.name.clone(),
                    description,
                    kind: AppKind::AppImage {
                        path,
                        extra_args,
                        working_dir: entry.working_dir.clone(),
                    },
                    launcher: Some(launcher_info),
                    icon_path: entry.resolved_icon.clone(),
                    update: UpdateConfig::default(),
                    discovered_source: DiscoverySource::SystemLauncher,
                    favorite: false,
                    custom_port: None,
                    custom_url: None,
                    notes: String::new(),
                    clean_library_env: None,
                    custom_env_vars: Vec::new(),
                    linux_png_icon_fallback: false,
                }
            }
        };

        if seen_ids.insert(app.id.clone()) {
            apps.push(app);
        }
    }

    apps
}

fn paths_match(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

/// Finds the best matching Linux `.desktop` launcher entry for `app` using exact path, `sam-*`, semantic target, or name/slug fallback.
pub fn match_existing_desktop_entry<'a>(
    app: &ManagedApp,
    entries: &'a [ParsedDesktopEntry],
    paths: &LauncherPaths,
) -> Option<&'a ParsedDesktopEntry> {
    if entries.is_empty() {
        return None;
    }

    // 1. Existing recorded desktop_file path
    if let Some(df) = app.launcher.as_ref().and_then(|l| l.desktop_file.as_ref()) {
        if let Some(found) = entries.iter().find(|e| paths_match(&e.desktop_path, df)) {
            return Some(found);
        }
    }

    // 2. Standard sam-<slug>.desktop path
    let slug = app.slug();
    let standard = paths.desktop_path_for_slug(&slug);
    if let Some(found) = entries
        .iter()
        .find(|e| paths_match(&e.desktop_path, &standard))
    {
        return Some(found);
    }

    // 3. Semantic match by parsed launcher target (package or AppImage path)
    match &app.kind {
        AppKind::JsRunner {
            runner,
            package,
            binary_name,
            ..
        } => {
            let app_pkg = strip_explicit_version(package.trim()).to_ascii_lowercase();
            // Prefer exact runner + package match
            if let Some(found) = entries.iter().find(|e| {
                matches!(
                    &e.target,
                    Some(ParsedLauncherTarget::JsRunner {
                        runner: r,
                        package: p,
                        ..
                    }) if r == runner && strip_explicit_version(p.trim()).eq_ignore_ascii_case(&app_pkg)
                )
            }) {
                return Some(found);
            }
            // Fall back to any JS runner executing the same package
            if let Some(found) = entries.iter().find(|e| {
                matches!(
                    &e.target,
                    Some(ParsedLauncherTarget::JsRunner { package: p, .. })
                        if strip_explicit_version(p.trim()).eq_ignore_ascii_case(&app_pkg)
                )
            }) {
                return Some(found);
            }
            // Match by binary name when name or slug relates to the desktop entry
            if let Some(bin) = binary_name.as_deref().filter(|b| !b.is_empty()) {
                let bin_lower = bin.to_ascii_lowercase();
                let name_trimmed = app.name.trim();
                if let Some(found) = entries.iter().find(|e| {
                    e.exec_binary_name
                        .as_deref()
                        .is_some_and(|eb| eb.eq_ignore_ascii_case(bin))
                        && (e.slug.eq_ignore_ascii_case(&slug)
                            || e.name.trim().eq_ignore_ascii_case(name_trimmed)
                            || e.slug.to_ascii_lowercase().contains(&bin_lower))
                }) {
                    return Some(found);
                }
            }
        }
        AppKind::AppImage { path, .. } => {
            let app_fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if let Some(found) = entries.iter().find(|e| match &e.target {
                Some(ParsedLauncherTarget::AppImage { path: ep, .. }) => {
                    paths_match(ep, path)
                        || (!app_fname.is_empty()
                            && ep
                                .file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|f| f.eq_ignore_ascii_case(app_fname)))
                }
                _ => false,
            }) {
                return Some(found);
            }
        }
        AppKind::PipApp { executable, .. } => {
            let exe_base = executable
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            let name_trimmed = app.name.trim();
            if !exe_base.is_empty() {
                if let Some(found) = entries.iter().find(|e| {
                    e.exec_binary_name
                        .as_deref()
                        .is_some_and(|eb| eb.eq_ignore_ascii_case(exe_base))
                        && (e.slug.eq_ignore_ascii_case(&slug)
                            || e.name.trim().eq_ignore_ascii_case(name_trimmed))
                }) {
                    return Some(found);
                }
            }
        }
        AppKind::CliCommand { command, .. } => {
            let cmd_base = Path::new(command.trim())
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(command.trim());
            let name_trimmed = app.name.trim();
            if !cmd_base.is_empty() {
                if let Some(found) = entries.iter().find(|e| {
                    e.exec_binary_name
                        .as_deref()
                        .is_some_and(|eb| eb.eq_ignore_ascii_case(cmd_base))
                        && (e.slug.eq_ignore_ascii_case(&slug)
                            || e.name.trim().eq_ignore_ascii_case(name_trimmed))
                }) {
                    return Some(found);
                }
            }
        }
    }

    // 4. Fallback slug / exact Name match ONLY when entry does not target another known app
    let app_name_trimmed = app.name.trim();
    entries.iter().find(|e| {
        e.target.is_none()
            && (e.slug.eq_ignore_ascii_case(&slug)
                || e.name.trim().eq_ignore_ascii_case(app_name_trimmed))
    })
}

/// Checks the filesystem to see whether an app already has a launcher installed.
pub fn detect_existing_launcher(app: &ManagedApp, paths: &LauncherPaths) -> Option<LauncherInfo> {
    #[cfg(not(target_os = "linux"))]
    let slug = app.slug();

    #[cfg(target_os = "windows")]
    {
        let primary_lnk = app
            .launcher
            .as_ref()
            .and_then(|l| l.windows_lnk.clone())
            .unwrap_or_else(|| paths.windows_lnk_for_name(&app.name, &slug));
        let lnk = [
            primary_lnk,
            paths.windows_start_menu_dir.join(format!("{slug}.lnk")),
            paths.windows_start_menu_dir.join(format!("sam-{slug}.lnk")),
        ]
        .into_iter()
        .find(|p| p.is_file());
        let cmd = app
            .launcher
            .as_ref()
            .and_then(|l| l.wrapper_script.clone())
            .unwrap_or_else(|| paths.windows_cmd_for_slug(&slug));
        if let Some(lnk) = lnk {
            return Some(LauncherInfo {
                slug,
                desktop_file: None,
                wrapper_script: cmd.is_file().then_some(cmd),
                windows_lnk: Some(lnk),
                macos_app_bundle: None,
                icon_path: app.icon_path.clone(),
                categories: app
                    .launcher
                    .as_ref()
                    .map(|l| l.categories.clone())
                    .unwrap_or_else(|| vec!["Utility".to_string()]),
                terminal: app.launcher.as_ref().is_some_and(|l| l.terminal),
                exists: true,
            });
        }
        None
    }

    #[cfg(target_os = "macos")]
    {
        let bundle = app
            .launcher
            .as_ref()
            .and_then(|l| l.macos_app_bundle.clone())
            .unwrap_or_else(|| paths.macos_app_bundle_for_name(&app.name, &slug));
        let sam_exec = bundle.join("Contents/MacOS/sam-launcher");
        let exec_path = if sam_exec.is_file() {
            Some(sam_exec)
        } else if bundle.join("Contents/Info.plist").is_file() {
            fs::read_dir(bundle.join("Contents/MacOS"))
                .ok()
                .and_then(|rd| rd.flatten().map(|e| e.path()).find(|p| p.is_file()))
        } else {
            None
        };
        if let Some(exec_path) = exec_path {
            return Some(LauncherInfo {
                slug,
                desktop_file: None,
                wrapper_script: Some(exec_path),
                windows_lnk: None,
                macos_app_bundle: Some(bundle),
                icon_path: app.icon_path.clone(),
                categories: app
                    .launcher
                    .as_ref()
                    .map(|l| l.categories.clone())
                    .unwrap_or_else(|| vec!["Utility".to_string()]),
                terminal: app.launcher.as_ref().is_some_and(|l| l.terminal),
                exists: true,
            });
        }
        None
    }

    #[cfg(target_os = "linux")]
    {
        let entries = scan_existing_linux_launchers(paths);
        if let Some(matched) = match_existing_desktop_entry(app, &entries, paths) {
            return Some(launcher_info_from_desktop_entry(matched));
        }

        if let Some(explicit_desktop) = app.launcher.as_ref().and_then(|l| l.desktop_file.as_ref())
        {
            if let Some(parsed) = parse_desktop_entry_file(explicit_desktop, paths) {
                return Some(launcher_info_from_desktop_entry(&parsed));
            }
        }
        None
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        let _ = (slug, paths);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn sample_js_app() -> ManagedApp {
        ManagedApp {
            id: "js:npx:@mcp/inspector".to_string(),
            name: "MCP Inspector".to_string(),
            description: "Visual MCP debugger".to_string(),
            kind: AppKind::JsRunner {
                runner: JsRunnerKind::Npx,
                package: "@mcp/inspector".to_string(),
                version_spec: VersionSpec::Latest,
                extra_args: vec!["--port".to_string(), "6274".to_string()],
                binary_name: None,
                working_dir: Some(PathBuf::from("/tmp/my workspace")),
            },
            launcher: None,
            icon_path: None,
            update: UpdateConfig::default(),
            discovered_source: DiscoverySource::Manual,
            favorite: false,
            custom_port: None,
            custom_url: None,
            notes: String::new(),
            clean_library_env: None,
            custom_env_vars: Vec::new(),
            linux_png_icon_fallback: false,
        }
    }

    #[test]
    fn renders_linux_wrapper_and_desktop_entry() {
        let app = sample_js_app();
        let wrapper = render_linux_wrapper(
            &app,
            "mcp-inspector",
            "/opt/nvm/current/bin:/usr/bin",
            Path::new("/run/user/1000/sam"),
        );
        let expected_pid = posix_shell_quote(
            &Path::new("/run/user/1000/sam")
                .join("mcp-inspector.pid")
                .to_string_lossy(),
        );
        assert!(wrapper.starts_with("#!/bin/sh\n"));
        assert!(wrapper.contains(&format!("echo $$ > {expected_pid}")));
        assert!(wrapper.contains("cd '/tmp/my workspace' || exit 1"));
        assert!(wrapper.contains("exec npx --yes @mcp/inspector@latest --port 6274 \"$@\""));

        let desktop = render_desktop_entry(
            &app,
            Path::new("/home/u/.local/bin/sam-mcp-inspector"),
            Some(Path::new(
                "/home/u/.local/share/icons/sam-mcp-inspector.svg",
            )),
            &["Development".to_string(), "Utility".to_string()],
            false,
        );
        assert!(desktop.contains("[Desktop Entry]"));
        assert!(desktop.contains("Name=MCP Inspector"));
        assert!(desktop.contains("Terminal=false"));
        assert!(desktop.contains("Categories=Development;Utility;"));
        assert!(desktop.contains("X-SimpleAppManager-Id=js:npx:@mcp/inspector"));
    }

    #[test]
    fn renders_windows_silent_wrappers_and_creates_lnk() {
        let app = sample_js_app();
        let cmd = render_windows_cmd(&app, r"C:\Program Files\nodejs");
        assert!(cmd.contains("@echo off"));
        assert!(cmd.contains("npx --yes @mcp/inspector@latest --port 6274"));

        let vbs = render_windows_vbs(Path::new(r"C:\Users\u\AppData\Local\sam.cmd"));
        assert!(vbs.contains("WScript.Shell"));
        assert!(vbs.contains("0, False"));

        #[cfg(target_os = "windows")]
        {
            let dir = TempDir::new().unwrap();
            let dummy_target = dir.path().join("target.exe");
            fs::write(&dummy_target, b"MZ").unwrap();
            let lnk_path = dir.path().join("MCP Inspector.lnk");

            create_windows_shortcut_file(
                &dummy_target,
                "//B //Nologo test.vbs",
                Some(dir.path()),
                "Visual MCP debugger",
                None,
                &lnk_path,
            )
            .unwrap();
            assert!(lnk_path.is_file());
            assert!(fs::metadata(&lnk_path).unwrap().len() > 50);
        }
    }

    #[test]
    fn renders_macos_info_plist_and_launcher_script() {
        let mut app = sample_js_app();
        app.name = "My <App> & Tool".to_string();

        let plist = render_macos_info_plist(&app, "my-app-tool", true);
        assert!(plist.contains("<string>My &lt;App&gt; &amp; Tool</string>"));
        assert!(plist.contains("<string>it.rubensrainelli.simple-app-manager.my-app-tool</string>"));
        assert!(plist.contains("<string>sam-launcher</string>"));
        assert!(plist.contains("<string>AppIcon</string>"));

        let plist_no_icon = render_macos_info_plist(&app, "my-app-tool", false);
        assert!(!plist_no_icon.contains("CFBundleIconFile"));

        let silent_script = render_macos_launcher_script(
            &app,
            "my-app-tool",
            "/opt/homebrew/bin:/usr/bin",
            Path::new("/tmp/sam-pids"),
            false,
        );
        assert!(silent_script.contains("exec npx --yes @mcp/inspector@latest --port 6274 \"$@\""));

        let terminal_script = render_macos_launcher_script(
            &app,
            "my-app-tool",
            "/opt/homebrew/bin:/usr/bin",
            Path::new("/tmp/sam-pids"),
            true,
        );
        assert!(terminal_script.contains("/usr/bin/osascript"));
        assert!(terminal_script.contains("tell application \"Terminal\""));
    }

    #[test]
    fn parses_manual_deepseek_harness_desktop_and_wrapper() {
        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        let apps_dir = dir.path().join("applications");
        let icons_dir = dir.path().join("icons/simple-app-manager");
        fs::create_dir_all(&bin_dir).unwrap();
        fs::create_dir_all(&apps_dir).unwrap();
        fs::create_dir_all(dir.path().join("icons")).unwrap();

        let wrapper_path = bin_dir.join("deepseek-harness");
        fs::write(
            &wrapper_path,
            "#!/usr/bin/env bash\nexec npx -y @deepseek-ai/dsh web\n",
        )
        .unwrap();

        let icon_path = dir.path().join("icons/deepseek-harness.png");
        fs::write(&icon_path, b"\x89PNG\r\n\x1a\nfake").unwrap();

        let desktop_path = apps_dir.join("deepseek-harness.desktop");
        let wrapper_fwd = wrapper_path.to_string_lossy().replace('\\', "/");
        let icon_fwd = icon_path.to_string_lossy().replace('\\', "/");
        let desktop_body = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=DeepSeek Harness\n\
             Comment=Avvia DeepSeek Harness tramite npx\n\
             Exec={wrapper_fwd}\n\
             Icon={icon_fwd}\n\
             Terminal=false\n\
             Categories=Development;Utility;\n"
        );
        fs::write(&desktop_path, desktop_body).unwrap();

        let paths = LauncherPaths::with_dirs(
            bin_dir,
            apps_dir,
            icons_dir,
            dir.path().join("win_start"),
            dir.path().join("win_wrap"),
            dir.path().join("mac_apps"),
            dir.path().join("mac_icons"),
            dir.path().join("pids"),
        );

        let entries = scan_existing_linux_launchers(&paths);
        assert_eq!(entries.len(), 1);
        let parsed = &entries[0];
        assert_eq!(parsed.name, "DeepSeek Harness");
        assert_eq!(parsed.comment, "Avvia DeepSeek Harness tramite npx");
        assert_eq!(parsed.slug, "deepseek-harness");
        assert!(!parsed.terminal);
        assert_eq!(
            parsed.categories,
            vec!["Development".to_string(), "Utility".to_string()]
        );
        assert_eq!(parsed.resolved_icon.as_deref(), Some(icon_path.as_path()));
        assert_eq!(
            parsed.wrapper_script.as_deref(),
            Some(wrapper_path.as_path())
        );
        assert_eq!(
            parsed.target,
            Some(ParsedLauncherTarget::JsRunner {
                runner: JsRunnerKind::Npx,
                package: "@deepseek-ai/dsh".to_string(),
                version_spec: VersionSpec::Default,
                extra_args: vec!["web".to_string()],
            })
        );

        let existing_npx_app = ManagedApp {
            id: "js:npx:@deepseek-ai/dsh".to_string(),
            name: "Dsh".to_string(),
            description: String::new(),
            kind: AppKind::JsRunner {
                runner: JsRunnerKind::Npx,
                package: "@deepseek-ai/dsh".to_string(),
                version_spec: VersionSpec::Default,
                extra_args: Vec::new(),
                binary_name: Some("dsh".to_string()),
                working_dir: None,
            },
            launcher: None,
            icon_path: None,
            update: UpdateConfig::default(),
            discovered_source: DiscoverySource::NpxCache,
            favorite: false,
            custom_port: None,
            custom_url: None,
            notes: String::new(),
            clean_library_env: None,
            custom_env_vars: Vec::new(),
            linux_png_icon_fallback: false,
        };

        let matched = match_existing_desktop_entry(&existing_npx_app, &entries, &paths).unwrap();
        assert_eq!(matched.desktop_path, desktop_path);

        let discovered = discover_apps_from_linux_launchers(&paths);
        assert_eq!(discovered.len(), 1);
        assert_eq!(discovered[0].id, "js:npx:@deepseek-ai/dsh");
        assert_eq!(discovered[0].name, "DeepSeek Harness");
        assert!(discovered[0].has_active_launcher());
    }

    fn make_test_png_bytes(width: u32, height: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(width, height, image::Rgba([40, 120, 240, 255]));
        let mut cursor = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut cursor, image::ImageFormat::Png)
            .unwrap();
        cursor.into_inner()
    }

    #[test]
    fn prepare_launcher_icon_does_not_truncate_when_src_equals_dest() {
        let dir = TempDir::new().unwrap();
        let icons_dir = dir.path().join("icons");
        fs::create_dir_all(&icons_dir).unwrap();
        let dest = icons_dir.join("sam-deepseek-harness.webp");
        let png = make_test_png_bytes(16, 16);
        let created = save_icon_bytes_as_webp(&png, &icons_dir, "deepseek-harness").unwrap();
        assert_eq!(created, dest);
        let original_bytes = fs::read(&dest).unwrap();

        let app = sample_js_app();
        let out = prepare_launcher_icon(&app, "deepseek-harness", &icons_dir, Some(&dest)).unwrap();
        assert_eq!(out, dest);
        assert_eq!(fs::read(&out).unwrap(), original_bytes);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn editing_adopted_launcher_updates_in_place_without_duplicate() {
        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        let apps_dir = dir.path().join("applications");
        let icons_dir = dir.path().join("icons/simple-app-manager");
        fs::create_dir_all(&bin_dir).unwrap();
        fs::create_dir_all(&apps_dir).unwrap();
        fs::create_dir_all(&icons_dir).unwrap();

        let wrapper_path = bin_dir.join("deepseek-harness");
        fs::write(
            &wrapper_path,
            "#!/usr/bin/env bash\nexec npx -y @deepseek-ai/dsh web\n",
        )
        .unwrap();

        let icon_path = icons_dir.join("deepseek-harness.png");
        fs::write(&icon_path, make_test_png_bytes(16, 16)).unwrap();

        let desktop_path = apps_dir.join("deepseek-harness.desktop");
        fs::write(
            &desktop_path,
            format!(
                "[Desktop Entry]\nType=Application\nName=DeepSeek Harness\nExec={}\nIcon={}\nTerminal=false\nCategories=Development;Utility;\n",
                wrapper_path.display(),
                icon_path.display()
            ),
        )
        .unwrap();

        let paths = LauncherPaths::with_dirs(
            bin_dir.clone(),
            apps_dir.clone(),
            icons_dir,
            dir.path().join("win_start"),
            dir.path().join("win_wrap"),
            dir.path().join("mac_apps"),
            dir.path().join("mac_icons"),
            dir.path().join("pids"),
        );

        let mut app = discover_apps_from_linux_launchers(&paths)
            .into_iter()
            .next()
            .unwrap();
        let updated = create_or_update_launcher(
            &mut app,
            &paths,
            "/usr/bin",
            vec!["Development".to_string(), "Utility".to_string()],
            false,
            Some(&icon_path),
        )
        .unwrap();

        assert_eq!(
            updated.desktop_file.as_deref(),
            Some(desktop_path.as_path())
        );
        assert_eq!(
            updated.wrapper_script.as_deref(),
            Some(wrapper_path.as_path())
        );
        assert!(!paths.desktop_path_for_slug("deepseek-harness").exists());
        assert_eq!(scan_existing_linux_launchers(&paths).len(), 1);
    }

    #[test]
    fn full_launcher_create_detect_and_remove_lifecycle() {
        let dir = TempDir::new().unwrap();
        let paths = LauncherPaths::with_dirs(
            dir.path().join("bin"),
            dir.path().join("applications"),
            dir.path().join("icons"),
            dir.path().join("win_start"),
            dir.path().join("win_wrap"),
            dir.path().join("mac_apps"),
            dir.path().join("mac_icons"),
            dir.path().join("pids"),
        );

        let mut app = sample_js_app();
        let created = create_or_update_launcher(
            &mut app,
            &paths,
            "/usr/bin",
            vec!["Development".to_string()],
            false,
            None,
        )
        .unwrap();

        assert!(created.exists);
        let detected = detect_existing_launcher(&app, &paths).unwrap();
        assert!(detected.exists);

        remove_launcher(&mut app, &paths).unwrap();
        assert!(app.launcher.is_none());
        assert!(detect_existing_launcher(&app, &paths).is_none());
    }

    #[test]
    fn moves_appimage_from_downloads_to_applications() {
        let dir = TempDir::new().unwrap();
        let downloads = dir.path().join("Downloads");
        let applications = dir.path().join("Applications");
        fs::create_dir_all(&downloads).unwrap();

        let src = downloads.join("MyTool-1.0.AppImage");
        let payload = b"#!/bin/sh\necho appimage\n";
        fs::write(&src, payload).unwrap();

        let dest = move_appimage_to_dir(&src, &applications).unwrap();
        assert_eq!(dest, applications.join("mytool.AppImage"));
        assert!(!src.exists());
        assert_eq!(fs::read(&dest).unwrap(), payload);
    }

    #[test]
    fn webp_conversion_svg_preserve_and_companion_exports() {
        let dir = TempDir::new().unwrap();
        let icons_dir = dir.path().join("icons");
        let src_dir = dir.path().join("src");
        fs::create_dir_all(&src_dir).unwrap();

        // PNG -> lossless WebP (resized down to max 256)
        let big_png = make_test_png_bytes(320, 160);
        let webp_path = save_icon_bytes_as_webp(&big_png, &icons_dir, "demo").unwrap();
        assert_eq!(webp_path, icons_dir.join("sam-demo.webp"));
        assert_eq!(detect_image_extension(&webp_path), Some("webp"));
        let decoded = image::open(&webp_path).unwrap();
        assert_eq!(decoded.width(), 256);
        assert_eq!(decoded.height(), 128);

        // ensure_webp_icon converts external PNG and is idempotent on sam-{slug}.webp
        let ext_png = src_dir.join("custom.png");
        fs::write(&ext_png, &big_png).unwrap();
        let converted = ensure_webp_icon(&ext_png, &icons_dir, "ext").unwrap();
        assert_eq!(converted, icons_dir.join("sam-ext.webp"));
        let idem = ensure_webp_icon(&converted, &icons_dir, "ext").unwrap();
        assert_eq!(idem, converted);

        // SVG preserved directly (even with XML header)
        let svg_bytes = br#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"></svg>"#;
        let svg_path = save_icon_bytes_as_webp(svg_bytes, &icons_dir, "vec").unwrap();
        assert_eq!(svg_path, icons_dir.join("sam-vec.svg"));
        assert_eq!(detect_image_extension(&svg_path), Some("svg"));

        // Linux .desktop Icon= fallback toggle
        let mut app = sample_js_app();
        app.linux_png_icon_fallback = false;
        let resolved_webp = resolve_linux_desktop_icon(&app, &webp_path, &icons_dir, "demo");
        assert_eq!(resolved_webp, webp_path);
        let desktop_webp = render_desktop_entry(
            &app,
            Path::new("/bin/sam-demo"),
            Some(&resolved_webp),
            &["Utility".to_string()],
            false,
        );
        assert!(desktop_webp.contains("sam-demo.webp"));

        app.linux_png_icon_fallback = true;
        let resolved_png = resolve_linux_desktop_icon(&app, &webp_path, &icons_dir, "demo");
        assert_eq!(resolved_png, icons_dir.join("sam-demo.png"));
        assert_eq!(detect_image_extension(&resolved_png), Some("png"));
        let desktop_png = render_desktop_entry(
            &app,
            Path::new("/bin/sam-demo"),
            Some(&resolved_png),
            &["Utility".to_string()],
            false,
        );
        assert!(desktop_png.contains("sam-demo.png"));

        // Turning fallback back off cleans up companion PNG
        app.linux_png_icon_fallback = false;
        let resolved_again = resolve_linux_desktop_icon(&app, &webp_path, &icons_dir, "demo");
        assert_eq!(resolved_again, webp_path);
        assert!(!icons_dir.join("sam-demo.png").exists());

        // Windows ICO companion export
        let ico_path = export_windows_ico_companion(&webp_path, &icons_dir, "demo").unwrap();
        assert_eq!(ico_path, icons_dir.join("sam-demo.ico"));
        assert_eq!(detect_image_extension(&ico_path), Some("ico"));
    }

    #[test]
    fn renders_env_sanitization_custom_env_and_pip_app_wrapper() {
        let app = ManagedApp {
            id: "pip:pipx:http".to_string(),
            name: "Httpie".to_string(),
            description: "HTTP CLI".to_string(),
            kind: AppKind::PipApp {
                package: "httpie".to_string(),
                executable: PathBuf::from("/home/u/.local/bin/http"),
                installer: crate::models::PipInstallerKind::Pipx,
                extra_args: vec!["--pretty=all".to_string()],
                working_dir: None,
                run_in_terminal: false,
            },
            launcher: None,
            icon_path: None,
            update: UpdateConfig::default(),
            discovered_source: DiscoverySource::PipPackage,
            favorite: false,
            custom_port: None,
            custom_url: None,
            notes: String::new(),
            clean_library_env: Some(true),
            custom_env_vars: vec![
                "MY_FLAG=hello world".to_string(),
                "-OLD_VAR".to_string(),
                "unset ANOTHER".to_string(),
            ],
            linux_png_icon_fallback: false,
        };

        let wrapper = render_linux_wrapper(&app, "httpie", "/usr/bin", Path::new("/tmp/pids"));
        assert!(wrapper.contains("unset APPIMAGE APPDIR OWD ARGV0"));
        assert!(wrapper.contains("unset LD_LIBRARY_PATH LD_PRELOAD"));
        assert!(wrapper.contains("unset OLD_VAR"));
        assert!(wrapper.contains("unset ANOTHER"));
        assert!(wrapper.contains("export MY_FLAG='hello world'"));
        assert!(wrapper.contains("exec /home/u/.local/bin/http --pretty=all \"$@\""));
    }

    #[test]
    fn rename_managed_appimage_respects_managed_dir_boundary() {
        let dir = TempDir::new().unwrap();
        let managed = dir.path().join("Applications");
        let outside = dir.path().join("Other");
        fs::create_dir_all(&managed).unwrap();
        fs::create_dir_all(&outside).unwrap();

        let in_dir = managed.join("applicazione-1.0.3-x86.appimage");
        fs::write(&in_dir, b"app").unwrap();
        let mut app = sample_js_app();
        app.name = "Applicazione".to_string();
        app.kind = AppKind::AppImage {
            path: in_dir.clone(),
            extra_args: Vec::new(),
            working_dir: None,
        };

        assert!(rename_managed_appimage_if_needed(&mut app, &managed).unwrap());
        assert!(!in_dir.exists());
        assert_eq!(
            match &app.kind {
                AppKind::AppImage { path, .. } => path.clone(),
                _ => panic!("expected AppImage"),
            },
            managed.join("applicazione.AppImage")
        );

        let ext_file = outside.join("external-2.0-x86_64.AppImage");
        fs::write(&ext_file, b"ext").unwrap();
        app.kind = AppKind::AppImage {
            path: ext_file.clone(),
            extra_args: Vec::new(),
            working_dir: None,
        };
        assert!(!rename_managed_appimage_if_needed(&mut app, &managed).unwrap());
        assert!(ext_file.exists());
    }

    #[test]
    fn http_url_detection_works() {
        assert!(is_http_url("https://example.com/icon.png"));
        assert!(is_http_url("HTTP://localhost:8080/logo.svg"));
        assert!(!is_http_url("/home/user/icon.png"));
        assert!(!is_http_url("ftp://example.com/icon.png"));
    }

    #[test]
    fn rasterizes_svg_to_rgba_and_exports_windows_ico_companion() {
        let dir = TempDir::new().unwrap();
        let icons_dir = dir.path().join("icons");
        fs::create_dir_all(&icons_dir).unwrap();

        let svg_bytes = br##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><rect x="4" y="4" width="24" height="24" rx="4" fill="#2563eb"/></svg>"##;
        let rgba = rasterize_svg_to_rgba(svg_bytes, 64).unwrap();
        assert_eq!(rgba.width(), 64);
        assert_eq!(rgba.height(), 64);
        assert!(rgba.get_pixel(32, 32)[3] > 0);
        assert_eq!(rgba.get_pixel(0, 0)[3], 0);

        let svg_path = icons_dir.join("sam-vecico.svg");
        fs::write(&svg_path, svg_bytes).unwrap();

        let ico_path = export_windows_ico_companion(&svg_path, &icons_dir, "vecico").unwrap();
        assert_eq!(ico_path, icons_dir.join("sam-vecico.ico"));
        let ico_bytes = fs::read(&ico_path).unwrap();
        assert!(ico_bytes.len() > 22);
        assert_eq!(&ico_bytes[0..4], b"\x00\x00\x01\x00");

        let mut app = sample_js_app();
        app.linux_png_icon_fallback = true;
        let resolved = resolve_linux_desktop_icon(&app, &svg_path, &icons_dir, "vecico");
        assert_eq!(resolved, svg_path);
        assert!(!icons_dir.join("sam-vecico.png").exists());
    }
}
