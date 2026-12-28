//! Ties the native window to the frontend's first paint.
//!
//! A webview has nothing to draw until its page has loaded and rendered, so a
//! window that is on screen earlier shows the toolkit's blank surface: grey,
//! then white, then the app. The frontend calls [`sync_window_surface`] once
//! its first render is committed. Linux shows the window then, and Android
//! takes its launch screen down (`LaunchScreen.kt`).
//!
//! The same call passes the theme's background, which the native surface uses
//! wherever the page has not drawn yet.

use serde::Deserialize;
#[cfg(target_os = "linux")]
use tauri::Manager as _;

#[derive(Debug, Clone, Copy, Deserialize)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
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
    {
        let [r, g, b] = surface.color;
        if let Some(window) = app.get_webview_window("main") {
            if let Err(error) =
                window.set_background_color(Some(tauri::window::Color(r, g, b, 255)))
            {
                tracing::warn!(%error, "failed to set window background");
            }
        }
        reveal(&app);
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

/// How long to wait for the frontend before showing the window regardless, so
/// a page that fails to start is not also an app that never appears.
#[cfg(target_os = "linux")]
const REVEAL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Whether the launch reveal is still owed. Only the first one counts: later
/// theme changes must not bring back a window the user hid to the tray.
#[cfg(target_os = "linux")]
struct RevealPending(std::sync::atomic::AtomicBool);

/// Shows the main window on its first paint, or after [`REVEAL_TIMEOUT`].
/// Not called for a `--hidden` launch, which leaves the window hidden.
#[cfg(target_os = "linux")]
pub fn show_when_painted(app: &tauri::AppHandle) {
    app.manage(RevealPending(true.into()));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(REVEAL_TIMEOUT).await;
        if reveal(&app) {
            tracing::warn!("frontend did not report a first paint; showing the window anyway");
        }
    });
}

/// Returns whether this call was the one that showed the window.
#[cfg(target_os = "linux")]
fn reveal(app: &tauri::AppHandle) -> bool {
    let pending = app
        .try_state::<RevealPending>()
        .is_some_and(|state| state.0.swap(false, std::sync::atomic::Ordering::Relaxed));
    if pending {
        if let Some(window) = app.get_webview_window("main") {
            if let Err(error) = window.show() {
                tracing::warn!(%error, "failed to show window on launch");
            }
        }
    }
    pending
}
