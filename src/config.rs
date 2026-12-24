//! Registry-backed settings (`HKCU\Software\StarStringsUpdater`).

use crate::ffi::*;
use std::ptr::{null, null_mut};

pub const ROOT: &str = "Software\\StarStringsUpdater";
pub const DEFAULT_LAUNCHER: &str =
    "C:\\Program Files\\Roberts Space Industries\\RSI Launcher\\RSI Launcher.exe";

pub const DEFAULT_MAX_BACKUPS: u32 = 6;
pub const MAX_BACKUPS_LIMIT: u32 = 99;

pub const HKCU: isize = 0x8000_0001u32 as i32 as isize;
#[allow(dead_code)] // used by the setup program
pub const HKLM: isize = 0x8000_0002u32 as i32 as isize;

const REG_SZ: u32 = 1;
const KEY_READ: u32 = 0x0002_0019;
const REG_DWORD: u32 = 4;
const KEY_ALL_ACCESS: u32 = 0x000F_003F;

/// Handle to one registry key under HKCU. If the key cannot be opened the
/// handle is null: reads return nothing and writes are ignored.
pub struct Config(Hkey);

impl Config {
    pub fn open(subkey: &str) -> Config {
        Config::open_in(HKCU, subkey)
    }

    /// A key that holds nothing and saves nothing, to test the defaults.
    #[cfg(test)]
    pub fn null() -> Config {
        Config(null_mut())
    }

    /// Open (creating if needed) a key under `HKCU` or `HKLM`.
    pub fn open_in(root: isize, subkey: &str) -> Config {
        let mut key: Hkey = null_mut();
        let mut disp = 0u32;
        let sub = wide(subkey);
        let rc = unsafe {
            RegCreateKeyExW(
                root as Hkey,
                sub.as_ptr(),
                0,
                null(),
                0,
                KEY_ALL_ACCESS,
                null(),
                &mut key,
                &mut disp,
            )
        };
        if rc != 0 {
            key = null_mut();
        }
        Config(key)
    }

    pub fn root() -> Config {
        Config::open(ROOT)
    }

    /// Open an existing key for reading only. It is never created; if it is
    /// missing the handle is null and every read returns nothing.
    pub fn open_read(root: isize, subkey: &str) -> Config {
        let mut key: Hkey = null_mut();
        let sub = wide(subkey);
        let rc = unsafe { RegOpenKeyExW(root as Hkey, sub.as_ptr(), 0, KEY_READ, &mut key) };
        if rc != 0 {
            key = null_mut();
        }
        Config(key)
    }

    /// Delete a key and everything under it. True if it is gone afterwards.
    #[allow(dead_code)] // used by the setup program
    pub fn delete_tree(root: isize, subkey: &str) -> bool {
        let sub = wide(subkey);
        let rc = unsafe { RegDeleteTreeW(root as Hkey, sub.as_ptr()) };
        rc == 0 || rc == 2 // ERROR_FILE_NOT_FOUND: nothing to delete
    }

    /// False if the key could not be opened (so writes would be ignored).
    #[allow(dead_code)] // used by the setup program
    pub fn is_open(&self) -> bool {
        !self.0.is_null()
    }

