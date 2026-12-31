//! Showing, hiding and quitting.
//!
//! The rules background mode has to keep:
//!
//! * Closing the window with background mode on **hides** it. It is never
//!   closed and never recreated, so reopening is the same window with the same
//!   state, and there is never a second one.
//! * An explicit quit — the tray's own item, ⌘Q, logging out, shutting down —
//!   always quits. The only thing that delays it is files in motion: a move is
//!   stopped at its next safe point and the window says so, and a second quit
//!   does not wait at all. The hiding happens at the window's close, which is
//!   a different event, and that is precisely why hiding rather than closing
//!   is the right mechanism.
//! * With background mode off, or with no tray to return from, behaviour is
//!   exactly what it was before any of this existed.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, Runtime, WebviewWindow};

use crate::commands::AppState;

pub const MAIN: &str = "main";

/// An instruction for the window, for the few things the tray can ask of it.
///
/// A menu item cannot call a command, so it says what it wants and the
/// frontend — which owns navigation — decides what that means.
pub const INTENT: &str = "scuttle://intent";

pub fn main_window<R: Runtime>(app: &AppHandle<R>) -> Option<WebviewWindow<R>> {
    app.get_webview_window(MAIN)
}

/// Bring Scuttle back: the same window, raised, focused and on screen.
pub fn reveal<R: Runtime>(app: &AppHandle<R>) {
    // The dock icon comes back before the window does. Asking for a window in
    // front while the process is still an accessory is how you get a window
    // that is technically visible and behind everything else.
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);

    let Some(window) = main_window(app) else {
        tracing::warn!("asked to show a window that is not there");
        return;
    };

    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();

    if let Some(state) = app.try_state::<AppState>() {
        state.set_window_visible(true);
    }
    // Events are not replayed, so a window that has been away is told where
    // things stand rather than being left to assume.
    announce(app);
}

/// Tell the window where background mode stands.
fn announce<R: Runtime>(app: &AppHandle<R>) {
    if let Some(state) = app.try_state::<AppState>() {
        crate::commands::emit_background(app, &state);
    }
}

/// Where the window was when it was last put away. The place is in physical
/// pixels, which is how displays are laid out next to each other; the size is
/// not, so that it is as large on whatever display it comes back to.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub x: i32,
    pub y: i32,
    pub width: f64,
    pub height: f64,
    pub maximized: bool,
}

/// Smallest size everything still fits in; also in `tauri.conf.json`.
const LEAST: (f64, f64) = (880.0, 560.0);

/// A display's work area in physical pixels, and its scale factor.
type Display = ((i32, i32, u32, u32), f64);

/// The frame to use, given the displays there are now. One that would leave
/// nothing to take hold of, because a display is gone, is not used at all.
fn fitting(saved: Frame, displays: &[Display]) -> Option<Frame> {
    let shown = |(area, scale): &&Display| {
        let (x, y, w, h) = *area;
        let width = (saved.width * scale) as i32;
        let across = (saved.x + width).min(x + w as i32) - saved.x.max(x);
        // The title bar is what a window is moved by.
        across >= (120.0 * scale) as i32
            && saved.y >= y
            && saved.y < y + h as i32 - (40.0 * scale) as i32
    };
    let (area, scale) = displays.iter().find(shown)?;
    let most = (f64::from(area.2) / scale, f64::from(area.3) / scale);
    Some(Frame {
        width: saved.width.min(most.0).max(LEAST.0),
        height: saved.height.min(most.1).max(LEAST.1),
        ..saved
    })
}

/// Put the window where it was, before anybody sees it.
pub fn recall_frame<R: Runtime>(app: &AppHandle<R>) {
    let (Some(window), Some(state)) = (main_window(app), app.try_state::<AppState>()) else {
        return;
    };
    let Ok(Some(saved)) = state.store().window_frame() else {
        return;
    };
    let displays: Vec<Display> = window
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|monitor| {
            let area = monitor.work_area();
            (
                (
                    area.position.x,
                    area.position.y,
                    area.size.width,
                    area.size.height,
                ),
                monitor.scale_factor(),
            )
        })
        .collect();
    let Some(frame) = fitting(saved, &displays) else {
        return;
    };
    let _ = window.set_position(PhysicalPosition::new(frame.x, frame.y));
    let _ = window.set_size(tauri::LogicalSize::new(frame.width, frame.height));
    if frame.maximized {
        let _ = window.maximize();
    }
}

/// Remember where the window is. Called when it is put away or closed, not
/// while it is being dragged about.
pub fn remember_frame<R: Runtime>(app: &AppHandle<R>) {
    let (Some(window), Some(state)) = (main_window(app), app.try_state::<AppState>()) else {
        return;
    };
    // Minimised or full-screen is not a size to come back to.
    if window.is_minimized().unwrap_or(true) || window.is_fullscreen().unwrap_or(true) {
        return;
    }
    let maximized = window.is_maximized().unwrap_or(false);
    let before = state.store().window_frame().ok().flatten();
    let frame = match (maximized, before) {
        (true, Some(before)) => Frame {
            maximized,
            ..before
        },
        _ => {
            let (Ok(at), Ok(size), Ok(scale)) = (
                window.outer_position(),
                window.inner_size(),
                window.scale_factor(),
            ) else {
                return;
            };
            let size = size.to_logical::<f64>(scale);
            Frame {
                x: at.x,
                y: at.y,
                width: size.width,
                height: size.height,
                maximized,
            }
        }
    };
    if let Err(error) = state.store().save_window_frame(&frame) {
        tracing::debug!(%error, "could not remember the window");
    }
}

