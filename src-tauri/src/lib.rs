use tauri::{AppHandle, WebviewWindow};
mod game_process;
mod launch_args;
mod minecraft;
mod modpack;
mod profile_files;
mod resources;
mod server_status;
mod storage;

#[tauri::command]
fn minimize_window(window: WebviewWindow) -> Result<(), String> {
    window.minimize().map_err(|error| error.to_string())
}

#[tauri::command]
fn toggle_maximize_window(window: WebviewWindow) -> Result<bool, String> {
    if window.is_maximized().map_err(|error| error.to_string())? {
        window.unmaximize().map_err(|error| error.to_string())?;
        Ok(false)
    } else {
        window.maximize().map_err(|error| error.to_string())?;
        Ok(true)
    }
}

#[tauri::command]
fn get_window_state(window: WebviewWindow) -> Result<bool, String> {
    window.is_maximized().map_err(|error| error.to_string())
}

#[tauri::command]
fn close_window(window: WebviewWindow) -> Result<(), String> {
    window.close().map_err(|error| error.to_string())
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(game_process::GameProcess::default())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![
            minimize_window,
            toggle_maximize_window,
            get_window_state,
            close_window,
            quit_app,
            get_app_version,
            storage::get_accounts,
            storage::add_account,
            storage::remove_account,
            storage::select_account,
            storage::get_settings,
            storage::save_settings,
            storage::is_initial_setup_required,
            storage::get_profiles,
            storage::select_profile,
            storage::update_profile_ram,
            storage::update_profile_settings,
            storage::open_profile_folder,
            profile_files::profile_list_dir_full,
            profile_files::profile_delete_path,
            profile_files::profile_upload_files,
            game_process::start_java_process,
            game_process::stop_java_process,
            minecraft::resolve_minecraft_version,
            resources::install_minecraft_resources,
            resources::install_fabric_loader,
            resources::ensure_java_runtime,
            launch_args::build_minecraft_launch_arguments,
            modpack::verify_modpack_instance,
            modpack::install_github_modpack,
            server_status::get_server_status
        ])
        .run(tauri::generate_context!())
        .expect("error while running Cobblemon SMP Launcher");
}