    pub fn get_str(&self, name: &str) -> Option<String> {
        if self.0.is_null() {
            return None;
        }
        let n = wide(name);
        let mut ty = 0u32;
        let mut cb = 0u32;
        unsafe {
            if RegQueryValueExW(self.0, n.as_ptr(), null_mut(), &mut ty, null_mut(), &mut cb) != 0
                || ty != REG_SZ
            {
                return None;
            }
            let mut buf = vec![0u16; cb as usize / 2 + 1];
            let mut cb2 = (buf.len() * 2) as u32;
            if RegQueryValueExW(self.0, n.as_ptr(), null_mut(), &mut ty, buf.as_mut_ptr() as *mut u8, &mut cb2) != 0 {
                return None;
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..len]))
        }
    }

    pub fn set_str(&self, name: &str, value: &str) {
        if self.0.is_null() {
            return;
        }
        let n = wide(name);
        let v = wide(value);
        unsafe {
            RegSetValueExW(self.0, n.as_ptr(), 0, REG_SZ, v.as_ptr() as *const u8, (v.len() * 2) as u32);
        }
    }

    pub fn get_dword(&self, name: &str) -> Option<u32> {
        if self.0.is_null() {
            return None;
        }
        let n = wide(name);
        let mut ty = 0u32;
        let mut val = 0u32;
        let mut cb = 4u32;
        let rc = unsafe {
            RegQueryValueExW(self.0, n.as_ptr(), null_mut(), &mut ty, &mut val as *mut u32 as *mut u8, &mut cb)
        };
        (rc == 0 && ty == REG_DWORD).then_some(val)
    }

    pub fn set_dword(&self, name: &str, value: u32) {
        if self.0.is_null() {
            return;
        }
        let n = wide(name);
        unsafe {
            RegSetValueExW(self.0, n.as_ptr(), 0, REG_DWORD, &value as *const u32 as *const u8, 4);
        }
    }

    pub fn delete(&self, name: &str) {
        if self.0.is_null() {
            return;
        }
        let n = wide(name);
        unsafe {
            RegDeleteValueW(self.0, n.as_ptr());
        }
    }

    /// Read a string value, writing the default if absent.
    pub fn str_or(&self, name: &str, default: &str) -> String {
        match self.get_str(name) {
            Some(v) => v,
            None => {
                self.set_str(name, default);
                default.to_string()
            }
        }
    }

    /// Read a boolean (REG_DWORD) value, writing the default if absent.
    pub fn bool_or(&self, name: &str, default: bool) -> bool {
        match self.get_dword(name) {
            Some(v) => v != 0,
            None => {
                self.set_dword(name, default as u32);
                default
            }
        }
    }

    /// Read a DWORD value, writing the default if absent.
    pub fn dword_or(&self, name: &str, default: u32) -> u32 {
        match self.get_dword(name) {
            Some(v) => v,
            None => {
                self.set_dword(name, default);
                default
            }
        }
    }

    /// How many `user.backup-*.cfg` files to keep (1..=99, default 6).
    pub fn max_backups(&self) -> usize {
        self.dword_or("max_user_cfg_backups", DEFAULT_MAX_BACKUPS).clamp(1, MAX_BACKUPS_LIMIT) as usize
    }

    /// The RSI Launcher to start: the saved path, or the default one.
    pub fn launcher(&self) -> String {
        clean_launcher(&self.str_or("rsi_launcher_exe", DEFAULT_LAUNCHER))
    }

    /// Global settings, created with defaults on first run. `manage_user_cfg`
    /// is deliberately absent: until the user decides, the updater asks.
    pub fn init_defaults(&self) {
        self.str_or("repo_owner", "MrKraken");
        self.str_or("repo_name", "StarStrings");
        self.str_or("theme", "auto");
        self.str_or("asset_name", "StarStrings-LIVE.zip");
        self.str_or("rsi_launcher_exe", DEFAULT_LAUNCHER);
        self.bool_or("launch_after_run", true);
        self.dword_or("max_user_cfg_backups", DEFAULT_MAX_BACKUPS);
    }
}

/// Accept a launcher path typed or pasted into the registry: Explorer's "Copy
/// as path" adds quotes, and an empty value means the default.
fn clean_launcher(saved: &str) -> String {
    let path = saved.trim().trim_matches('"').trim();
    if path.is_empty() { DEFAULT_LAUNCHER.to_string() } else { path.to_string() }
}

impl Drop for Config {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_path_is_cleaned() {
        assert_eq!(clean_launcher("D:\\RSI\\RSI Launcher.exe"), "D:\\RSI\\RSI Launcher.exe");
        assert_eq!(clean_launcher(" \"D:\\RSI\\RSI Launcher.exe\" "), "D:\\RSI\\RSI Launcher.exe");
        assert_eq!(clean_launcher(""), DEFAULT_LAUNCHER);
        assert_eq!(clean_launcher("\"\""), DEFAULT_LAUNCHER);
    }
}
