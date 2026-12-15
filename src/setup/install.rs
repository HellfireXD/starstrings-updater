//! What installing and uninstalling actually do: copy files, shortcuts and
//! the "Apps & features" registry entry; and the reverse.

use crate::config::{Config, HKCU, HKLM, ROOT};
use crate::env::{Env, ENVS};
use crate::ffi::*;
use crate::log::local_date_compact;
use crate::shortcut;
use crate::usercfg;
use crate::util::io_err;
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

pub const APP_NAME: &str = "StarStrings Updater";
pub const APP_EXE: &str = "starstrings-updater.exe";
pub const UNINSTALL_EXE: &str = "uninstall.exe";
pub const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\StarStringsUpdater";
const REPO_URL: &str = "https://github.com/HellfireXD/starstrings-updater";

/// The updater itself, embedded at build time (see build.rs).
static PAYLOAD: &[u8] = include_bytes!(env!("UPDATER_EXE"));

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    User,
    Machine,
}

impl Scope {
    pub fn arg(self) -> &'static str {
        match self {
            Scope::User => "user",
            Scope::Machine => "machine",
        }
    }

    /// Registry root for the "Apps & features" entry.
    fn reg_root(self) -> isize {
        match self {
            Scope::User => HKCU,
            Scope::Machine => HKLM,
        }
    }

    pub fn default_dir(self) -> PathBuf {
        match self {
            Scope::User => std::env::var_os("LOCALAPPDATA")
                .map(|p| PathBuf::from(p).join("Programs"))
                .unwrap_or_else(|| PathBuf::from("C:\\Users\\Public\\Programs"))
                .join(APP_NAME),
            Scope::Machine => std::env::var_os("ProgramW6432")
                .or_else(|| std::env::var_os("ProgramFiles"))
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("C:\\Program Files"))
                .join(APP_NAME),
        }
    }

    fn programs_dir(self) -> Option<PathBuf> {
        known_folder(if self == Scope::User { 0x02 } else { 0x17 }) // CSIDL_PROGRAMS / CSIDL_COMMON_PROGRAMS
    }

    fn desktop_dir(self) -> Option<PathBuf> {
        known_folder(if self == Scope::User { 0x10 } else { 0x19 }) // CSIDL_DESKTOPDIRECTORY / CSIDL_COMMON_DESKTOPDIRECTORY
    }
}

fn known_folder(csidl: i32) -> Option<PathBuf> {
    let mut buf = [0u16; 520];
    let hr = unsafe { SHGetFolderPathW(null_mut(), csidl, null_mut(), 0, buf.as_mut_ptr()) };
    if hr != 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

/// An install found through its "Apps & features" entry.
pub struct Existing {
    pub scope: Scope,
    pub dir: PathBuf,
    pub version: Option<String>,
}

pub fn find_existing() -> Option<Existing> {
    for scope in [Scope::User, Scope::Machine] {
        let key = Config::open_read(scope.reg_root(), UNINSTALL_KEY);
        if let Some(loc) = key.get_str("InstallLocation").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            return Some(Existing { scope, dir: PathBuf::from(loc), version: key.get_str("DisplayVersion") });
        }
    }
    None
}

/// True if the file exists and cannot be written, which is how Windows treats
/// the exe of a running program.
pub fn exe_in_use(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    match fs::OpenOptions::new().write(true).open(path) {
        Ok(_) => false,
        Err(e) => matches!(e.raw_os_error(), Some(5) | Some(32)),
    }
}

