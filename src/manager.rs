//! The settings window (hold Shift while starting): per-environment
//! Enable/Disable/Uninstall/Browse, plus the launch and USER.cfg options.
//! Changes are kept in a [`Draft`] until the user saves them (Save, or Update,
//! which saves first); Close drops them. Only Uninstall acts right away, after
//! its own confirmation.

use crate::config::{Config, DEFAULT_LAUNCHER, MAX_BACKUPS_LIMIT};
use crate::detect;
use crate::env::{Env, ENVS};
use crate::ffi::*;
use crate::log::format_date;
use crate::ui::{self, ctl, message_box, set_text, FONT_BOLD, FONT_TITLE, FONT_UI, MUTED_ID_BASE};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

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
const ID_SAVE: i32 = 205;
const ID_LAUNCHER_PATH: i32 = MUTED_ID_BASE + 3;
const ID_PATH_BASE: i32 = MUTED_ID_BASE + 10; // + env index (muted)

// Layout, in 96-dpi units. Everything below the environment rows is placed
// relative to them, so the window follows the number of environments.
const WIN_W: i32 = 700;
const ROWS_TOP: i32 = 76;
const ROW_H: i32 = 62;
const OPTIONS_H: i32 = 194; // everything below the rows

static RUN_AFTER: AtomicBool = AtomicBool::new(false);
static DRAFT: Mutex<Option<Draft>> = Mutex::new(None);

#[derive(Clone, PartialEq)]
struct EnvDraft {
    path: Option<PathBuf>,
    enabled: bool,
}

/// The settings as the window shows them, which may not be saved yet.
#[derive(Clone, PartialEq)]
struct Draft {
    envs: Vec<EnvDraft>, // in `ENVS` order
    launcher: String,
    launch: bool,
    manage_user_cfg: Option<bool>, // None: ask on the next run
    max_backups: u32,
}

impl Draft {
    /// The settings as they are saved now.
    fn saved() -> Draft {
        let root = Config::root();
        Draft {
            envs: Env::all().iter().map(|e| EnvDraft { path: e.path(), enabled: e.enabled() }).collect(),
            launcher: root.launcher(),
            launch: root.bool_or("launch_after_run", true),
            manage_user_cfg: root.get_dword("manage_user_cfg").map(|v| v != 0),
            max_backups: root.max_backups() as u32,
        }
    }

    /// Save what differs from the saved settings. Enabling and disabling also
    /// rename the installed files, which can fail; the rest is still saved.
    fn save(&self) -> Result<(), String> {
        let (old, root) = (Draft::saved(), Config::root());
        if self.launcher != old.launcher {
            root.set_str("rsi_launcher_exe", &self.launcher);
        }
        if self.launch != old.launch {
            root.set_dword("launch_after_run", self.launch as u32);
        }
        if self.manage_user_cfg != old.manage_user_cfg {
            match self.manage_user_cfg {
                Some(on) => root.set_dword("manage_user_cfg", on as u32),
                None => root.delete("manage_user_cfg"),
            }
        }
        if self.max_backups != old.max_backups {
            root.set_dword("max_user_cfg_backups", self.max_backups);
        }
        let mut errors = Vec::new();
        for ((e, new), old) in Env::all().iter().zip(&self.envs).zip(&old.envs) {
            // The folder first: enabling and disabling work in the new one.
            if let Some(p) = new.path.as_ref().filter(|_| new.path != old.path) {
                e.set_path(p);
            }
            if new.enabled != old.enabled {
                if let Err(m) = if new.enabled { e.enable() } else { e.disable() } {
                    errors.push(format!("{}: {m}", e.name));
                }
            }
        }
        if errors.is_empty() { Ok(()) } else { Err(errors.join("\n\n")) }
    }
}

/// A copy of the draft, so that nothing stays locked while a dialog is open or
/// a control sends a notification.
fn draft() -> Draft {
    DRAFT.lock().unwrap().clone().unwrap_or_else(Draft::saved)
}

fn edit_draft(change: impl FnOnce(&mut Draft)) {
    if let Some(d) = DRAFT.lock().unwrap().as_mut() {
        change(d);
    }
}

fn item(hwnd: Hwnd, id: i32) -> Hwnd {
    unsafe { GetDlgItem(hwnd, id) }
}

fn row_id(i: usize, off: i32) -> i32 {
    ROW_BASE + 10 * i as i32 + off
}

fn warn(hwnd: Hwnd, text: &str) {
    message_box(hwnd, text, MB_OK | MB_ICONWARNING);
}

