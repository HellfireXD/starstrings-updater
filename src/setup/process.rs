//! Elevation, helper processes and the temporary copy used to uninstall.

use crate::ffi::*;
use crate::install::{self, Scope};
use crate::ui::message_box;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};

/// Is this process running with administrator rights?
pub fn elevated() -> bool {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), 0x8, &mut token) == 0 {
            return false; // TOKEN_QUERY
        }
        let mut elevation = 0u32;
        let mut len = 0u32;
        let ok = GetTokenInformation(token, 20, &mut elevation as *mut u32 as *mut _, 4, &mut len); // TokenElevation
        CloseHandle(token);
        ok != 0 && elevation != 0
    }
}

/// Dispatch pending window messages so the window stays alive while waiting.
fn pump() {
    unsafe {
        let mut msg = Msg::new();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, 1) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Run `exe params` as administrator (the user sees the UAC prompt) and wait
/// for it. Returns its exit code.
pub fn run_elevated(exe: &Path, params: &str) -> Result<u32, String> {
    unsafe {
        let (verb, file, par) = (wide("runas"), wide(&exe.to_string_lossy()), wide(params));
        let mut info = ShellExecuteInfoW {
            size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
            mask: 0x40 | 0x100, // SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC
            hwnd: null_mut(),
            verb: verb.as_ptr(),
            file: file.as_ptr(),
            parameters: par.as_ptr(),
            directory: null(),
            show: SW_HIDE,
            inst_app: null_mut(),
            id_list: null_mut(),
            class: null(),
            hkey_class: null_mut(),
            hot_key: 0,
            icon_or_monitor: null_mut(),
            process: null_mut(),
        };
        if ShellExecuteExW(&mut info) == 0 || info.process.is_null() {
            return Err(if GetLastError() == 1223 {
                "Administrator permission was not granted.".to_string() // ERROR_CANCELLED
            } else {
                "Could not start the administrator helper.".to_string()
            });
        }
        while WaitForSingleObject(info.process, 40) == 0x102 {
            pump(); // WAIT_TIMEOUT
        }
        let mut code = 1u32;
        GetExitCodeProcess(info.process, &mut code);
        CloseHandle(info.process);
        Ok(code)
    }
}

fn args_for(scope: Scope, dir: &Path, game_files: bool, backups: bool) -> String {
    format!("{} \"{}\" {} {}", scope.arg(), dir.display(), game_files as u8, backups as u8)
}

/// Start the uninstall from a temporary copy of this program, so the install
/// folder (where the setup the user clicked lives) can be deleted.
pub fn start_uninstall(scope: Scope, dir: &Path, game_files: bool, backups: bool) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let tmp = std::env::temp_dir().join(format!("starstrings-uninstall-{}.exe", std::process::id()));
    std::fs::copy(&me, &tmp).map_err(|e| format!("could not prepare the uninstaller: {e}"))?;
    Command::new(&tmp)
        .raw_arg(format!("/uninstall-run {}", args_for(scope, dir, game_files, backups)))
        .spawn()
        .map_err(|e| format!("could not start the uninstaller: {e}"))?;
    Ok(())
}

/// The body of `/uninstall-run`, in the temporary copy.
pub fn uninstall_run(scope: Scope, dir: PathBuf, game_files: bool, backups: bool) {
    let me = std::env::current_exe().unwrap_or_default();
    let outcome: Result<Vec<String>, String> = if scope == Scope::Machine && !elevated() {
        match run_elevated(&me, &format!("/uninstall-elevated {}", args_for(scope, &dir, game_files, backups))) {
            Ok(0) => Ok(Vec::new()),
            Ok(_) => Err(String::new()), // the helper already showed the problem
            Err(e) => Err(e),
        }
    } else {
        install::perform_uninstall(scope, &dir, game_files, backups)
    };
    match outcome {
        Ok(warnings) => {
            let mut text = format!("{} was uninstalled.", install::APP_NAME);
            if !warnings.is_empty() {
                text.push_str("\n\nSome parts could not be removed:\n- ");
                text.push_str(&warnings.join("\n- "));
            }
            message_box(null_mut(), &text, MB_OK | if warnings.is_empty() { 0 } else { MB_ICONWARNING });
        }
        Err(e) if !e.is_empty() => {
            message_box(null_mut(), &format!("The uninstall did not finish:\n\n{e}"), MB_OK | MB_ICONWARNING);
        }
        Err(_) => {}
    }
    delete_later(&me);
}

/// Delete a file (this program's own temporary copy) once the process has exited.
fn delete_later(path: &Path) {
    let _ = Command::new("cmd.exe")
        .raw_arg(format!("/C ping -n 3 127.0.0.1 >nul & del /f /q \"{}\"", path.display()))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}
