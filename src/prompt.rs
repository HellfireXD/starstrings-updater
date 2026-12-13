//! The "manage USER.cfg?" question, with a "Remember this choice" checkbox.

use crate::config::Config;
use crate::ffi::*;
use crate::ui::{self, ctl, Ui, FONT_UI};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};

const ID_YES: usize = ID_OK;
const ID_NO: usize = ID_CANCEL;
const ID_REMEMBER: i32 = 3;

static RESULT: AtomicI32 = AtomicI32::new(-1);
static REMEMBER: AtomicBool = AtomicBool::new(false);
static CHECK: AtomicUsize = AtomicUsize::new(0);

extern "system" fn proc_(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        match msg {
            WM_COMMAND => {
                let id = wp & 0xFFFF;
                if id == ID_YES || id == ID_NO {
                    let chk = CHECK.load(Ordering::SeqCst) as Hwnd;
                    REMEMBER.store(SendMessageW(chk, BM_GETCHECK, 0, 0) == 1, Ordering::SeqCst);
                    RESULT.store((id == ID_YES) as i32, Ordering::SeqCst);
                    DestroyWindow(hwnd);
                }
                0
            }
            DM_GETDEFID => ((DC_HASDEFID << 16) | ID_YES) as isize,
            // Closing with the X counts as "No" for this run and is never remembered.
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            // Runs on the worker thread, so this ends the dialog's own message loop.
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => ui::default_proc(hwnd, msg, wp, lp),
        }
    }
}

/// Returns `(yes, remember)`. Runs its own message loop on the calling thread.
fn ask() -> (bool, bool) {
    RESULT.store(-1, Ordering::SeqCst);
    REMEMBER.store(false, Ordering::SeqCst);
    let hwnd = ui::create_window("StarStringsPromptWindow", proc_, "StarStrings Updater", 440, 176, true);
    if hwnd.is_null() {
        return (false, false);
    }
    ui::icon_ctl(hwnd, 20, 20, 48, 9);
    ctl(
        hwnd, "STATIC",
        "Set g_language = english in USER.cfg?\n\nStarStrings needs this line in each Star Citizen folder. Only that one line is changed; the rest of your USER.cfg is left as it is.",
        SS_NOPREFIX, 84, 18, 340, 78, 10, FONT_UI,
    );
    let chk = ctl(hwnd, "BUTTON", "Remember this choice", WS_TABSTOP | BS_AUTOCHECKBOX, 84, 104, 340, 22, ID_REMEMBER, FONT_UI);
    CHECK.store(chk as usize, Ordering::SeqCst);
    ctl(hwnd, "BUTTON", "Yes", WS_TABSTOP | BS_DEFPUSHBUTTON, 244, 136, 85, 28, ID_YES as i32, FONT_UI);
    ctl(hwnd, "BUTTON", "No", WS_TABSTOP | BS_PUSHBUTTON, 339, 136, 85, 28, ID_NO as i32, FONT_UI);
    ui::run_window(hwnd);
    (RESULT.load(Ordering::SeqCst) == 1, REMEMBER.load(Ordering::SeqCst))
}

/// Whether to manage USER.cfg: the saved choice if there is one, otherwise ask.
pub fn decide_user_cfg(ui: Ui, root: &Config) -> bool {
    if let Some(v) = root.get_dword("manage_user_cfg") {
        return v != 0;
    }
    ui::set_status(ui, "Waiting for your choice about USER.cfg...", -1);
    let (yes, remember) = ask();
    if remember {
        root.set_dword("manage_user_cfg", yes as u32);
    }
    yes
}
