//! The settings window (hold Shift while starting): per-environment
//! Enable/Disable/Uninstall/Browse, plus the launch and USER.cfg options.
//! Changes are saved as they are made.

use crate::config::{Config, DEFAULT_LAUNCHER, MAX_BACKUPS_LIMIT};
use crate::detect;
use crate::env::{Env, ENVS};
use crate::ffi::*;
use crate::log::format_date;
use crate::ui::{self, ctl, message_box, set_text, FONT_BOLD, FONT_TITLE, FONT_UI, MUTED_ID_BASE};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

const ROW_BASE: i32 = 100; // + 10 * env index
const OFF_NAME: i32 = 0;
const OFF_STATE: i32 = 1;
const OFF_BROWSE: i32 = 2;
const OFF_TOGGLE: i32 = 3;
const OFF_UNINSTALL: i32 = 4;
const ID_CHK_LAUNCH: i32 = 200;
const ID_CHK_USERCFG: i32 = 201;
const ID_EDIT_BACKUPS: i32 = 202;
const ID_LAUNCHER_BROWSE: i32 = 203;
const ID_LAUNCHER_DEFAULT: i32 = 204;
const ID_LAUNCHER_PATH: i32 = MUTED_ID_BASE + 3;
const ID_PATH_BASE: i32 = MUTED_ID_BASE + 10; // + env index (muted)

// Layout, in 96-dpi units. Everything below the environment rows is placed
// relative to them, so the window follows the number of environments.
const WIN_W: i32 = 700;
const ROWS_TOP: i32 = 76;
const ROW_H: i32 = 62;
const OPTIONS_H: i32 = 194; // everything below the rows

static RUN_AFTER: AtomicBool = AtomicBool::new(false);

fn item(hwnd: Hwnd, id: i32) -> Hwnd {
    unsafe { GetDlgItem(hwnd, id) }
}

fn row_id(i: usize, off: i32) -> i32 {
    ROW_BASE + 10 * i as i32 + off
}

fn warn(hwnd: Hwnd, text: &str) {
    message_box(hwnd, text, MB_OK | MB_ICONWARNING);
}

fn refresh(hwnd: Hwnd) {
    for (i, name) in ENVS.iter().enumerate() {
        let e = Env::open(name);
        let (enabled, installed) = (e.enabled(), e.is_installed());
        let release = e.s("installed_release");
        let version = if release.is_empty() { "unknown version".to_string() } else { release };
        let date = e.s("installed_on_unix").parse::<i64>().map(format_date).unwrap_or_default();
        let when = if date.is_empty() { String::new() } else { format!(" on {date}") };
        let state = match (enabled, installed) {
            (true, true) => format!("\u{25CF}  Enabled   -   installed: {version}{when}"),
            (true, false) => "\u{25CF}  Enabled   -   not installed yet (installs on the next update)".to_string(),
            (false, true) => format!("\u{25CB}  Disabled   -   {version}{when} (files kept, localization off)"),
            (false, false) => "\u{25CB}  Disabled   -   not installed".to_string(),
        };
        set_text(item(hwnd, row_id(i, OFF_STATE)), &state);
        let path = match e.path() {
            Some(p) => p.display().to_string(),
            None => "Folder not set - click Browse...".to_string(),
        };
        set_text(item(hwnd, ID_PATH_BASE + i as i32), &path);
        set_text(item(hwnd, row_id(i, OFF_TOGGLE)), if enabled { "Disable" } else { "Enable" });
        unsafe {
            EnableWindow(item(hwnd, row_id(i, OFF_UNINSTALL)), installed as i32);
        }
    }
    let exe = Config::root().launcher();
    let missing = if Path::new(&exe).is_file() { "" } else { "Not found: " };
    set_text(item(hwnd, ID_LAUNCHER_PATH), &format!("{missing}{exe}"));
    let custom = !exe.eq_ignore_ascii_case(DEFAULT_LAUNCHER);
    unsafe {
        // Disabling the focused button would leave the keyboard with no focus.
        if !custom && GetFocus() == item(hwnd, ID_LAUNCHER_DEFAULT) {
            SetFocus(item(hwnd, ID_LAUNCHER_BROWSE));
        }
        EnableWindow(item(hwnd, ID_LAUNCHER_DEFAULT), custom as i32);
    }
    let launch = unsafe { SendMessageW(item(hwnd, ID_CHK_LAUNCH), BM_GETCHECK, 0, 0) } == 1;
    set_text(item(hwnd, ID_OK as i32), if launch { "Update && Launch" } else { "Update" });
}

fn browse(hwnd: Hwnd, i: usize) {
    let name = ENVS[i];
    if let Some(p) = detect::pick_folder(hwnd, &format!("Select your Star Citizen {name} folder")) {
        Env::open(name).set_path(&detect::normalize(p, name));
    }
}