/// Save the draft. On failure, tell the user and return false.
fn save(hwnd: Hwnd) -> bool {
    let result = draft().save();
    if let Err(m) = &result {
        warn(hwnd, &format!("Not everything could be saved.\n\n{m}"));
    }
    refresh(hwnd);
    result.is_ok()
}

/// Save can be clicked only while there is something to save.
fn refresh_save(hwnd: Hwnd) {
    let unsaved = draft() != Draft::saved();
    unsafe {
        // Disabling the focused button would leave the keyboard with no focus.
        if !unsaved && GetFocus() == item(hwnd, ID_SAVE) {
            SetFocus(item(hwnd, ID_CANCEL as i32));
        }
        EnableWindow(item(hwnd, ID_SAVE), unsaved as i32);
    }
}

fn refresh(hwnd: Hwnd) {
    let d = draft();
    for (i, name) in ENVS.iter().enumerate() {
        let e = Env::open(name);
        let (enabled, installed) = (d.envs[i].enabled, e.is_installed());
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
        let path = match &d.envs[i].path {
            Some(p) => p.display().to_string(),
            None => "Folder not set - click Browse...".to_string(),
        };
        set_text(item(hwnd, ID_PATH_BASE + i as i32), &path);
        set_text(item(hwnd, row_id(i, OFF_TOGGLE)), if enabled { "Disable" } else { "Enable" });
        unsafe {
            EnableWindow(item(hwnd, row_id(i, OFF_UNINSTALL)), installed as i32);
        }
    }
    let exe = d.launcher;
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
    set_text(item(hwnd, ID_OK as i32), if d.launch { "Update && Launch" } else { "Update" });
    refresh_save(hwnd);
}

fn browse(hwnd: Hwnd, i: usize) {
    let name = ENVS[i];
    if let Some(p) = detect::pick_folder(hwnd, &format!("Select your Star Citizen {name} folder")) {
        edit_draft(|d| d.envs[i].path = Some(detect::normalize(p, name)));
    }
}

fn browse_launcher(hwnd: Hwnd) {
    let current = draft().launcher;
    let Some(p) = detect::pick_program(hwnd, "Select RSI Launcher.exe", Path::new(&current).parent()) else {
        return;
    };
    // Choosing the updater itself would make it start itself again on every run.
    if std::env::current_exe().and_then(|me| me.canonicalize()).ok() == p.canonicalize().ok() {
        warn(hwnd, "That is the StarStrings Updater. Please select RSI Launcher.exe instead.");
        return;
    }
    edit_draft(|d| d.launcher = p.to_string_lossy().into_owned());
}

fn toggle(hwnd: Hwnd, i: usize) {
    let (d, name) = (draft(), ENVS[i]);
    let on = !d.envs[i].enabled;
    let mut path = d.envs[i].path.clone();
    if on && path.is_none() {
        path = detect::find(name, d.envs.iter().filter_map(|e| e.path.as_deref())).or_else(|| {
            let picked = detect::pick_folder(hwnd, &format!("Select your Star Citizen {name} folder"))?;
            Some(detect::normalize(picked, name))
        });
        if path.is_none() {
            return;
        }
    }
    edit_draft(|d| d.envs[i] = EnvDraft { path, enabled: on });
}

