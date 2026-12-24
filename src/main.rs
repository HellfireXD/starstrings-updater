#![windows_subsystem = "windows"]
//! StarStrings Updater: keeps the community StarStrings localization mod up to
//! date for Star Citizen (LIVE / HOTFIX / PTU / EPTU) and then launches the
//! RSI Launcher. HOTFIX uses the LIVE StarStrings release. Settings
//! live in the Windows registry under
//! `HKEY_CURRENT_USER\Software\StarStringsUpdater`. Hold Shift while starting
//! to open the settings window (the `/settings` argument does the same).

mod config;
mod detect;
mod env;
mod ffi;
mod github;
mod json;
mod log;
mod manager;
mod progress;
mod prompt;
mod sha256;
mod ui;
mod usercfg;
mod util;
mod worker;

fn main() {
    log::init();
    ui::init();
    let shift_held = unsafe { ffi::GetAsyncKeyState(0x10) } < 0; // VK_SHIFT, high bit = down
    // `/settings` does the same as holding Shift; the Start Menu shortcut uses it.
    let settings_arg = std::env::args().skip(1).any(|a| a.eq_ignore_ascii_case("/settings"));
    if (shift_held || settings_arg) && !manager::run() {
        return;
    }
    progress::run();
}
