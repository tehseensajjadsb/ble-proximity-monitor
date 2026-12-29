//! The app's life around the window: tray, hiding, and staying awake
//! (spec section 12, "Tray", and section 9 on App Nap).

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager as _, Window, WindowEvent};

use crate::app::AppState;
use crate::branding::branding;

/// Whether there is a tray to hide into.
struct HasTray(bool);

pub fn set_up(app: &AppHandle) {
    let tray = build_tray(app);
    if let Err(error) = &tray {
        log::warn!("no tray, so closing the window minimises it: {error}");
    }
    app.manage(HasTray(tray.is_ok()));
    stay_awake();
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    let mut tray = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip(&branding().app_name)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_window(app),
            // `RunEvent::Exit` records that scanning stopped.
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

pub fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        // Each may fail on its own, and the others are still worth trying.
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Closing the window hides it, and scanning carries on.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    // Nothing is running after a failed start, so closing may as well quit.
    if window.try_state::<AppState>().is_none() {
        return;
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        let has_tray = window.try_state::<HasTray>().is_some_and(|t| t.0);
        let hidden = if has_tray {
            window.hide()
        } else {
            window.minimize()
        };
        if let Err(error) = hidden {
            log::warn!("could not hide the window: {error}");
        }
    }
}

/// Stops macOS App Nap from slowing the app while its window is hidden. The
/// computer may still sleep, which is handled as an interruption.
#[cfg(target_os = "macos")]
fn stay_awake() {
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

    let activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
        &NSString::from_str("Listening for registered phones"),
    );
    // Held for as long as the app runs, which the system ends with it.
    std::mem::forget(activity);
}

#[cfg(not(target_os = "macos"))]
fn stay_awake() {}
