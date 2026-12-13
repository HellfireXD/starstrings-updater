//! Finding Star Citizen folders: saved path, sibling environments, drive scan
//! and a native folder picker.

use crate::env::Env;
use crate::ffi::*;
use std::os::windows::ffi::OsStringExt;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

fn scan_drives(env: &str) -> Option<PathBuf> {
    const PREFIXES: [&str; 5] = [
        "Program Files\\Roberts Space Industries\\StarCitizen\\",
        "Roberts Space Industries\\StarCitizen\\",
        "Games\\Roberts Space Industries\\StarCitizen\\",
        "Games\\StarCitizen\\",
        "StarCitizen\\",
    ];
    for letter in b'C'..=b'Z' {
        for prefix in PREFIXES {
            let p = PathBuf::from(format!("{}:\\{prefix}{env}", letter as char));
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    None
}

fn file_name_is(p: &Path, name: &str) -> bool {
    p.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case(name)).unwrap_or(false)
}

/// Turn whatever folder the user picked into the environment folder if possible
/// (they may pick `Roberts Space Industries` or `StarCitizen`).
pub fn normalize(p: PathBuf, env: &str) -> PathBuf {
    if file_name_is(&p, env) {
        return p;
    }
    let candidates = [
        (file_name_is(&p, "StarCitizen"), p.join(env)),
        (file_name_is(&p, "Roberts Space Industries"), p.join("StarCitizen").join(env)),
        (true, p.join(env)),
        (true, p.join("StarCitizen").join(env)),
        (true, p.join("Roberts Space Industries").join("StarCitizen").join(env)),
    ];
    for (applies, c) in candidates {
        if applies && c.is_dir() {
            return c;
        }
    }
    p
}

/// Saved folder, else a sibling of another known environment, else a drive
/// scan. A folder that is found is saved. Never prompts.
pub fn locate(env: &Env, all: &[Env]) -> Option<PathBuf> {
    if let Some(p) = env.path() {
        return Some(p);
    }
    for other in all.iter().filter(|o| o.name != env.name) {
        if let Some(parent) = other.path().and_then(|p| p.parent().map(Path::to_path_buf)) {
            let c = parent.join(env.name);
            if c.is_dir() {
                env.set_path(&c);
                return Some(c);
            }
        }
    }
    let p = scan_drives(env.name)?;
    env.set_path(&p);
    Some(p)
}

/// Native folder picker. Safe to call from any thread.
pub fn pick_folder(owner: Hwnd, title: &str) -> Option<PathBuf> {
    unsafe {
        let com = CoInitializeEx(null(), 0x2); // COINIT_APARTMENTTHREADED
        let mut name = [0u16; 260];
        let title = wide(title);
        let mut bi = BrowseInfoW {
            owner,
            root: null_mut(),
            display_name: name.as_mut_ptr(),
            title: title.as_ptr(),
            flags: 0x1 | 0x40, // BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE
            callback: null(),
            lparam: 0,
            image: 0,
        };
        let pidl = SHBrowseForFolderW(&mut bi);
        let mut result = None;
        if !pidl.is_null() {
            let mut path = [0u16; 520];
            if SHGetPathFromIDListW(pidl, path.as_mut_ptr()) != 0 {
                let len = path.iter().position(|&c| c == 0).unwrap_or(path.len());
                result = Some(PathBuf::from(OsString::from_wide(&path[..len])));
            }
            CoTaskMemFree(pidl);
        }
        if com >= 0 {
            CoUninitialize();
        }
        result
    }
}
