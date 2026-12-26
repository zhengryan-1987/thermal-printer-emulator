mod archive;
mod capture;
mod commands;
pub mod escpos;
pub mod listener;
mod locale;
mod network;
#[cfg(windows)]
mod printer;
mod push;
pub mod receipts;
mod sale;
pub mod settings;
mod shell;
mod takeaway;
mod test_receipt;
mod updates;

use std::sync::Arc;

use tauri::{Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};

/// Passed by the OS login item; such a launch starts hidden in the tray.
const AUTOSTART_ARG: &str = "--autostart";

/// Files rotated at 2 MB, 5 kept; stdout too in dev builds.
fn log_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    let mut targets = vec![Target::new(TargetKind::LogDir { file_name: None })];
    if cfg!(debug_assertions) {
        targets.push(Target::new(TargetKind::Stdout));
    }
    tauri_plugin_log::Builder::new()
        .targets(targets)
        .level(log::LevelFilter::Info)
        .max_file_size(2_000_000)
        .rotation_strategy(RotationStrategy::KeepSome(5))
        .timezone_strategy(TimezoneStrategy::UseLocal)
        .build()
}

pub fn run() {
    let builder = tauri::Builder::default();
    // Elsewhere an app menu would become a menu bar inside the window.
    #[cfg(target_os = "macos")]
    let builder = builder.menu(shell::app_menu).on_menu_event(|app, event| {
        if event.id() == "close_window" {
            shell::hide_main_window(app);
        }
    });

    builder
        // Must be first: a second launch focuses this instance and exits.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // A login item firing while the app already runs must not pop the window up.
            if !args.iter().any(|arg| arg == AUTOSTART_ARG) {
                shell::show_main_window(app);
            }
        }))
        .plugin(log_plugin())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_ARG]),
        ))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let handle = app.handle();
            let settings_path = commands::settings_path(handle)?;
            let settings = settings::Settings::load(&settings_path);
            // Before any native menu is built, so they all start in the chosen language.
            locale::Locale::prefer(settings.language);
            let theme = settings.theme;
            app.manage(commands::SettingsPath(tokio::sync::Mutex::new(
                settings_path,
            )));
            let mut shared = listener::Shared::new(receipts::Receipts::default(), settings);
            let archive =
                archive::Archive::new(handle.path().app_local_data_dir()?.join("feishu.dpapi"));
            tauri::async_runtime::spawn(archive.clone().run());
            shared.archive = Some(archive);
            let shared = Arc::new(shared);
            #[cfg(windows)]
            tauri::async_runtime::spawn(takeaway::usb::watch(shared.clone()));
            app.manage(shared);
            app.manage(shell::TrayStatus::default());
            app.manage(updates::Available::default());
            shell::build_tray(handle)?;
            // The macOS app menu was built by `Builder::menu`, before the settings loaded.
            #[cfg(target_os = "macos")]
            app.set_menu(shell::app_menu(handle)?)?;
            tauri::async_runtime::spawn(shell::forward_changes(handle.clone()));
            tauri::async_runtime::spawn(updates::watch(handle.clone()));
            app.manage(commands::ListenerTask::default());
            let starter = handle.clone();
            tauri::async_runtime::spawn(async move { commands::restart_listener(&starter).await });

            // Before the window shows, so its first frame already has the chosen look.
            shell::apply_theme(handle, theme);
            // The window is created hidden (tauri.conf.json) so a login launch never flashes it.
            let autostart = std::env::args().any(|arg| arg == AUTOSTART_ARG);
            if !autostart {
                shell::show_main_window(handle);
            }
            log::info!(
                "started version={} locale={} autostart={autostart}",
                app.package_info().version,
                locale::Locale::current().tag(),
            );
            Ok(())
        })
        // Closing hides; quitting is only from the tray.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                shell::hide_main_window(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_locale,
            commands::get_receipts,
            commands::get_receipt,
            commands::get_listener_status,
            commands::get_settings,
            commands::test_push,
            commands::takeaway_status,
            commands::get_takeaways,
            commands::get_lan_address,
            commands::print_test_receipt,
            commands::clear_receipts,
            commands::list_printers,
            commands::test_local_printer,
            commands::print_order,
            commands::bitable_status,
            commands::configure_bitable,
            commands::export_receipt,
            commands::set_unseen,
            commands::quit_app,
            commands::open_repository,
            commands::get_update,
            commands::install_update,
            commands::open_release_page,
            commands::get_receipt_commands,
            commands::set_settings
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, _event| {
            // Opening the app again from Finder/Launchpad does not start a second process on
            // macOS (so single-instance never fires): LaunchServices sends "reopen" instead.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                log::info!("reopen action=show_window");
                shell::show_main_window(_app);
            }
        });
}
