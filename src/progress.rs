//! The progress window shown while the updater runs.

use crate::ffi::*;
use crate::ui::{self, ctl, Ui, FONT_TITLE, FONT_UI, MUTED_ID_BASE};
use crate::worker;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

static ALLOW_CLOSE: AtomicBool = AtomicBool::new(false);

extern "system" fn proc_(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        match msg {
            // Ignore user-initiated closes until the workflow has finished.
            WM_CLOSE => {
                if ALLOW_CLOSE.load(Ordering::SeqCst) {
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => ui::default_proc(hwnd, msg, wp, lp),
        }
    }
}

pub fn run() {
    let hwnd = ui::create_window("StarStringsUpdaterWindow", proc_, "StarStrings Updater", 480, 156, false);
    if hwnd.is_null() {
        return;
    }
    ui::icon_ctl(hwnd, 20, 20, 64, 9);
    ctl(hwnd, "STATIC", "StarStrings Updater", SS_NOPREFIX, 100, 16, 360, 28, 10, FONT_TITLE);
    let label = ctl(hwnd, "STATIC", "Starting...", SS_NOPREFIX, 100, 48, 360, 50, 11, FONT_UI);
    let bar = ctl(hwnd, "msctls_progress32", "", 0, 100, 104, 360, 10, 12, FONT_UI);
    ui::style_progress(bar);
    ctl(hwnd, "STATIC", "Hold Shift while starting to open settings", SS_NOPREFIX, 20, 132, 440, 18, MUTED_ID_BASE + 1, FONT_UI);

    let handles = Ui { main: hwnd as usize, label: label as usize, bar: bar as usize };
    thread::spawn(move || {
        let _ = std::panic::catch_unwind(move || worker::run(handles));
        ALLOW_CLOSE.store(true, Ordering::SeqCst);
        unsafe {
            PostMessageW(handles.main as Hwnd, WM_CLOSE, 0, 0);
        }
    });
    ui::run_window(hwnd);
}
