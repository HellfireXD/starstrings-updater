#![windows_subsystem = "windows"]
//! StarStrings Updater: keeps the community StarStrings localization mod up to
//! date for Star Citizen (LIVE / PTU / EPTU) and then launches the RSI
//! Launcher. Settings live in the Windows registry under
//! `HKEY_CURRENT_USER\Software\StarStringsUpdater`. Hold Shift while starting
//! to open the settings window.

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
    if shift_held && !manager::run() {
        return;
    }
    progress::run();
}
