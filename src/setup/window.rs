//! The setup window: choose Install/Update or Uninstall, where, and for whom.

use crate::detect;
use crate::ffi::*;
use crate::install::{self, Existing, Scope, APP_EXE, APP_NAME, UNINSTALL_EXE};
use crate::process;
use crate::ui::{self, ctl, message_box, set_text, FONT_BOLD, FONT_TITLE, FONT_UI, MUTED_ID_BASE};
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::Mutex;

const ID_MODE_INSTALL: i32 = 300;
const ID_MODE_UNINSTALL: i32 = 301;
const ID_SCOPE_USER: i32 = 302;
const ID_SCOPE_MACHINE: i32 = 303;
const ID_BROWSE: i32 = 304;
const ID_CHK_DESKTOP: i32 = 305;
const ID_CHK_RUN: i32 = 306;
const ID_CHK_GAME: i32 = 307;
const ID_CHK_BACKUPS: i32 = 308;
const ID_PATH: i32 = 320;
const ID_LBL_FOR: i32 = 321;
const ID_LBL_WHERE: i32 = 322;
const ID_LBL_UNINSTALL: i32 = 323;
const ID_NOTE_UNINSTALL: i32 = MUTED_ID_BASE + 3;

const INSTALL_GROUP: [i32; 8] = [ID_SCOPE_USER, ID_SCOPE_MACHINE, ID_BROWSE, ID_CHK_DESKTOP, ID_CHK_RUN, ID_PATH, ID_LBL_FOR, ID_LBL_WHERE];
const UNINSTALL_GROUP: [i32; 4] = [ID_CHK_GAME, ID_CHK_BACKUPS, ID_LBL_UNINSTALL, ID_NOTE_UNINSTALL];

struct State {
    dir: PathBuf,
    /// The user picked a folder, so changing the scope must not replace it.
    custom: bool,
    existing: Option<Existing>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.as_mut().expect("state is set before the window is created"))
}

fn item(hwnd: Hwnd, id: i32) -> Hwnd {
    unsafe { GetDlgItem(hwnd, id) }
}

fn checked(hwnd: Hwnd, id: i32) -> bool {
    unsafe { SendMessageW(item(hwnd, id), BM_GETCHECK, 0, 0) == 1 }
}

fn set_checked(hwnd: Hwnd, id: i32, on: bool) {
    unsafe {
        SendMessageW(item(hwnd, id), BM_SETCHECK, on as usize, 0);
    }
}

fn show(hwnd: Hwnd, ids: &[i32], on: bool) {
    for &id in ids {
        unsafe {
            ShowWindow(item(hwnd, id), if on { SW_SHOW } else { SW_HIDE });
        }
    }
}

fn scope_of(hwnd: Hwnd) -> Scope {
    if checked(hwnd, ID_SCOPE_MACHINE) {
        Scope::Machine
    } else {
        Scope::User
    }
}

fn apply_mode(hwnd: Hwnd) {
    let uninstall = checked(hwnd, ID_MODE_UNINSTALL);
    show(hwnd, &INSTALL_GROUP, !uninstall);
    show(hwnd, &UNINSTALL_GROUP, uninstall);
    let label = if uninstall {
        "Uninstall"
    } else if with_state(|s| s.existing.is_some()) {
        "Update"
    } else {
        "Install"
    };
    set_text(item(hwnd, ID_OK as i32), label);
}

fn warn(hwnd: Hwnd, text: &str) {
    message_box(hwnd, text, MB_OK | MB_ICONWARNING);
}

/// Ask the user to close the running updater until the exe can be replaced.
fn wait_until_closed(hwnd: Hwnd, dir: &std::path::Path) -> bool {
    let exe = dir.join(APP_EXE);
    while install::exe_in_use(&exe) {
        let text = format!("{APP_NAME} is running. Close it, then click Retry.");
        if message_box(hwnd, &text, MB_RETRYCANCEL | MB_ICONWARNING) != IDRETRY {
            return false;
        }
    }
    true
}

fn do_install(hwnd: Hwnd) {
    let scope = scope_of(hwnd);
    let dir = with_state(|s| s.dir.clone());
    if !wait_until_closed(hwnd, &dir) {
        return;
    }
    let (desktop, run) = (checked(hwnd, ID_CHK_DESKTOP), checked(hwnd, ID_CHK_RUN));
    let updating = with_state(|s| s.existing.is_some());

    unsafe {
        EnableWindow(hwnd, 0);
    }
    set_text(item(hwnd, ID_OK as i32), "Working...");
    let result = if scope == Scope::Machine && !process::elevated() {
        match std::env::current_exe() {
            Ok(me) => match process::run_elevated(&me, &format!("/install-elevated machine \"{}\" {}", dir.display(), desktop as u8)) {
                Ok(0) => Ok(()),
                Ok(_) => Err(String::new()), // the helper already showed the problem
                Err(e) => Err(e),
            },
            Err(e) => Err(e.to_string()),
        }
    } else {
        install::perform_install(scope, &dir, desktop)
    };
    unsafe {
        EnableWindow(hwnd, 1);
    }
    apply_mode(hwnd);

    match result {
        Ok(()) => {
            let verb = if updating { "updated" } else { "installed" };
            message_box(hwnd, &format!("{APP_NAME} {} was {verb} in:\n{}", env!("CARGO_PKG_VERSION"), dir.display()), MB_OK);
            if run {
                let _ = std::process::Command::new(dir.join(APP_EXE)).current_dir(&dir).spawn();
            }
            unsafe {
                DestroyWindow(hwnd);
            }
        }
        Err(e) if !e.is_empty() => warn(hwnd, &format!("Setup could not finish:\n\n{e}")),
        Err(_) => {}
    }
}

