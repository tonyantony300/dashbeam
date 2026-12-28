//! What the native window shows before the page has painted.
//!
//! A webview has nothing to draw until its page has loaded, and until then the
//! toolkit's own surface is on screen: grey or white, whatever the app's theme.
//! The frontend reports the theme's background through [`sync_window_surface`].
//! Linux remembers it and opens the next window in that color. Android does the
//! same and also takes its launch screen down then (`LaunchScreen.kt`).

use serde::{Deserialize, Serialize};
#[cfg(target_os = "linux")]
use tauri::{window::Color, Manager as _, Theme, WebviewWindow};

#[derive(Debug, Clone, Copy, Deserialize)]
#[cfg_attr(not(any(target_os = "linux", target_os = "android")), allow(dead_code))]
pub struct WindowSurface {
    /// The page background as sRGB.
    color: [u8; 3],
    /// Whether the theme is dark; `None` when it follows the system.
    dark: Option<bool>,
}

/// Called after the first render, and again whenever the theme changes.
#[tauri::command]
pub async fn sync_window_surface(
    app: tauri::AppHandle,
    surface: WindowSurface,
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if let Some(window) = app.get_webview_window("main") {
        paint(&window, surface.color);
        remember(&window, surface);
    }
    #[cfg(target_os = "android")]
    {
        use tauri_plugin_native_utils::{LaunchSurfaceArgs, NativeUtilsExt as _};
        let [red, green, blue] = surface.color;
        app.native_utils()
            .launch_screen_ready(LaunchSurfaceArgs {
                red,
                green,
                blue,
                dark: surface.dark,
            })
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    let _ = (app, surface);
    Ok(())
}

/// The background the app last had, for the next launch.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
struct SavedSurface {
    color: [u8; 3],
    /// For a theme that follows the system: whether the system was dark, since
    /// the color is out of date once that changes.
    system_dark: Option<bool>,
}

/// `--background` of the light and dark themes in frontend/src/index.css.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn launch_color(saved: Option<SavedSurface>, system_dark: bool) -> [u8; 3] {
    match saved {
        Some(saved) if saved.system_dark.is_none_or(|dark| dark == system_dark) => saved.color,
        _ if system_dark => [0x16; 3],
        _ => [0xff; 3],
    }
}

/// Gives the window the app's background. Call before showing it.
#[cfg(target_os = "linux")]
pub fn paint_launch_color(window: &WebviewWindow) {
    let saved = saved_path(window)
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|raw| serde_json::from_slice(&raw).ok());
    paint(window, launch_color(saved, system_is_dark(window)));
}

#[cfg(target_os = "linux")]
fn paint(window: &WebviewWindow, [r, g, b]: [u8; 3]) {
    if let Err(error) = window.set_background_color(Some(Color(r, g, b, 255))) {
        tracing::warn!(%error, "failed to set window background");
    }
}

#[cfg(target_os = "linux")]
fn remember(window: &WebviewWindow, surface: WindowSurface) {
    let saved = SavedSurface {
        color: surface.color,
        system_dark: surface.dark.is_none().then(|| system_is_dark(window)),
    };
    let Some(path) = saved_path(window) else {
        return;
    };
    let written = serde_json::to_vec(&saved)
        .map_err(std::io::Error::from)
        .and_then(|raw| std::fs::write(path, raw));
    if let Err(error) = written {
        tracing::warn!(%error, "failed to save window background");
    }
}

#[cfg(target_os = "linux")]
fn saved_path(window: &WebviewWindow) -> Option<std::path::PathBuf> {
    let dir = window.app_handle().path().app_data_dir().ok()?;
    Some(dir.join("window-surface.json"))
}

#[cfg(target_os = "linux")]
fn system_is_dark(window: &WebviewWindow) -> bool {
    matches!(window.theme(), Ok(Theme::Dark))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(system_dark: Option<bool>) -> Option<SavedSurface> {
        Some(SavedSurface {
            color: [1, 2, 3],
            system_dark,
        })
    }

    #[test]
    fn a_first_launch_follows_the_system() {
        assert_eq!(launch_color(None, true), [0x16; 3]);
        assert_eq!(launch_color(None, false), [0xff; 3]);
    }

    #[test]
    fn a_picked_theme_wins_over_the_system() {
        assert_eq!(launch_color(saved(None), true), [1, 2, 3]);
        assert_eq!(launch_color(saved(None), false), [1, 2, 3]);
    }

    #[test]
    fn a_system_theme_is_dropped_once_the_system_changes() {
        assert_eq!(launch_color(saved(Some(true)), true), [1, 2, 3]);
        assert_eq!(launch_color(saved(Some(true)), false), [0xff; 3]);
    }
}