fn uninstall(hwnd: Hwnd, i: usize) {
    let e = Env::open(ENVS[i]);
    if draft().envs[i].path != e.path() {
        // The window shows another folder than the one that would be cleaned.
        warn(hwnd, &format!("The new {} folder is not saved yet. Click Save first, then Uninstall.", e.name));
        return;
    }
    let where_ = e.path().map(|p| p.display().to_string()).unwrap_or_else(|| e.name.to_string());
    let text = format!(
        "Remove StarStrings from {}?\n\nThis deletes the localization files the updater installed in:\n{where_}\n\nYour USER.cfg is not changed. The updater will stop updating {} until you enable it again.",
        e.name, e.name
    );
    if message_box(hwnd, &text, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES {
        match e.uninstall() {
            Ok(()) => edit_draft(|d| d.envs[i].enabled = false),
            Err(m) => warn(hwnd, &m),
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
                    } else if save(hwnd) {
                        RUN_AFTER.store(true, Ordering::SeqCst);
                        DestroyWindow(hwnd);
                    }
                } else if id == ID_EDIT_BACKUPS {
                    if code == EN_CHANGE {
                        let mut buf = [0u16; 8];
                        let n = GetWindowTextW(item(hwnd, ID_EDIT_BACKUPS), buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
                        if let Ok(v) = String::from_utf16_lossy(&buf[..n]).trim().parse::<u32>() {
                            if (1..=MAX_BACKUPS_LIMIT).contains(&v) {
                                edit_draft(|d| d.max_backups = v);
                                refresh_save(hwnd);
                            }
                        }
                    } else if code == EN_KILLFOCUS {
                        // Show the value that will be saved (fixes empty or out-of-range text).
                        set_text(item(hwnd, ID_EDIT_BACKUPS), &draft().max_backups.to_string());
                    }
                } else if id == ID_SAVE {
                    save(hwnd);
                } else if id == ID_CANCEL as i32 {
                    DestroyWindow(hwnd);
                } else if id == ID_CHK_LAUNCH {
                    let on = SendMessageW(item(hwnd, ID_CHK_LAUNCH), BM_GETCHECK, 0, 0) == 1;
                    edit_draft(|d| d.launch = on);
                    refresh(hwnd);
                } else if id == ID_LAUNCHER_BROWSE {
                    browse_launcher(hwnd);
                    refresh(hwnd);
                } else if id == ID_LAUNCHER_DEFAULT {
                    edit_draft(|d| d.launcher = DEFAULT_LAUNCHER.to_string());
                    refresh(hwnd);
                } else if id == ID_CHK_USERCFG {
                    let choice = match SendMessageW(item(hwnd, ID_CHK_USERCFG), BM_GETCHECK, 0, 0) {
                        1 => Some(true),
                        0 => Some(false),
                        _ => None, // undecided: ask on the next run
                    };
                    edit_draft(|d| d.manage_user_cfg = choice);
                    refresh_save(hwnd);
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

/// Show the settings window. Returns true if the user chose "Update & Launch"
/// (or "Update"); the settings are saved by then.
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
    let saved = Draft::saved();
    *DRAFT.lock().unwrap() = Some(saved.clone());

    let options = ROWS_TOP + ROW_H * ENVS.len() as i32; // top of the options below the rows
    let hwnd = ui::create_window("StarStringsSettingsWindow", proc_, "StarStrings Updater - Settings", WIN_W, options + OPTIONS_H, false);
    if hwnd.is_null() {
        return false;
    }
    ui::icon_ctl(hwnd, 20, 14, 48, 9);
    ctl(hwnd, "STATIC", "Settings", SS_NOPREFIX, 80, 12, 500, 28, 10, FONT_TITLE);
    ctl(hwnd, "STATIC", "Changes take effect when you save or update. Uninstall happens right away.", SS_NOPREFIX, 80, 42, 500, 18, MUTED_ID_BASE + 1, FONT_UI);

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
    let usercfg_state = match saved.manage_user_cfg {
        Some(false) => 0,
        Some(true) => 1,
        None => 2,
    };
    unsafe {
        SendMessageW(launch, BM_SETCHECK, saved.launch as usize, 0);
        SendMessageW(usercfg, BM_SETCHECK, usercfg_state, 0);
    }

    ctl(hwnd, "STATIC", "USER.cfg backups to keep (older ones are archived):", SS_NOPREFIX, 20, options + 120, 400, 22, 11, FONT_UI);
    let edit = ctl(
        hwnd, "EDIT", &saved.max_backups.to_string(),
        WS_TABSTOP | WS_BORDER | ES_NUMBER | ES_CENTER | ES_AUTOHSCROLL, 430, options + 117, 52, 26, ID_EDIT_BACKUPS, FONT_UI,
    );
    unsafe {
        SendMessageW(edit, EM_LIMITTEXT, 2, 0);
    }

    ctl(hwnd, "BUTTON", "Update && Launch", WS_TABSTOP | BS_DEFPUSHBUTTON, 294, options + 150, 150, 30, ID_OK as i32, FONT_UI);
    ctl(hwnd, "STATIC", "|", SS_NOPREFIX, 455, options + 156, 6, 18, MUTED_ID_BASE + 4, FONT_UI);
    ctl(hwnd, "BUTTON", "Save", WS_TABSTOP | BS_PUSHBUTTON, 470, options + 150, 100, 30, ID_SAVE, FONT_UI);
    ctl(hwnd, "BUTTON", "Close", WS_TABSTOP | BS_PUSHBUTTON, 580, options + 150, 100, 30, ID_CANCEL as i32, FONT_UI);

    refresh(hwnd);
    ui::run_window(hwnd);
    RUN_AFTER.load(Ordering::SeqCst)
}
