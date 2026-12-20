mod bridge;
mod browsers;
mod commands;
mod scheduler;
mod settings;
mod state;
mod tools;

use settings::AppSettings;
use state::AppState;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager as _, WindowEvent};
use turbo_engine::Manager;

pub fn quit(app: &AppHandle, st: &AppState) {
    st.mgr.pause_all();
    std::thread::sleep(Duration::from_millis(700));
    st.mgr.save_now();
    app.exit(0);
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let default_dl = app
                .path()
                .download_dir()
                .unwrap_or_else(|_| data_dir.clone())
                .join("Turbo Download");
            let settings_path = data_dir.join("settings.json");
            let tools_dir = data_dir.join("tools");
            let settings = AppSettings::load(&settings_path, default_dl);
            let cfg = settings.engine_config(&tools_dir);
            let dd = data_dir.clone();
            let mgr = tauri::async_runtime::block_on(async move { Manager::new(&dd, cfg) });
            let bundled_extension = app
                .path()
                .resource_dir()
                .map(|d| d.join("extension"))
                .unwrap_or_default();
            browsers::refresh_installed(&bundled_extension, &data_dir);
            let st = Arc::new(AppState {
                mgr,
                settings: RwLock::new(settings),
                settings_path,
                tools_dir,
                data_dir: data_dir.clone(),
                bundled_extension,
                pending: Mutex::new(vec![]),
                shutdown_scheduled: AtomicBool::new(false),
            });
            app.manage(st.clone());
            bridge::start(app.handle().clone());
            scheduler::start(app.handle().clone(), st.clone());

            let show = MenuItem::with_id(app, "show", "Show / إظهار", true, None::<&str>)?;
            let pause = MenuItem::with_id(app, "pause_all", "Pause all / إيقاف الكل", true, None::<&str>)?;
            let resume = MenuItem::with_id(app, "resume_all", "Resume all / استكمال الكل", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Exit / خروج", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &pause, &resume, &quit_i])?;
            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Turbo Download")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| {
                    let st = app.state::<Arc<AppState>>().inner().clone();
                    match ev.id.as_ref() {
                        "show" => show_main(app),
                        "pause_all" => st.mgr.pause_all(),
                        "resume_all" => st.mgr.resume_all(),
                        "quit" => quit(app, &st),
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let st = app.state::<Arc<AppState>>().inner().clone();
                if st.settings.read().unwrap().close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    api.prevent_close();
                    quit(app, &st);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            commands::app_info,
            commands::save_settings,
            commands::accept_terms,
            commands::inspect,
            commands::add_download,
            commands::add_video,
            commands::inspect_video,
            commands::add_videos,
            commands::take_pending,
            commands::pause,
            commands::resume,
            commands::remove,
            commands::pause_all,
            commands::resume_all,
            commands::remove_completed,
            commands::open_file,
            commands::open_folder,
            commands::install_video_tools,
            commands::read_clipboard,
            commands::write_clipboard,
            commands::list_browsers,
            commands::setup_extension,
            commands::open_extension_folder,
            commands::cancel_shutdown,
            commands::quit_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Turbo Download");
}