/// Make what the system draws around the page match the page, and what shows
/// before the page does.
pub fn dress<R: Runtime>(app: &AppHandle<R>, appearance: &str) {
    let theme = match appearance {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    };
    for window in app.webview_windows().values() {
        let _ = window.set_theme(theme);
        let dark = window.theme().is_ok_and(|now| now == tauri::Theme::Dark);
        let _ = window.set_background_color(Some(canvas(dark)));
    }
}

/// `--canvas` of either theme, in `tokens.css`.
pub fn canvas(dark: bool) -> tauri::window::Color {
    if dark {
        tauri::window::Color(0x13, 0x17, 0x16, 0xFF)
    } else {
        tauri::window::Color(0xF7, 0xF6, 0xF3, 0xFF)
    }
}

/// Put Scuttle away without quitting it.
pub fn conceal<R: Runtime>(app: &AppHandle<R>) {
    remember_frame(app);
    if let Some(window) = main_window(app) {
        let _ = window.hide();
    }
    if let Some(state) = app.try_state::<AppState>() {
        state.set_window_visible(false);
    }

    // Leaving the dock is what makes this a menu bar application rather than
    // an application that happens to be hiding.
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
}

/// Whether closing the window should hide it rather than end the process.
///
/// Both halves matter. The setting is the user's intent; the tray being alive
/// is whether Scuttle can honour it. Without an icon to come back from,
/// hiding would be a trap, so it does not happen.
pub fn should_conceal<R: Runtime>(app: &AppHandle<R>) -> bool {
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    if state.quitting() {
        return false;
    }
    if !state.tray_alive() {
        return false;
    }
    state
        .store()
        .settings()
        .map(|s| s.background_mode)
        .unwrap_or(false)
}

/// Quit, properly.
///
/// Stops the scheduler first so that nothing is mid-scan when the process
/// goes. Quitting Scuttle stops Scuttle's background work: there is no helper,
/// no service and nothing left running.
///
/// If files are moving, quitting waits for them — briefly, and visibly. The
/// move is asked to stop at its next safe point (between files, or between
/// chunks of a copy), the window says so, and the process ends once the
/// Drawer's records are settled. Asking to quit a second time ends it at once:
/// the journal was written for exactly that, and the next launch settles
/// whatever was in flight.
pub fn quit<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = app.try_state::<AppState>() else {
        app.exit(0);
        return;
    };
    let already = state.quitting();
    state.begin_quitting();
    state.stop_scheduler();
    state.cancel_scan();

    if !already && finish_before_quitting(app, &state) {
        return;
    }
    app.exit(0);
}

/// Is something changing files that should be allowed to reach a safe point?
pub fn busy_with_files(state: &AppState) -> bool {
    use crate::commands::Operation;
    matches!(
        state.current_operation(),
        Some(Operation::Move | Operation::Restore | Operation::Remove | Operation::Organize)
    )
}

/// Wind down a running file operation, then exit. Returns false when there was
/// nothing to wait for.
pub fn finish_before_quitting<R: Runtime>(app: &AppHandle<R>, state: &AppState) -> bool {
    if !busy_with_files(state) {
        return false;
    }
    state.cancel_move();
    state.organization().cancel();
    reveal(app);
    ask_frontend_to(app, "quitting");

    let app = app.clone();
    let state = state.clone_handle();
    let spawned = std::thread::Builder::new()
        .name("scuttle-quit".into())
        .spawn(move || {
            // A move stops within a chunk; a restore or an empty finishes the
            // item it is on. Two minutes is far past either, and past it the
            // journal is the safer bet than waiting on a stuck disk.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
            while busy_with_files(&state) && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            app.exit(0);
        });
    spawned.is_ok()
}

/// Ask the window to go somewhere. Ignored if nobody is listening yet.
pub fn ask_frontend_to<R: Runtime>(app: &AppHandle<R>, intent: &str) {
    let _ = app.emit(INTENT, intent.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAPTOP: Display = ((0, 50, 2880, 1700), 2.0);
    const DESK: Display = ((2880, 0, 2560, 1400), 1.0);

    fn frame(x: i32, y: i32, width: f64, height: f64) -> Frame {
        Frame {
            x,
            y,
            width,
            height,
            maximized: false,
        }
    }

    #[test]
    fn the_window_comes_back_where_it_was() {
        let there = frame(3000, 100, 1200.0, 800.0);
        assert_eq!(fitting(there, &[LAPTOP, DESK]), Some(there));
    }

    #[test]
    fn a_display_that_is_gone_does_not_take_the_window_with_it() {
        let there = frame(3000, 100, 1200.0, 800.0);
        assert_eq!(fitting(there, &[LAPTOP]), None);
        // Nor does one that has been moved, so that only a sliver would show.
        assert_eq!(fitting(frame(2800, 100, 1000.0, 700.0), &[LAPTOP]), None);
        assert_eq!(fitting(frame(100, 1690, 1000.0, 700.0), &[LAPTOP]), None);
        assert_eq!(fitting(there, &[]), None);
    }

    #[test]
    fn it_is_never_larger_than_the_display_or_too_small_to_use() {
        let large = fitting(frame(0, 50, 2400.0, 1390.0), &[LAPTOP]).unwrap();
        assert_eq!((large.width, large.height), (1440.0, 850.0));
        let small = fitting(frame(0, 50, 200.0, 100.0), &[LAPTOP]).unwrap();
        assert_eq!((small.width, small.height), LEAST);
    }
}