fn do_uninstall(hwnd: Hwnd) {
    let Some((scope, dir)) = with_state(|s| s.existing.as_ref().map(|e| (e.scope, e.dir.clone()))) else {
        return;
    };
    let (game, backups) = (checked(hwnd, ID_CHK_GAME), checked(hwnd, ID_CHK_BACKUPS));
    let mut text = format!("Uninstall {APP_NAME} from:\n{}\n\nThis also removes its Start Menu shortcuts, its settings and its log.", dir.display());
    text.push_str(if game { "\n\nThe StarStrings files in your Star Citizen folders WILL be removed." } else { "\n\nThe StarStrings files in your Star Citizen folders are kept." });
    text.push_str(if backups { "\nThe archived USER.cfg backups WILL be deleted." } else { "\nThe archived USER.cfg backups are kept." });
    if message_box(hwnd, &text, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) != IDYES {
        return;
    }
    if !wait_until_closed(hwnd, &dir) {
        return;
    }
    match process::start_uninstall(scope, &dir, game, backups) {
        Ok(()) => unsafe {
            DestroyWindow(hwnd); // the uninstaller reports when it is done
        },
        Err(e) => warn(hwnd, &e),
    }
}

fn browse(hwnd: Hwnd) {
    if let Some(p) = detect::pick_folder(hwnd, "Choose where to install StarStrings Updater") {
        // Always a folder of our own, so uninstalling never touches other files.
        let dir = if p.file_name().map(|n| n.eq_ignore_ascii_case(APP_NAME)).unwrap_or(false) { p } else { p.join(APP_NAME) };
        set_text(item(hwnd, ID_PATH), &dir.display().to_string());
        with_state(|s| {
            s.dir = dir;
            s.custom = true;
        });
    }
}

