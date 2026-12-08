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

use crate::models::{slugify, AppKind, JsRunnerKind, LauncherInfo, ManagedApp};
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

/// Renders a POSIX `/bin/sh` wrapper script for launching an AppImage or JS runner cleanly.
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
        format!("mkdir -p {}", posix_shell_quote(&pid_dir.to_string_lossy())),
        format!(
            "echo $$ > {}",
            posix_shell_quote(&pid_dir.join(format!("{slug}.pid")).to_string_lossy())
        ),
    ];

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
    };

    lines.push(cmd);
    lines.join("\r\n") + "\r\n"
}

fn win_quote(arg: &str) -> String {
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

    let mut cmd_parts = vec![format!("export PATH={}", posix_shell_quote(enriched_path))];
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

/// Prepares an icon inside `icons_dir` (copies custom icon, extracts `.DirIcon` from AppImage, or writes SVG).
pub fn prepare_launcher_icon(
    app: &ManagedApp,
    slug: &str,
    icons_dir: &Path,
    custom_icon: Option<&Path>,
) -> Result<PathBuf, String> {
    fs::create_dir_all(icons_dir)
        .map_err(|e| format!("Failed creating icons dir {}: {e}", icons_dir.display()))?;

    if let Some(src) = custom_icon {
        if src.is_file() {
            let ext = src
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("png")
                .to_ascii_lowercase();
            let dest = icons_dir.join(format!("sam-{slug}.{ext}"));
            fs::copy(src, &dest)
                .map_err(|e| format!("Failed copying custom icon {}: {e}", src.display()))?;
            return Ok(dest);
        }
    }

    if let Some(existing_icon) = &app.icon_path {
        if existing_icon.is_file() {
            return Ok(existing_icon.clone());
        }
    }

    if let AppKind::AppImage { path, .. } = &app.kind {
        if let Some(extracted) = try_extract_appimage_icon(path, slug, icons_dir) {
            return Ok(extracted);
        }
    }

    let svg = generate_fallback_svg_icon(&app.name, app.kind.is_appimage());
    let svg_path = icons_dir.join(format!("sam-{slug}.svg"));
    atomic_write(&svg_path, svg.as_bytes())?;
    Ok(svg_path)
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

    let mut child = Command::new(appimage)
        .arg("--appimage-extract")
        .arg(".DirIcon")
        .current_dir(&tmp_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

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

    let mut copied_path = None;
    if exited_ok {
        let dir_icon = tmp_dir.join("squashfs-root/.DirIcon");
        let resolved = fs::canonicalize(&dir_icon).unwrap_or(dir_icon);
        if resolved.is_file() {
            let ext = detect_image_extension(&resolved).unwrap_or("png");
            let dest = icons_dir.join(format!("sam-{slug}.{ext}"));
            if fs::copy(&resolved, &dest).is_ok() {
                copied_path = Some(dest);
            }
        }
    }

    let _ = fs::remove_dir_all(&tmp_dir);
    copied_path
}

#[cfg(not(target_os = "linux"))]
fn try_extract_appimage_icon(_appimage: &Path, _slug: &str, _icons_dir: &Path) -> Option<PathBuf> {
    None
}

#[cfg(target_os = "linux")]
fn detect_image_extension(path: &Path) -> Option<&'static str> {
    let bytes = fs::read(path).ok()?;
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(b"<svg") || bytes.windows(4).any(|w| w == b"<svg") {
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
    let slug = slugify(&app.name);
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

        if terminal {
            create_windows_shortcut_file(
                &cmd_path,
                "",
                app.kind.working_dir().map(PathBuf::as_path),
                &app.description,
                Some(&icon_path),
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
                Some(&icon_path),
                &lnk_path,
            )?;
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

        let wrapper_path = paths.wrapper_path_for_slug(&slug);
        let desktop_path = paths.desktop_path_for_slug(&slug);

        let wrapper_script = render_linux_wrapper(app, &slug, enriched_path, &paths.pid_dir);
        atomic_write(&wrapper_path, wrapper_script.as_bytes())?;
        make_executable(&wrapper_path)?;

        let desktop_entry =
            render_desktop_entry(app, &wrapper_path, Some(&icon_path), &categories, terminal);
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
fn prepare_macos_bundle_icon(icon_path: &Path, slug: &str, resources_dir: &Path) -> bool {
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
    let has_base_png = if icon_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("png"))
    {
        fs::copy(icon_path, &base_png).is_ok()
    } else if let Ok(img) = image::open(icon_path) {
        img.save(&base_png).is_ok()
    } else {
        // Fallback crisp raster icon for SVG-only icons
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

#[cfg(target_os = "linux")]
fn refresh_linux_desktop_database(apps_dir: &Path) {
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

/// Checks the filesystem to see whether an app already has a launcher installed.
pub fn detect_existing_launcher(app: &ManagedApp, paths: &LauncherPaths) -> Option<LauncherInfo> {
    let slug = app.slug();

    #[cfg(target_os = "windows")]
    {
        let lnk = app
            .launcher
            .as_ref()
            .and_then(|l| l.windows_lnk.clone())
            .unwrap_or_else(|| paths.windows_lnk_for_name(&app.name, &slug));
        let cmd = app
            .launcher
            .as_ref()
            .and_then(|l| l.wrapper_script.clone())
            .unwrap_or_else(|| paths.windows_cmd_for_slug(&slug));
        if lnk.is_file() {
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
        let exec_path = bundle.join("Contents/MacOS/sam-launcher");
        if exec_path.is_file() {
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
        let desktop = app
            .launcher
            .as_ref()
            .and_then(|l| l.desktop_file.clone())
            .unwrap_or_else(|| paths.desktop_path_for_slug(&slug));
        let wrapper = app
            .launcher
            .as_ref()
            .and_then(|l| l.wrapper_script.clone())
            .unwrap_or_else(|| paths.wrapper_path_for_slug(&slug));
        if desktop.is_file() {
            return Some(LauncherInfo {
                slug,
                desktop_file: Some(desktop),
                wrapper_script: wrapper.is_file().then_some(wrapper),
                windows_lnk: None,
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

    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        let _ = (slug, paths);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DiscoverySource, UpdateConfig, VersionSpec};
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
            notes: String::new(),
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
}