fn browse_launcher(hwnd: Hwnd) {
    let root = Config::root();
    let current = root.launcher();
    let Some(p) = detect::pick_program(hwnd, "Select RSI Launcher.exe", Path::new(&current).parent()) else {
        return;
    };
    // Choosing the updater itself would make it start itself again on every run.
    if std::env::current_exe().and_then(|me| me.canonicalize()).ok() == p.canonicalize().ok() {
        warn(hwnd, "That is the StarStrings Updater. Please select RSI Launcher.exe instead.");
        return;
    }
    root.set_str("rsi_launcher_exe", &p.to_string_lossy());
}

fn toggle(hwnd: Hwnd, i: usize) {
    let e = Env::open(ENVS[i]);
    if e.enabled() {
        if let Err(m) = e.disable() {
            warn(hwnd, &m);
        }
        return;
    }
    if e.path().is_none() {
        let all = Env::all();
        let found = detect::locate(&e, &all).or_else(|| {
            let picked = detect::pick_folder(hwnd, &format!("Select your Star Citizen {} folder", e.name))?;
            let p = detect::normalize(picked, e.name);
            e.set_path(&p);
            Some(p)
        });
        if found.is_none() {
            return;
        }
    }
    if let Err(m) = e.enable() {
        warn(hwnd, &m);
    }
}

