// Tauri is a GUI application in both debug and release builds. Keeping the
// Windows console subsystem in debug builds creates a second black window
// beside the launcher and exposes a useless empty terminal to players.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    cobblemon_smp_launcher_lib::run();
}
