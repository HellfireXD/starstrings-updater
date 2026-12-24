//! Finding Star Citizen folders: saved path, sibling environments, drive scan
//! and native folder and program pickers.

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

/// Saved folder, else one that [`find`] finds, which is then saved. Never
/// prompts.
pub fn locate(env: &Env, all: &[Env]) -> Option<PathBuf> {
    if let Some(p) = env.path() {
        return Some(p);
    }
    let known: Vec<PathBuf> = all.iter().filter_map(Env::path).collect();
    let p = find(env.name, known.iter().map(PathBuf::as_path))?;
    env.set_path(&p);
    Some(p)
}

/// Look for the folder of `env` next to the known environment folders, then on
/// every drive. Saves nothing.
pub fn find<'a>(env: &str, known: impl Iterator<Item = &'a Path>) -> Option<PathBuf> {
    known.filter_map(Path::parent).map(|dir| dir.join(env)).find(|c| c.is_dir()).or_else(|| scan_drives(env))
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

/// Native file picker for a program (`.exe`), opened in `start` if that folder
/// exists. Picking a shortcut returns the program it points to.
pub fn pick_program(owner: Hwnd, title: &str, start: Option<&Path>) -> Option<PathBuf> {
    let filter = wide("Programs (*.exe)\0*.exe\0");
    let title = wide(title);
    let start = start.filter(|d| d.is_dir()).map(|d| wide(&d.to_string_lossy()));
    let mut file = [0u16; 1024];
    let mut ofn = OpenFileNameW {
        size: std::mem::size_of::<OpenFileNameW>() as u32,
        owner,
        instance: null_mut(),
        filter: filter.as_ptr(),
        custom_filter: null_mut(),
        max_custom_filter: 0,
        filter_index: 1,
        file: file.as_mut_ptr(),
        max_file: file.len() as u32,
        file_title: null_mut(),
        max_file_title: 0,
        initial_dir: start.as_ref().map_or(null(), |d| d.as_ptr()),
        title: title.as_ptr(),
        flags: 0x4 | 0x8 | 0x800 | 0x1000 | 0x8_0000, // OFN_HIDEREADONLY | NOCHANGEDIR | PATHMUSTEXIST | FILEMUSTEXIST | EXPLORER
        file_offset: 0,
        file_extension: 0,
        def_ext: null(),
        cust_data: 0,
        hook: null(),
        template_name: null(),
        reserved: null_mut(),
        reserved2: 0,
        flags_ex: 0,
    };
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 {
        return None;
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(PathBuf::from(OsString::from_wide(&file[..len])))
}