extern "system" fn proc_(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        match msg {
            WM_COMMAND => {
                let id = (wp & 0xFFFF) as i32;
                match id {
                    x if x == ID_OK as i32 => {
                        if checked(hwnd, ID_MODE_UNINSTALL) {
                            do_uninstall(hwnd);
                        } else {
                            do_install(hwnd);
                        }
                    }
                    x if x == ID_CANCEL as i32 => {
                        DestroyWindow(hwnd);
                    }
                    ID_MODE_INSTALL | ID_MODE_UNINSTALL => apply_mode(hwnd),
                    ID_SCOPE_USER | ID_SCOPE_MACHINE => {
                        let scope = scope_of(hwnd);
                        let changed = with_state(|s| {
                            if s.custom || s.existing.is_some() {
                                return None;
                            }
                            s.dir = scope.default_dir();
                            Some(s.dir.display().to_string())
                        });
                        if let Some(p) = changed {
                            set_text(item(hwnd, ID_PATH), &p);
                        }
                    }
                    ID_BROWSE => browse(hwnd),
                    _ => {}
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

pub fn run() {
    // Run from the installed copy (uninstall.exe)? Then this is about removing it.
    let me = std::env::current_exe().unwrap_or_default();
    let named_uninstall = me.file_name().map(|n| n.eq_ignore_ascii_case(UNINSTALL_EXE)).unwrap_or(false);
    let mut existing = install::find_existing();
    if existing.is_none() && named_uninstall {
        if let Some(dir) = me.parent() {
            let machine = std::env::var_os("ProgramFiles").map(PathBuf::from).map(|p| dir.starts_with(p)).unwrap_or(false);
            existing = Some(Existing { scope: if machine { Scope::Machine } else { Scope::User }, dir: dir.to_path_buf(), version: None });
        }
    }
    let scope = existing.as_ref().map(|e| e.scope).unwrap_or(Scope::User);
    let dir = existing.as_ref().map(|e| e.dir.clone()).unwrap_or_else(|| scope.default_dir());
    let subtitle = match existing.as_ref() {
        Some(e) => format!("Version {}   |   installed: {}", env!("CARGO_PKG_VERSION"), e.version.as_deref().unwrap_or("unknown version")),
        None => format!("Version {}", env!("CARGO_PKG_VERSION")),
    };
    let installed = existing.is_some();
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(State { dir: dir.clone(), custom: false, existing });

    let hwnd = ui::create_window("StarStringsSetupWindow", proc_, "StarStrings Updater Setup", 540, 392, false);
    if hwnd.is_null() {
        return;
    }
    ui::icon_ctl(hwnd, 20, 14, 48, 9);
    ctl(hwnd, "STATIC", "StarStrings Updater Setup", SS_NOPREFIX, 80, 12, 440, 28, 10, FONT_TITLE);
    ctl(hwnd, "STATIC", &subtitle, SS_NOPREFIX, 80, 42, 440, 18, MUTED_ID_BASE + 1, FONT_UI);

    ctl(hwnd, "BUTTON", if installed { "Update" } else { "Install" }, WS_TABSTOP | WS_GROUP | BS_AUTORADIOBUTTON, 20, 82, 200, 22, ID_MODE_INSTALL, FONT_BOLD);
    ctl(hwnd, "BUTTON", "Uninstall", WS_TABSTOP | BS_AUTORADIOBUTTON, 240, 82, 200, 22, ID_MODE_UNINSTALL, FONT_BOLD);

    // Install / update
    ctl(hwnd, "STATIC", "Install for:", SS_NOPREFIX, 20, 120, 400, 18, ID_LBL_FOR, FONT_UI);
    ctl(hwnd, "BUTTON", "Only me (no administrator permission needed)", WS_TABSTOP | WS_GROUP | BS_AUTORADIOBUTTON, 20, 142, 500, 22, ID_SCOPE_USER, FONT_UI);
    ctl(hwnd, "BUTTON", "All users on this PC (asks for administrator permission)", WS_TABSTOP | BS_AUTORADIOBUTTON, 20, 166, 500, 22, ID_SCOPE_MACHINE, FONT_UI);
    ctl(hwnd, "STATIC", "Install location:", SS_NOPREFIX, 20, 202, 400, 18, ID_LBL_WHERE, FONT_UI);
    ctl(hwnd, "STATIC", &dir.display().to_string(), SS_NOPREFIX, 20, 224, 400, 36, ID_PATH, FONT_UI);
    ctl(hwnd, "BUTTON", "Browse...", WS_TABSTOP | BS_PUSHBUTTON, 430, 220, 90, 28, ID_BROWSE, FONT_UI);
    ctl(hwnd, "BUTTON", "Create a desktop shortcut", WS_TABSTOP | BS_AUTOCHECKBOX, 20, 268, 500, 22, ID_CHK_DESKTOP, FONT_UI);
    ctl(hwnd, "BUTTON", "Run StarStrings Updater when finished", WS_TABSTOP | BS_AUTOCHECKBOX, 20, 294, 500, 22, ID_CHK_RUN, FONT_UI);

    // Uninstall
    ctl(hwnd, "STATIC", "This removes StarStrings Updater, its Start Menu shortcuts, its settings and its log from this PC.", SS_NOPREFIX, 20, 122, 500, 36, ID_LBL_UNINSTALL, FONT_UI);
    ctl(hwnd, "BUTTON", "Also remove the StarStrings files from my Star Citizen folders", WS_TABSTOP | BS_AUTOCHECKBOX, 20, 168, 500, 22, ID_CHK_GAME, FONT_UI);
    ctl(hwnd, "BUTTON", "Also delete my archived USER.cfg backups", WS_TABSTOP | BS_AUTOCHECKBOX, 20, 194, 500, 22, ID_CHK_BACKUPS, FONT_UI);
    ctl(hwnd, "STATIC", "Both are left in place unless ticked.", SS_NOPREFIX, 40, 220, 480, 18, ID_NOTE_UNINSTALL, FONT_UI);

    ctl(hwnd, "BUTTON", "", WS_TABSTOP | BS_DEFPUSHBUTTON, 290, 346, 150, 30, ID_OK as i32, FONT_UI);
    ctl(hwnd, "BUTTON", "Close", WS_TABSTOP | BS_PUSHBUTTON, 450, 346, 70, 30, ID_CANCEL as i32, FONT_UI);

    set_checked(hwnd, ID_CHK_RUN, true);
    set_checked(hwnd, ID_SCOPE_USER, scope == Scope::User);
    set_checked(hwnd, ID_SCOPE_MACHINE, scope == Scope::Machine);
    set_checked(hwnd, ID_MODE_INSTALL, !(named_uninstall && installed));
    set_checked(hwnd, ID_MODE_UNINSTALL, named_uninstall && installed);
    unsafe {
        if installed {
            // An existing install keeps its scope and folder, so there is never a second copy.
            for id in [ID_SCOPE_USER, ID_SCOPE_MACHINE, ID_BROWSE] {
                EnableWindow(item(hwnd, id), 0);
            }
        } else {
            EnableWindow(item(hwnd, ID_MODE_UNINSTALL), 0);
        }
    }
    apply_mode(hwnd);
    ui::run_window(hwnd);
    let _ = null_mut::<u8>();
}