/// Write a file next to its destination, swap it in and read it back.
fn write_verified(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = dest.with_extension("exe.new");
    fs::write(&tmp, bytes).map_err(|e| io_err(&format!("write {}", tmp.display()), &e))?;
    if let Err(e) = fs::rename(&tmp, dest) {
        let _ = fs::remove_file(&tmp);
        return Err(io_err(&format!("replace {}", dest.display()), &e));
    }
    match fs::read(dest) {
        Ok(back) if back == bytes => Ok(()),
        Ok(_) => Err(format!("{} was written incorrectly", dest.display())),
        Err(e) => Err(io_err(&format!("check {}", dest.display()), &e)),
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

pub fn perform_install(scope: Scope, dir: &Path, desktop: bool) -> Result<(), String> {
    if PAYLOAD.len() < 4096 {
        return Err("this setup was built without the updater inside it".into());
    }
    fs::create_dir_all(dir).map_err(|e| io_err(&format!("create {}", dir.display()), &e))?;

    let app = dir.join(APP_EXE);
    write_verified(&app, PAYLOAD)?;

    // A copy of this setup is the uninstaller.
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let uninstaller = dir.join(UNINSTALL_EXE);
    if !same_file(&me, &uninstaller) {
        let bytes = fs::read(&me).map_err(|e| io_err("read the setup program", &e))?;
        write_verified(&uninstaller, &bytes)?;
    }

    // Shortcuts. A missing shell folder just means no shortcuts.
    let _ = shortcut::init();
    if let Some(programs) = scope.programs_dir() {
        let folder = programs.join(APP_NAME);
        fs::create_dir_all(&folder).map_err(|e| io_err(&format!("create {}", folder.display()), &e))?;
        shortcut::create(&folder.join(format!("{APP_NAME}.lnk")), &app, "", dir, "Update StarStrings and start the RSI Launcher")?;
        shortcut::create(&folder.join(format!("{APP_NAME} Settings.lnk")), &app, "/settings", dir, "Open the StarStrings Updater settings")?;
    }
    if desktop {
        if let Some(d) = scope.desktop_dir() {
            shortcut::create(&d.join(format!("{APP_NAME}.lnk")), &app, "", dir, "Update StarStrings and start the RSI Launcher")?;
        }
    }

    // "Apps & features" entry. No publisher: the project is the only name used.
    let key = Config::open_in(scope.reg_root(), UNINSTALL_KEY);
    if !key.is_open() {
        return Err("the \"Apps & features\" entry could not be written (administrator permission is needed for all users)".into());
    }
    let size_kb = (fs::metadata(&app).map(|m| m.len()).unwrap_or(0) + fs::metadata(&uninstaller).map(|m| m.len()).unwrap_or(0)) / 1024;
    key.set_str("DisplayName", APP_NAME);
    key.set_str("DisplayVersion", env!("CARGO_PKG_VERSION"));
    key.set_str("InstallLocation", &dir.to_string_lossy());
    key.set_str("InstallDate", &local_date_compact());
    key.set_str("DisplayIcon", &app.to_string_lossy());
    key.set_str("UninstallString", &format!("\"{}\"", uninstaller.display()));
    key.set_str("URLInfoAbout", REPO_URL);
    key.set_dword("EstimatedSize", size_kb as u32);
    key.set_dword("NoModify", 1);
    key.set_dword("NoRepair", 1);
    Ok(())
}

fn remove_file_retry(p: &Path) -> Result<(), String> {
    for attempt in 0..20 {
        match fs::remove_file(p) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) if attempt == 19 => return Err(io_err(&format!("remove {}", p.display()), &e)),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(250)),
        }
    }
    Ok(())
}

/// Remove everything the installer and the updater created. `game_files`
/// also removes the StarStrings files from the game folders and `backups`
/// deletes the archived USER.cfg backups; both are left alone otherwise.
/// Returns messages about parts that could not be removed.
pub fn perform_uninstall(scope: Scope, dir: &Path, game_files: bool, backups: bool) -> Result<Vec<String>, String> {
    let app = dir.join(APP_EXE);
    if exe_in_use(&app) {
        return Err("StarStrings Updater is running. Close it and try again.".into());
    }
    let mut warnings = Vec::new();

    // These read the settings, so they come before the settings are deleted.
    if game_files {
        for name in ENVS {
            let e = Env::open(name);
            if e.is_installed() {
                if let Err(m) = e.uninstall() {
                    warnings.push(m);
                }
            }
        }
    }
    if backups {
        let archive_root = usercfg::archive_dir("LIVE").and_then(|p| p.parent().map(Path::to_path_buf));
        if let Some(d) = archive_root.filter(|d| d.is_dir()) {
            if let Err(e) = fs::remove_dir_all(&d) {
                warnings.push(io_err(&format!("remove {}", d.display()), &e));
            }
        }
    }

    // Program files: only the two we installed, then the folder if it is empty.
    remove_file_retry(&app)?;
    remove_file_retry(&dir.join(UNINSTALL_EXE))?;
    let _ = fs::remove_dir(dir);

    // Shortcuts.
    if let Some(programs) = scope.programs_dir() {
        let folder = programs.join(APP_NAME);
        for n in [format!("{APP_NAME}.lnk"), format!("{APP_NAME} Settings.lnk")] {
            let _ = fs::remove_file(folder.join(n));
        }
        let _ = fs::remove_dir(&folder);
    }
    if let Some(d) = scope.desktop_dir() {
        let _ = fs::remove_file(d.join(format!("{APP_NAME}.lnk")));
    }

    // Settings, the run log, and finally the "Apps & features" entry.
    if !Config::delete_tree(HKCU, ROOT) {
        warnings.push("the settings in the registry could not be removed".into());
    }
    if let Some(log_dir) = std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("StarStringsUpdater")) {
        let _ = fs::remove_dir_all(log_dir);
    }
    if !Config::delete_tree(scope.reg_root(), UNINSTALL_KEY) {
        warnings.push("the \"Apps & features\" entry could not be removed".into());
    }
    Ok(warnings)
}
