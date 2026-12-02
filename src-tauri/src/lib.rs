//! Tauri backend. Workstream B owns this crate.
//!
//! Every command name comes from `raincheck_core::commands`, and every
//! argument/return type from `raincheck_core`. Events go out on
//! `raincheck_core::EVENT_NAME` as `BackendEvent`.

mod commands;
mod diagnostics;
mod logging;
mod overlay;
mod profiles;
mod state;
mod store;

use raincheck_core::{BackendEvent, ConnectionStatus};
use raincheck_device::{DeviceEvent, HidSource, IoThread};
use state::{emit, AppState};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Raincheck", true, None::<&str>)?;
    let overlay = MenuItem::with_id(app, "overlay", "Show Fn overlay", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &overlay, &quit])?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Raincheck")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| match ev.id().as_ref() {
            "open" => show_main(app),
            "overlay" => overlay::toggle(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn start_device_thread(app: &AppHandle) {
    let state = app.state::<AppState>();
    let handle = app.clone();
    let trace = state.settings().trace_logging;
    let io = IoThread::spawn(
        HidSource::default(),
        move |ev| {
            let st = handle.state::<AppState>();
            match ev {
                DeviceEvent::Status(s) => {
                    st.set_status(s.clone());
                    emit(&handle, BackendEvent::Connection(s));
                }
                DeviceEvent::Snapshot(snap) => {
                    if matches!(st.status(), ConnectionStatus::Wired(_)) {
                        profiles::capture_builtin(&st.paths, &snap);
                    }
                    st.adopt_snapshot(&handle, *snap);
                }
            }
        },
        trace,
    );
    let _ = state.io.set(io);
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let p = app.path();
            let home = std::env::temp_dir();
            let paths = store::Paths::new(
                p.data_dir().unwrap_or_else(|_| home.clone()),
                p.local_data_dir().unwrap_or_else(|_| home.clone()),
                p.document_dir().unwrap_or(home),
            );
            paths.ensure();
            let settings = store::load_settings(&paths);
            let logging = logging::Logging::init(&paths.logs, settings.trace_logging);
            tracing::info!("Raincheck {} starting", env!("CARGO_PKG_VERSION"));
            app.manage(AppState::new(paths, logging));

            if let Err(e) =
                overlay::register_shortcut(&handle, settings.overlay_shortcut.as_deref())
            {
                tracing::warn!("{e}");
            }
            if let Err(e) = setup_tray(&handle) {
                tracing::warn!("tray: {e}");
            }
            start_device_thread(&handle);
            Ok(())
        })
        .on_window_event(|window, ev| {
            // Closing hides to the tray only while the overlay shortcut is
            // on; otherwise it quits.
            if let WindowEvent::CloseRequested { api, .. } = ev {
                if window.label() == "main" {
                    let st = window.app_handle().state::<AppState>();
                    if st.settings().overlay_shortcut.is_some() {
                        api.prevent_close();
                        let _ = window.hide();
                    } else {
                        window.app_handle().exit(0);
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::status,
            commands::snapshot,
            commands::queue,
            commands::queue_set_key,
            commands::queue_set_macros,
            commands::queue_undo,
            commands::queue_discard,
            commands::write,
            commands::reset_keymap,
            commands::reset_macros,
            commands::profiles_list,
            commands::profile_save,
            commands::profile_load,
            commands::profile_delete,
            commands::profile_import,
            commands::profile_export,
            commands::lighting,
            commands::settings,
            commands::settings_set,
            commands::save_diagnostics,
            commands::overlay_toggle,
            commands::notices,
            commands::restore_latest_backup,
            commands::dismiss_reapplied,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Raincheck")
        .run(|app, ev| {
            if let tauri::RunEvent::Exit = ev {
                if let Some(io) = app.state::<AppState>().io.get() {
                    io.shutdown();
                }
            }
        });
}
