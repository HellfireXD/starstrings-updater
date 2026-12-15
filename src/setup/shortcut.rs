//! Creating `.lnk` shortcuts through the shell's COM interfaces
//! (`IShellLinkW` + `IPersistFile`), declared by hand.

use crate::ffi::*;
use std::ffi::c_void;
use std::path::Path;
use std::ptr::{null, null_mut};

const CLSID_SHELL_LINK: Guid = Guid { d1: 0x0002_1401, d2: 0, d3: 0, d4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };
const IID_ISHELL_LINK_W: Guid = Guid { d1: 0x0002_14F9, d2: 0, d3: 0, d4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };
const IID_IPERSIST_FILE: Guid = Guid { d1: 0x0000_010B, d2: 0, d3: 0, d4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };

type Str = *const u16;

#[repr(C)]
struct ShellLinkVtbl {
    query_interface: extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
    add_ref: usize,
    release: extern "system" fn(*mut c_void) -> u32,
    get_path: usize,
    get_id_list: usize,
    set_id_list: usize,
    get_description: usize,
    set_description: extern "system" fn(*mut c_void, Str) -> i32,
    get_working_directory: usize,
    set_working_directory: extern "system" fn(*mut c_void, Str) -> i32,
    get_arguments: usize,
    set_arguments: extern "system" fn(*mut c_void, Str) -> i32,
    get_hotkey: usize,
    set_hotkey: usize,
    get_show_cmd: usize,
    set_show_cmd: usize,
    get_icon_location: usize,
    set_icon_location: extern "system" fn(*mut c_void, Str, i32) -> i32,
    set_relative_path: usize,
    resolve: usize,
    set_path: extern "system" fn(*mut c_void, Str) -> i32,
}

#[repr(C)]
struct PersistFileVtbl {
    query_interface: usize,
    add_ref: usize,
    release: extern "system" fn(*mut c_void) -> u32,
    get_class_id: usize,
    is_dirty: usize,
    load: usize,
    save: extern "system" fn(*mut c_void, Str, i32) -> i32,
    save_completed: usize,
    get_cur_file: usize,
}

#[repr(C)]
struct Com<T> {
    vtbl: *const T,
}

/// Start COM on this thread (call once before [`create`]).
pub fn init() -> bool {
    unsafe { CoInitializeEx(null(), 0x2) >= 0 } // COINIT_APARTMENTTHREADED
}

/// Write a shortcut at `lnk` that starts `target` with `args` in `work_dir`.
pub fn create(lnk: &Path, target: &Path, args: &str, work_dir: &Path, description: &str) -> Result<(), String> {
    let fail = |what: &str, hr: i32| format!("could not create the shortcut {}: {what} (0x{:08X})", lnk.display(), hr as u32);
    unsafe {
        let mut link: *mut c_void = null_mut();
        let hr = CoCreateInstance(&CLSID_SHELL_LINK, null_mut(), 1, &IID_ISHELL_LINK_W, &mut link); // CLSCTX_INPROC_SERVER
        if hr < 0 || link.is_null() {
            return Err(fail("the shell link object is not available", hr));
        }
        let vt = &*(*(link as *mut Com<ShellLinkVtbl>)).vtbl;
        let mut result = Ok(());

        let (t, a, w, d) = (wide(&target.to_string_lossy()), wide(args), wide(&work_dir.to_string_lossy()), wide(description));
        let mut hr = (vt.set_path)(link, t.as_ptr());
        if hr >= 0 {
            hr = (vt.set_working_directory)(link, w.as_ptr());
        }
        if hr >= 0 && !args.is_empty() {
            hr = (vt.set_arguments)(link, a.as_ptr());
        }
        if hr >= 0 {
            hr = (vt.set_description)(link, d.as_ptr());
        }
        if hr >= 0 {
            hr = (vt.set_icon_location)(link, t.as_ptr(), 0); // the exe's embedded icon
        }
        if hr < 0 {
            result = Err(fail("setting its properties", hr));
        } else {
            let mut file: *mut c_void = null_mut();
            let hr = (vt.query_interface)(link, &IID_IPERSIST_FILE, &mut file);
            if hr < 0 || file.is_null() {
                result = Err(fail("saving is not supported", hr));
            } else {
                let fvt = &*(*(file as *mut Com<PersistFileVtbl>)).vtbl;
                let p = wide(&lnk.to_string_lossy());
                let hr = (fvt.save)(file, p.as_ptr(), 1);
                if hr < 0 {
                    result = Err(fail("saving it", hr));
                }
                (fvt.release)(file);
            }
        }
        (vt.release)(link);
        result
    }
}