fn uninstall(hwnd: Hwnd, i: usize) {
    let e = Env::open(ENVS[i]);
    let where_ = e.path().map(|p| p.display().to_string()).unwrap_or_else(|| e.name.to_string());
    let text = format!(
        "Remove StarStrings from {}?\n\nThis deletes the localization files the updater installed in:\n{where_}\n\nYour USER.cfg is not changed. The updater will stop updating {} until you enable it again.",
        e.name, e.name
    );
    if message_box(hwnd, &text, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES {
        if let Err(m) = e.uninstall() {
            warn(hwnd, &m);
        }
    }
}

extern "system" fn proc_(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        match msg {
            WM_COMMAND => {
                let id = (wp & 0xFFFF) as i32;
                let code = (wp >> 16) & 0xFFFF;
                if id == ID_OK as i32 {
                    // Enter inside the number box should just finish editing, not start the update.
                    if GetFocus() == item(hwnd, ID_EDIT_BACKUPS) {
                        SetFocus(item(hwnd, ID_OK as i32));
                    } else {
                        RUN_AFTER.store(true, Ordering::SeqCst);
                        DestroyWindow(hwnd);
                    }
                } else if id == ID_EDIT_BACKUPS {
                    if code == EN_CHANGE {
                        let mut buf = [0u16; 8];
                        let n = GetWindowTextW(item(hwnd, ID_EDIT_BACKUPS), buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
                        if let Ok(v) = String::from_utf16_lossy(&buf[..n]).trim().parse::<u32>() {
                            if (1..=MAX_BACKUPS_LIMIT).contains(&v) {
                                Config::root().set_dword("max_user_cfg_backups", v);
                            }
                        }
                    } else if code == EN_KILLFOCUS {
                        // Show the value that is actually saved (fixes empty or out-of-range text).
                        set_text(item(hwnd, ID_EDIT_BACKUPS), &Config::root().max_backups().to_string());
                    }
                } else if id == ID_CANCEL as i32 {
                    DestroyWindow(hwnd);
                } else if id == ID_CHK_LAUNCH {
                    let on = SendMessageW(item(hwnd, ID_CHK_LAUNCH), BM_GETCHECK, 0, 0) == 1;
                    Config::root().set_dword("launch_after_run", on as u32);
                    refresh(hwnd);
                } else if id == ID_LAUNCHER_BROWSE {
                    browse_launcher(hwnd);
                    refresh(hwnd);
                } else if id == ID_LAUNCHER_DEFAULT {
                    Config::root().set_str("rsi_launcher_exe", DEFAULT_LAUNCHER);
                    refresh(hwnd);
                } else if id == ID_CHK_USERCFG {
                    let root = Config::root();
                    match SendMessageW(item(hwnd, ID_CHK_USERCFG), BM_GETCHECK, 0, 0) {
                        1 => root.set_dword("manage_user_cfg", 1),
                        0 => root.set_dword("manage_user_cfg", 0),
                        _ => root.delete("manage_user_cfg"), // undecided: ask on the next run
                    }
                } else {
                    for i in 0..ENVS.len() {
                        if id == row_id(i, OFF_BROWSE) {
                            browse(hwnd, i);
                        } else if id == row_id(i, OFF_TOGGLE) {
                            toggle(hwnd, i);
                        } else if id == row_id(i, OFF_UNINSTALL) {
                            uninstall(hwnd, i);
                        } else {
                            continue;
                        }
                        refresh(hwnd);
                    }
                }
                0
            }
            DM_GETDEFID => ((DC_HASDEFID << 16) | ID_OK) as isize,
            WM_CLOSE => {
                DestroyWindow(hwnd);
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

/// Show the settings window. Returns true if the user chose "Update && Launch".
pub fn run() -> bool {
    RUN_AFTER.store(false, Ordering::SeqCst);
    let root = Config::root();
    root.init_defaults();
    let envs = Env::all();
    crate::env::migrate_legacy(&root, &envs[0]);
    for e in &envs {
        e.init_defaults();
        detect::locate(e, &envs); // show folders that can be found automatically
    }

    let options = ROWS_TOP + ROW_H * ENVS.len() as i32; // top of the options below the rows
    let hwnd = ui::create_window("StarStringsSettingsWindow", proc_, "StarStrings Updater - Settings", WIN_W, options + OPTIONS_H, false);
    if hwnd.is_null() {
        return false;
    }
    ui::icon_ctl(hwnd, 20, 14, 48, 9);
    ctl(hwnd, "STATIC", "Settings", SS_NOPREFIX, 80, 12, 500, 28, 10, FONT_TITLE);
    ctl(hwnd, "STATIC", "Changes are saved as you make them.", SS_NOPREFIX, 80, 42, 500, 18, MUTED_ID_BASE + 1, FONT_UI);

    for (i, name) in ENVS.iter().enumerate() {
        // Line 1: name and state. Line 2: folder, with the buttons on the right.
        let y = ROWS_TOP + ROW_H * i as i32;
        ctl(hwnd, "STATIC", name, SS_NOPREFIX, 20, y, 60, 20, row_id(i, OFF_NAME), FONT_BOLD);
        ctl(hwnd, "STATIC", "", SS_NOPREFIX, 84, y, 596, 20, row_id(i, OFF_STATE), FONT_UI);
        ctl(hwnd, "STATIC", "", SS_NOPREFIX | SS_PATHELLIPSIS, 84, y + 27, 350, 18, ID_PATH_BASE + i as i32, FONT_UI);
        ctl(hwnd, "BUTTON", "Browse...", WS_TABSTOP | BS_PUSHBUTTON, 440, y + 22, 76, 28, row_id(i, OFF_BROWSE), FONT_UI);
        ctl(hwnd, "BUTTON", "", WS_TABSTOP | BS_PUSHBUTTON, 522, y + 22, 76, 28, row_id(i, OFF_TOGGLE), FONT_UI);
        ctl(hwnd, "BUTTON", "Uninstall", WS_TABSTOP | BS_PUSHBUTTON, 604, y + 22, 76, 28, row_id(i, OFF_UNINSTALL), FONT_UI);
    }

    let launch = ctl(hwnd, "BUTTON", "Launch the RSI Launcher after updating", WS_TABSTOP | BS_AUTOCHECKBOX, 20, options + 8, 480, 22, ID_CHK_LAUNCH, FONT_UI);
    ctl(hwnd, "STATIC", "", SS_NOPREFIX | SS_PATHELLIPSIS, 40, options + 35, 470, 18, ID_LAUNCHER_PATH, FONT_UI);
    ctl(hwnd, "BUTTON", "Browse...", WS_TABSTOP | BS_PUSHBUTTON, 516, options + 30, 76, 28, ID_LAUNCHER_BROWSE, FONT_UI);
    ctl(hwnd, "BUTTON", "Use default", WS_TABSTOP | BS_PUSHBUTTON, 598, options + 30, 82, 28, ID_LAUNCHER_DEFAULT, FONT_UI);
    let usercfg = ctl(hwnd, "BUTTON", "Set g_language = english in USER.cfg (only that line is changed)", WS_TABSTOP | BS_AUTO3STATE, 20, options + 64, 660, 22, ID_CHK_USERCFG, FONT_UI);
    ctl(hwnd, "STATIC", "A filled box on the USER.cfg option means \"ask me on the next update\".", SS_NOPREFIX, 40, options + 88, 640, 18, MUTED_ID_BASE + 2, FONT_UI);
    let launch_on = root.bool_or("launch_after_run", true);
    let usercfg_state = match root.get_dword("manage_user_cfg") {
        Some(0) => 0,
        Some(_) => 1,
        None => 2,
    };
    unsafe {
        SendMessageW(launch, BM_SETCHECK, launch_on as usize, 0);
        SendMessageW(usercfg, BM_SETCHECK, usercfg_state, 0);
    }

    ctl(hwnd, "STATIC", "USER.cfg backups to keep (older ones are archived):", SS_NOPREFIX, 20, options + 120, 400, 22, 11, FONT_UI);
    let edit = ctl(
        hwnd, "EDIT", &root.max_backups().to_string(),
        WS_TABSTOP | WS_BORDER | ES_NUMBER | ES_CENTER | ES_AUTOHSCROLL, 430, options + 117, 52, 26, ID_EDIT_BACKUPS, FONT_UI,
    );
    unsafe {
        SendMessageW(edit, EM_LIMITTEXT, 2, 0);
    }

    ctl(hwnd, "BUTTON", "Update && Launch", WS_TABSTOP | BS_DEFPUSHBUTTON, 420, options + 150, 150, 30, ID_OK as i32, FONT_UI);
    ctl(hwnd, "BUTTON", "Close", WS_TABSTOP | BS_PUSHBUTTON, 580, options + 150, 100, 30, ID_CANCEL as i32, FONT_UI);

    refresh(hwnd);
    ui::run_window(hwnd);
    RUN_AFTER.load(Ordering::SeqCst)
}
