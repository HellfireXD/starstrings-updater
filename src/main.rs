#![windows_subsystem = "windows"]
//! StarStrings Updater: checks GitHub for a new StarStrings release, installs it
//! when needed and launches the RSI Launcher. Settings live in the Windows
//! registry under `HKEY_CURRENT_USER\Software\StarStringsUpdater`.

use std::ffi::{c_void, OsStr, OsString};
use std::fs;
use std::io::Read;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------------------
// Win32 FFI
// ---------------------------------------------------------------------------

type Hwnd = *mut c_void;
type Hinst = *mut c_void;
type Hkey = *mut c_void;

#[repr(C)]
#[allow(dead_code)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    wnd_proc: extern "system" fn(Hwnd, u32, usize, isize) -> isize,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    instance: Hinst,
    icon: *mut c_void,
    cursor: *mut c_void,
    background: *mut c_void,
    menu_name: *const u16,
    class_name: *const u16,
    icon_sm: *mut c_void,
}

#[repr(C)]
#[allow(dead_code)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt_x: i32,
    pt_y: i32,
    private: u32,
}

#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct InitCommonControlsEx {
    size: u32,
    icc: u32,
}

#[repr(C)]
#[allow(dead_code)]
struct BrowseInfoW {
    owner: Hwnd,
    root: *mut c_void,
    display_name: *mut u16,
    title: *const u16,
    flags: u32,
    callback: *const c_void,
    lparam: isize,
    image: i32,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Hinst;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(wc: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Hwnd,
        menu: *mut c_void,
        inst: Hinst,
        param: *mut c_void,
    ) -> Hwnd;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn UpdateWindow(hwnd: Hwnd) -> i32;
    fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize;
    fn PostQuitMessage(code: i32);
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn PostMessageW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> i32;
    fn SendMessageW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize;
    fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn AdjustWindowRectEx(rect: *mut Rect, style: u32, menu: i32, ex_style: u32) -> i32;
    fn LoadCursorW(inst: Hinst, name: *const u16) -> *mut c_void;
    fn LoadImageW(inst: Hinst, name: *const u16, ty: u32, cx: i32, cy: i32, flags: u32) -> *mut c_void;
    fn IsDialogMessageW(hwnd: Hwnd, msg: *const Msg) -> i32;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn GetStockObject(object: i32) -> *mut c_void;
}

#[link(name = "comctl32")]
extern "system" {
    fn InitCommonControlsEx(icc: *const InitCommonControlsEx) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn SHBrowseForFolderW(bi: *mut BrowseInfoW) -> *mut c_void;
    fn SHGetPathFromIDListW(pidl: *mut c_void, path: *mut u16) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *const c_void, flags: u32) -> i32;
    fn CoUninitialize();
    fn CoTaskMemFree(ptr: *mut c_void);
}

#[link(name = "advapi32")]
extern "system" {
    fn RegCreateKeyExW(
        key: Hkey,
        subkey: *const u16,
        reserved: u32,
        class: *const u16,
        options: u32,
        sam: u32,
        security: *const c_void,
        result: *mut Hkey,
        disposition: *mut u32,
    ) -> i32;
    fn RegQueryValueExW(
        key: Hkey,
        name: *const u16,
        reserved: *mut u32,
        ty: *mut u32,
        data: *mut u8,
        size: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        key: Hkey,
        name: *const u16,
        reserved: u32,
        ty: u32,
        data: *const u8,
        size: u32,
    ) -> i32;
    fn RegCloseKey(key: Hkey) -> i32;
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
const WM_SETFONT: u32 = 0x0030;
const WM_COMMAND: u32 = 0x0111;
const BM_GETCHECK: u32 = 0x00F0;
const WS_TABSTOP: u32 = 0x0001_0000;
const BS_PUSHBUTTON: u32 = 0;
const BS_DEFPUSHBUTTON: u32 = 1;
const BS_AUTOCHECKBOX: u32 = 3;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const ID_YES: usize = 1;
const ID_NO: usize = 2;
const ID_REMEMBER: usize = 3;
const PBM_SETPOS: u32 = 0x0402;
const PBM_SETRANGE32: u32 = 0x0406;
const WS_CHILD_VISIBLE: u32 = 0x5000_0000;
const WS_CAPTION_SYSMENU: u32 = 0x00C0_0000 | 0x0008_0000;
const REG_SZ: u32 = 1;
const REG_DWORD: u32 = 4;
const KEY_ALL_ACCESS: u32 = 0x000F_003F;

static ALLOW_CLOSE: AtomicBool = AtomicBool::new(false);
static PROMPT_RESULT: AtomicI32 = AtomicI32::new(-1);
static PROMPT_REMEMBER: AtomicBool = AtomicBool::new(false);
static PROMPT_CHECK: AtomicUsize = AtomicUsize::new(0);

extern "system" fn wnd_proc(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        match msg {
            // Ignore user-initiated closes until the workflow has finished.
            WM_CLOSE => {
                if ALLOW_CLOSE.load(Ordering::SeqCst) {
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

/// Load the embedded application icon (resource id 1) at the system's big or
/// small icon size. Returns null if the resource is missing.
fn load_app_icon(inst: Hinst, small: bool) -> *mut c_void {
    unsafe {
        let (cx, cy) = if small { (49, 50) } else { (11, 12) }; // SM_CXSMICON/SM_CYSMICON, SM_CXICON/SM_CYICON
        LoadImageW(inst, 1usize as *const u16, 1, GetSystemMetrics(cx), GetSystemMetrics(cy), 0) // IMAGE_ICON
    }
}

extern "system" fn prompt_proc(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        match msg {
            WM_COMMAND => {
                let id = wp & 0xFFFF;
                if id == ID_YES || id == ID_NO {
                    let chk = PROMPT_CHECK.load(Ordering::SeqCst) as Hwnd;
                    let remember = SendMessageW(chk, BM_GETCHECK, 0, 0) == 1;
                    PROMPT_REMEMBER.store(remember, Ordering::SeqCst);
                    PROMPT_RESULT.store((id == ID_YES) as i32, Ordering::SeqCst);
                    DestroyWindow(hwnd);
                }
                0
            }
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
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

/// Modal-style yes/no dialog with a "Remember this choice" checkbox.
/// Returns `(yes, remember)`. Runs its own message loop on the calling thread.
fn ask_user_cfg() -> (bool, bool) {
    PROMPT_RESULT.store(-1, Ordering::SeqCst);
    PROMPT_REMEMBER.store(false, Ordering::SeqCst);
    unsafe {
        let inst = GetModuleHandleW(null());
        let class = wide("StarStringsPromptWindow");
        let wc = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            wnd_proc: prompt_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            instance: inst,
            icon: load_app_icon(inst, false),
            cursor: LoadCursorW(null_mut(), 32512 as *const u16),
            background: 16usize as *mut c_void,
            menu_name: null(),
            class_name: class.as_ptr(),
            icon_sm: load_app_icon(inst, true),
        };
        RegisterClassExW(&wc);

        let (cw, ch) = (400, 136);
        let mut r = Rect { left: 0, top: 0, right: cw, bottom: ch };
        AdjustWindowRectEx(&mut r, WS_CAPTION_SYSMENU, 0, WS_EX_TOPMOST);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let x = (GetSystemMetrics(0) - w) / 2;
        let y = (GetSystemMetrics(1) - h) / 2;
        let title = wide("StarStrings Updater");
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST, class.as_ptr(), title.as_ptr(), WS_CAPTION_SYSMENU, x, y, w, h,
            null_mut(), null_mut(), inst, null_mut(),
        );
        if hwnd.is_null() {
            return (false, false);
        }

        let child = |cls: &str, text: &str, style: u32, x: i32, y: i32, w: i32, h: i32, id: usize| {
            let (c, t) = (wide(cls), wide(text));
            let ctl = CreateWindowExW(
                0, c.as_ptr(), t.as_ptr(), WS_CHILD_VISIBLE | style, x, y, w, h,
                hwnd, id as *mut c_void, inst, null_mut(),
            );
            SendMessageW(ctl, WM_SETFONT, GetStockObject(17) as usize, 1);
            ctl
        };
        child(
            "STATIC",
            "Set g_language = english in USER.cfg in your Star Citizen LIVE folder? \
             This is required for StarStrings to take effect. Existing USER.cfg settings are kept.",
            0, 16, 14, cw - 32, 44, 0,
        );
        let chk = child("BUTTON", "Remember this choice", WS_TABSTOP | BS_AUTOCHECKBOX, 16, 68, cw - 32, 20, ID_REMEMBER);
        PROMPT_CHECK.store(chk as usize, Ordering::SeqCst);
        child("BUTTON", "Yes", WS_TABSTOP | BS_DEFPUSHBUTTON, cw - 184, 98, 80, 26, ID_YES);
        child("BUTTON", "No", WS_TABSTOP | BS_PUSHBUTTON, cw - 96, 98, 80, 26, ID_NO);

        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
        SetForegroundWindow(hwnd);

        let mut msg = Msg { hwnd: null_mut(), message: 0, wparam: 0, lparam: 0, time: 0, pt_x: 0, pt_y: 0, private: 0 };
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    (
        PROMPT_RESULT.load(Ordering::SeqCst) == 1,
        PROMPT_REMEMBER.load(Ordering::SeqCst),
    )
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

// ---------------------------------------------------------------------------
// Registry-backed configuration
// ---------------------------------------------------------------------------

const REG_SUBKEY: &str = "Software\\StarStringsUpdater";
const DEFAULT_LAUNCHER: &str =
    "C:\\Program Files\\Roberts Space Industries\\RSI Launcher\\RSI Launcher.exe";

/// Handle to `HKCU\Software\StarStringsUpdater`. If the key cannot be opened
/// the handle is null: reads return defaults and writes are ignored.
struct Config(Hkey);

impl Config {
    fn open() -> Config {
        let mut key: Hkey = null_mut();
        let mut disp = 0u32;
        let sub = wide(REG_SUBKEY);
        let rc = unsafe {
            RegCreateKeyExW(
                0x8000_0001u32 as i32 as isize as Hkey, // HKEY_CURRENT_USER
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

    fn get_str(&self, name: &str) -> Option<String> {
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
            if RegQueryValueExW(
                self.0,
                n.as_ptr(),
                null_mut(),
                &mut ty,
                buf.as_mut_ptr() as *mut u8,
                &mut cb2,
            ) != 0
            {
                return None;
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..len]))
        }
    }

    fn set_str(&self, name: &str, value: &str) {
        if self.0.is_null() {
            return;
        }
        let n = wide(name);
        let v = wide(value);
        unsafe {
            RegSetValueExW(self.0, n.as_ptr(), 0, REG_SZ, v.as_ptr() as *const u8, (v.len() * 2) as u32);
        }
    }

    fn get_dword(&self, name: &str) -> Option<u32> {
        if self.0.is_null() {
            return None;
        }
        let n = wide(name);
        let mut ty = 0u32;
        let mut val = 0u32;
        let mut cb = 4u32;
        let rc = unsafe {
            RegQueryValueExW(
                self.0,
                n.as_ptr(),
                null_mut(),
                &mut ty,
                &mut val as *mut u32 as *mut u8,
                &mut cb,
            )
        };
        (rc == 0 && ty == REG_DWORD).then_some(val)
    }

    fn set_dword(&self, name: &str, value: u32) {
        if self.0.is_null() {
            return;
        }
        let n = wide(name);
        unsafe {
            RegSetValueExW(self.0, n.as_ptr(), 0, REG_DWORD, &value as *const u32 as *const u8, 4);
        }
    }

    /// Read a string value, writing the default into the registry if absent.
    fn str_or(&self, name: &str, default: &str) -> String {
        match self.get_str(name) {
            Some(v) => v,
            None => {
                self.set_str(name, default);
                default.to_string()
            }
        }
    }

    /// Read a boolean (REG_DWORD) value, writing the default if absent.
    fn bool_or(&self, name: &str, default: bool) -> bool {
        match self.get_dword(name) {
            Some(v) => v != 0,
            None => {
                self.set_dword(name, default as u32);
                default
            }
        }
    }

    /// Create every setting with its default on first run.
    fn init_defaults(&self) {
        self.str_or("repo_owner", "MrKraken");
        self.str_or("repo_name", "StarStrings");
        self.str_or("asset_name", "StarStrings-LIVE.zip");
        self.str_or("sc_live_dir", "");
        self.str_or("rsi_launcher_exe", DEFAULT_LAUNCHER);
        // `manage_user_cfg` is deliberately not created: until the user picks
        // (and ticks "Remember this choice") the updater asks.
        self.bool_or("launch_after_run", true);
        self.str_or("installed_release", "");
        self.str_or("installed_sha256", "");
        self.str_or("installed_uploaded_at", "");
        self.str_or("installed_on_unix", "");
    }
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

// ---------------------------------------------------------------------------
// UI helpers (safe to call from the worker thread)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Ui {
    main: usize,
    label: usize,
    bar: usize,
}

fn set_status(ui: Ui, text: &str, pct: i32) {
    let w = wide(text);
    unsafe {
        SetWindowTextW(ui.label as Hwnd, w.as_ptr());
        if pct >= 0 {
            SendMessageW(ui.bar as Hwnd, PBM_SETPOS, pct as usize, 0);
        }
    }
}

fn pause(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

fn short_err(e: &str) -> String {
    let line = e.lines().next().unwrap_or("unknown error").trim();
    if line.chars().count() > 70 {
        let cut: String = line.chars().take(67).collect();
        format!("{cut}...")
    } else {
        line.to_string()
    }
}

// ---------------------------------------------------------------------------
// Minimal JSON extraction (std only)
// ---------------------------------------------------------------------------

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && matches!(b[i], b' ' | b'\n' | b'\r' | b'\t') {
        i += 1;
    }
    i
}

/// `b[i]` is an opening quote; returns the index just past the closing quote.
fn skip_string(b: &[u8], mut i: usize) -> usize {
    i += 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    b.len()
}

fn value_end(b: &[u8], i: usize) -> usize {
    match b.get(i) {
        Some(b'"') => skip_string(b, i),
        Some(b'{') | Some(b'[') => {
            let mut depth = 0i32;
            let mut j = i;
            while j < b.len() {
                match b[j] {
                    b'"' => {
                        j = skip_string(b, j);
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return j + 1;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            b.len()
        }
        Some(_) => {
            let mut j = i;
            while j < b.len() && !matches!(b[j], b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t') {
                j += 1;
            }
            j
        }
        None => i,
    }
}

/// Raw value text for a top-level key of a JSON object.
fn obj_get<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    let b = s.as_bytes();
    let mut i = skip_ws(b, 0);
    if b.get(i) != Some(&b'{') {
        return None;
    }
    i += 1;
    loop {
        i = skip_ws(b, i);
        while b.get(i) == Some(&b',') {
            i = skip_ws(b, i + 1);
        }
        if b.get(i) != Some(&b'"') {
            return None;
        }
        let ke = skip_string(b, i);
        if ke < i + 2 {
            return None;
        }
        let k = &s[i + 1..ke - 1];
        i = skip_ws(b, ke);
        if b.get(i) != Some(&b':') {
            return None;
        }
        i = skip_ws(b, i + 1);
        let ve = value_end(b, i);
        if k == key {
            return Some(&s[i..ve]);
        }
        if ve <= i {
            return None;
        }
        i = ve;
    }
}

/// Raw element texts of a JSON array.
fn arr_items(s: &str) -> Vec<&str> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = skip_ws(b, 0);
    if b.get(i) != Some(&b'[') {
        return out;
    }
    i += 1;
    loop {
        i = skip_ws(b, i);
        while b.get(i) == Some(&b',') {
            i = skip_ws(b, i + 1);
        }
        if i >= b.len() || b[i] == b']' {
            break;
        }
        let ve = value_end(b, i);
        if ve <= i {
            break;
        }
        out.push(&s[i..ve]);
        i = ve;
    }
    out
}

/// Decode a raw JSON string value (with quotes). Returns "" for non-strings.
fn json_string(raw: &str) -> String {
    let raw = raw.trim();
    if raw.len() < 2 || !raw.starts_with('"') || !raw.ends_with('"') {
        return String::new();
    }
    let inner = &raw[1..raw.len() - 1];
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                let ch = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32);
                out.push(ch.unwrap_or('\u{FFFD}'));
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

// ---------------------------------------------------------------------------
// SHA-256 (FIPS 180-4)
// ---------------------------------------------------------------------------

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total: u64,
}

impl Sha256 {
    fn new() -> Sha256 {
        Sha256 {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0; 64],
            buf_len: 0,
            total: 0,
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([block[i * 4], block[i * 4 + 1], block[i * 4 + 2], block[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (s, v) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total += data.len() as u64;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finish(mut self) -> String {
        let bit_len = self.total.wrapping_mul(8);
        let mut pad = vec![0x80u8];
        let rem = (self.buf_len + 1) % 64;
        let zeros = if rem <= 56 { 56 - rem } else { 120 - rem };
        pad.extend(std::iter::repeat(0u8).take(zeros));
        pad.extend_from_slice(&bit_len.to_be_bytes());
        let saved_total = self.total;
        self.update(&pad);
        self.total = saved_total;
        self.state.iter().map(|v| format!("{v:08x}")).collect()
    }
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = fs::File::open(path).map_err(|e| format!("open download: {e}"))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("read download: {e}"))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finish())
}

// ---------------------------------------------------------------------------
// External tools
// ---------------------------------------------------------------------------

const USER_AGENT: &str = "StarStringsUpdater/0.1";

fn hidden(program: &str) -> Command {
    let mut c = Command::new(program);
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

fn curl_text(url: &str) -> Result<String, String> {
    let out = hidden("curl.exe")
        .args(["-sS", "-L", "--fail", "--connect-timeout", "15", "--max-time", "45"])
        .args(["-H", &format!("User-Agent: {USER_AGENT}")])
        .args(["-H", "Accept: application/vnd.github+json"])
        .arg(url)
        .output()
        .map_err(|e| format!("curl.exe failed to start: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("GitHub request failed: {}", err.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn curl_download(ui: Ui, url: &str, dest: &Path, expected: u64) -> Result<(), String> {
    let mut child = hidden("curl.exe")
        .args(["-sS", "-L", "--fail", "--connect-timeout", "15", "--speed-time", "30", "--speed-limit", "1"])
        .args(["-A", USER_AGENT, "-o"])
        .arg(dest)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("curl.exe failed to start: {e}"))?;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if expected > 0 {
                    let got = fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
                    let pct = 20 + (got.min(expected) * 35 / expected) as i32;
                    set_status(ui, "Downloading StarStrings update...", pct);
                }
                pause(150);
            }
            Err(e) => return Err(format!("download: {e}")),
        }
    }
    let out = child.wait_with_output().map_err(|e| format!("download: {e}"))?;
    if !out.status.success() {
        return Err(format!("download failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Star Citizen detection
// ---------------------------------------------------------------------------

fn scan_drives() -> Option<PathBuf> {
    const REL: [&str; 5] = [
        "Program Files\\Roberts Space Industries\\StarCitizen\\LIVE",
        "Roberts Space Industries\\StarCitizen\\LIVE",
        "Games\\Roberts Space Industries\\StarCitizen\\LIVE",
        "Games\\StarCitizen\\LIVE",
        "StarCitizen\\LIVE",
    ];
    for letter in b'C'..=b'Z' {
        for rel in REL {
            let p = PathBuf::from(format!("{}:\\{}", letter as char, rel));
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

/// Turn whatever folder the user picked into the `LIVE` folder if possible.
fn normalize_live(p: PathBuf) -> PathBuf {
    if file_name_is(&p, "LIVE") {
        return p;
    }
    let candidates = [
        (file_name_is(&p, "StarCitizen"), p.join("LIVE")),
        (file_name_is(&p, "Roberts Space Industries"), p.join("StarCitizen").join("LIVE")),
        (true, p.join("LIVE")),
        (true, p.join("StarCitizen").join("LIVE")),
        (true, p.join("Roberts Space Industries").join("StarCitizen").join("LIVE")),
    ];
    for (applies, c) in candidates {
        if applies && c.is_dir() {
            return c;
        }
    }
    p
}

fn pick_folder(owner: Hwnd) -> Option<PathBuf> {
    unsafe {
        let com = CoInitializeEx(null(), 0x2); // COINIT_APARTMENTTHREADED
        let mut name = [0u16; 260];
        let title = wide("Select your Star Citizen folder (e.g. ...\\StarCitizen\\LIVE)");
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

fn locate_live(ui: Ui, cfg: &Config) -> Option<PathBuf> {
    set_status(ui, "Locating Star Citizen installation...", 5);
    let saved = cfg.str_or("sc_live_dir", "");
    if !saved.trim().is_empty() && Path::new(saved.trim()).is_dir() {
        return Some(PathBuf::from(saved.trim()));
    }
    if let Some(p) = scan_drives() {
        cfg.set_str("sc_live_dir", &p.to_string_lossy());
        return Some(p);
    }
    set_status(ui, "Star Citizen not found - please select its folder...", 5);
    let picked = pick_folder(ui.main as Hwnd)?;
    let live = normalize_live(picked);
    cfg.set_str("sc_live_dir", &live.to_string_lossy());
    Some(live)
}

// ---------------------------------------------------------------------------
// Update workflow
// ---------------------------------------------------------------------------

struct Release {
    name: String,
    url: String,
    updated_at: String,
    digest: String,
    size: u64,
}

fn fetch_release(cfg: &Config) -> Result<Release, String> {
    let owner = cfg.str_or("repo_owner", "MrKraken");
    let repo = cfg.str_or("repo_name", "StarStrings");
    let asset_name = cfg.str_or("asset_name", "StarStrings-LIVE.zip");
    let url = format!("https://api.github.com/repos/{owner}/{repo}/releases/latest");
    let body = curl_text(&url)?;

    let mut name = obj_get(&body, "name").map(json_string).unwrap_or_default();
    if name.trim().is_empty() {
        name = obj_get(&body, "tag_name").map(json_string).unwrap_or_default();
    }
    let assets = obj_get(&body, "assets").ok_or("release has no assets")?;
    for a in arr_items(assets) {
        if obj_get(a, "name").map(json_string).as_deref() == Some(asset_name.as_str()) {
            let get = |k: &str| obj_get(a, k).map(json_string).unwrap_or_default();
            let digest = get("digest");
            let digest = digest.strip_prefix("sha256:").unwrap_or(&digest).trim().to_ascii_lowercase();
            let size = obj_get(a, "size").and_then(|s| s.trim().parse().ok()).unwrap_or(0);
            let url = get("browser_download_url");
            if url.is_empty() {
                return Err("asset has no download URL".into());
            }
            return Ok(Release { name, url, updated_at: get("updated_at"), digest, size });
        }
    }
    Err(format!("asset {asset_name} not found in latest release"))
}

fn is_up_to_date(cfg: &Config, live: &Path, rel: &Release) -> bool {
    if !live.join("Data").join("Localization").join("english").join("global.ini").is_file() {
        return false;
    }
    if !rel.digest.is_empty() {
        return rel.digest.eq_ignore_ascii_case(cfg.str_or("installed_sha256", "").trim());
    }
    let installed = cfg.str_or("installed_uploaded_at", "");
    !installed.is_empty() && installed == rel.updated_at
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("create {}: {e}", dst.display()))?;
    for entry in fs::read_dir(src).map_err(|e| format!("read {}: {e}", src.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let to = dst.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir_recursive(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), &to).map_err(|e| format!("copy {}: {e}", to.display()))?;
        }
    }
    Ok(())
}

/// Find the directory that contains `Data`, at most two levels deep.
fn find_root(dir: &Path, depth: u32) -> Option<PathBuf> {
    if dir.join("Data").is_dir() {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    for e in fs::read_dir(dir).ok()?.flatten() {
        if e.path().is_dir() {
            if let Some(r) = find_root(&e.path(), depth - 1) {
                return Some(r);
            }
        }
    }
    None
}

/// Whether to manage USER.cfg: the saved choice if there is one, otherwise ask.
fn decide_user_cfg(ui: Ui, cfg: &Config) -> bool {
    if let Some(v) = cfg.get_dword("manage_user_cfg") {
        return v != 0;
    }
    set_status(ui, "Waiting for your choice about USER.cfg...", -1);
    let (yes, remember) = ask_user_cfg();
    if remember {
        cfg.set_dword("manage_user_cfg", yes as u32);
    }
    yes
}

const LANGUAGE_LINE: &str = "g_language = english";

/// For a `g_language = <value>` line, whether the value is already `english`;
/// `None` if the line is not a `g_language` setting (comments don't match).
fn language_line_is_english(line: &[u8]) -> Option<bool> {
    let line = line.trim_ascii_start();
    let name = b"g_language";
    if line.len() < name.len() || !line[..name.len()].eq_ignore_ascii_case(name) {
        return None;
    }
    let rest = line[name.len()..].trim_ascii_start();
    let value = rest.strip_prefix(b"=")?;
    Some(value.trim_ascii().eq_ignore_ascii_case(b"english"))
}

/// Return the new contents of USER.cfg, or `None` if it needs no change.
/// Only `g_language` lines are touched; every other byte is preserved,
/// including line endings, encoding and any other customizations.
fn apply_language_setting(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len() + 32);
    let mut found = false;
    let mut changed = false;
    for raw in data.split_inclusive(|&b| b == b'\n') {
        let body_len = raw.trim_ascii_end().len();
        let (body, eol) = raw.split_at(body_len);
        match language_line_is_english(body) {
            Some(false) => {
                found = true;
                changed = true;
                out.extend_from_slice(LANGUAGE_LINE.as_bytes());
                out.extend_from_slice(eol);
            }
            Some(true) => {
                found = true;
                out.extend_from_slice(raw);
            }
            None => out.extend_from_slice(raw),
        }
    }
    if !found {
        let eol: &[u8] = if data.is_empty() || data.windows(2).any(|w| w == b"\r\n") {
            b"\r\n"
        } else if data.contains(&b'\n') {
            b"\n"
        } else {
            b"\r\n"
        };
        if !data.is_empty() && !data.ends_with(b"\n") {
            out.extend_from_slice(eol);
        }
        out.extend_from_slice(LANGUAGE_LINE.as_bytes());
        out.extend_from_slice(eol);
        changed = true;
    }
    changed.then_some(out)
}

/// Make sure USER.cfg sets `g_language = english`, touching nothing else.
fn manage_user_cfg(live: &Path) -> Result<(), String> {
    let target = live.join("USER.cfg");
    let data = match fs::read(&target) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("read USER.cfg: {e}")),
    };
    match apply_language_setting(&data) {
        Some(new) => fs::write(&target, new).map_err(|e| format!("write USER.cfg: {e}")),
        None => Ok(()),
    }
}

fn install(ui: Ui, cfg: &Config, live: &Path, rel: &Release, tmp: &Path, manage: bool) -> Result<(), String> {
    fs::create_dir_all(tmp).map_err(|e| format!("temp dir: {e}"))?;
    let zip = tmp.join(cfg.str_or("asset_name", "StarStrings-LIVE.zip"));

    set_status(ui, "Downloading StarStrings update...", 20);
    curl_download(ui, &rel.url, &zip, rel.size)?;

    set_status(ui, "Verifying SHA256...", 60);
    let actual = sha256_file(&zip)?;
    if !rel.digest.is_empty() && !actual.eq_ignore_ascii_case(&rel.digest) {
        return Err("SHA256 mismatch - download rejected".into());
    }

    set_status(ui, "Extracting update...", 70);
    let extract = tmp.join("extracted");
    fs::create_dir_all(&extract).map_err(|e| format!("temp dir: {e}"))?;
    let out = hidden("tar.exe")
        .arg("-xf")
        .arg(&zip)
        .arg("-C")
        .arg(&extract)
        .output()
        .map_err(|e| format!("tar.exe failed to start: {e}"))?;
    if !out.status.success() {
        return Err(format!("extract failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let root = find_root(&extract, 2).ok_or("archive contains no Data folder")?;

    set_status(ui, "Installing files...", 85);
    copy_dir_recursive(&root.join("Data"), &live.join("Data"))?;
    if manage {
        manage_user_cfg(live)?;
    }

    set_status(ui, "Saving settings...", 95);
    cfg.set_str("installed_release", &rel.name);
    cfg.set_str("installed_sha256", &actual);
    cfg.set_str("installed_uploaded_at", &rel.updated_at);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    cfg.set_str("installed_on_unix", &now.to_string());
    Ok(())
}

fn update_flow(ui: Ui, cfg: &Config, live: &Path, manage: bool) -> Result<(), String> {
    set_status(ui, "Checking GitHub for updates...", 15);
    let rel = fetch_release(cfg)?;
    if is_up_to_date(cfg, live, &rel) {
        if manage {
            manage_user_cfg(live)?;
        }
        set_status(ui, "StarStrings is up to date.", 95);
        pause(600);
        return Ok(());
    }
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("StarStringsUpdater-{}-{nanos}", std::process::id()));
    let result = install(ui, cfg, live, &rel, &tmp, manage);
    let _ = fs::remove_dir_all(&tmp);
    result
}

fn launch_launcher(cfg: &Config) -> Result<(), String> {
    let exe = cfg.str_or("rsi_launcher_exe", DEFAULT_LAUNCHER);
    let path = Path::new(&exe);
    if !path.is_file() {
        return Err(format!("RSI Launcher not found at {exe}"));
    }
    let mut cmd = Command::new(path);
    if let Some(dir) = path.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn().map(|_| ()).map_err(|e| format!("could not start RSI Launcher: {e}"))
}

fn run(ui: Ui) {
    let cfg = Config::open();
    cfg.init_defaults();

    match locate_live(ui, &cfg) {
        Some(live) => {
            let manage = decide_user_cfg(ui, &cfg);
            if let Err(e) = update_flow(ui, &cfg, &live, manage) {
                set_status(ui, &format!("Update skipped: {}", short_err(&e)), -1);
                pause(2500);
            }
        }
        None => {
            set_status(ui, "No Star Citizen folder selected - skipping update.", -1);
            pause(2000);
        }
    }

    if cfg.bool_or("launch_after_run", true) {
        set_status(ui, "Launching RSI Launcher...", 100);
        match launch_launcher(&cfg) {
            Ok(()) => pause(500),
            Err(e) => {
                set_status(ui, &short_err(&e), 100);
                pause(3000);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

fn main() {
    unsafe {
        InitCommonControlsEx(&InitCommonControlsEx { size: 8, icc: 0x20 }); // ICC_PROGRESS_CLASS
        let inst = GetModuleHandleW(null());
        let class = wide("StarStringsUpdaterWindow");
        let wc = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            instance: inst,
            icon: load_app_icon(inst, false),
            cursor: LoadCursorW(null_mut(), 32512 as *const u16), // IDC_ARROW
            background: 16usize as *mut c_void,                    // COLOR_BTNFACE + 1
            menu_name: null(),
            class_name: class.as_ptr(),
            icon_sm: load_app_icon(inst, true),
        };
        if RegisterClassExW(&wc) == 0 {
            return;
        }

        let (cw, ch) = (420, 84);
        let mut r = Rect { left: 0, top: 0, right: cw, bottom: ch };
        AdjustWindowRectEx(&mut r, WS_CAPTION_SYSMENU, 0, 0);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let x = (GetSystemMetrics(0) - w) / 2;
        let y = (GetSystemMetrics(1) - h) / 2;

        let title = wide("StarStrings Updater");
        let hwnd = CreateWindowExW(
            0, class.as_ptr(), title.as_ptr(), WS_CAPTION_SYSMENU, x, y, w, h,
            null_mut(), null_mut(), inst, null_mut(),
        );
        if hwnd.is_null() {
            return;
        }
        let static_cls = wide("STATIC");
        let bar_cls = wide("msctls_progress32");
        let text = wide("Starting...");
        let empty = wide("");
        let label = CreateWindowExW(
            0, static_cls.as_ptr(), text.as_ptr(), WS_CHILD_VISIBLE, 16, 14, cw - 32, 20,
            hwnd, null_mut(), inst, null_mut(),
        );
        let bar = CreateWindowExW(
            0, bar_cls.as_ptr(), empty.as_ptr(), WS_CHILD_VISIBLE, 16, 44, cw - 32, 22,
            hwnd, null_mut(), inst, null_mut(),
        );
        SendMessageW(label, WM_SETFONT, GetStockObject(17) as usize, 1); // DEFAULT_GUI_FONT
        SendMessageW(bar, PBM_SETRANGE32, 0, 100);
        SendMessageW(bar, PBM_SETPOS, 0, 0);
        ShowWindow(hwnd, 5); // SW_SHOW
        UpdateWindow(hwnd);

        let ui = Ui { main: hwnd as usize, label: label as usize, bar: bar as usize };
        thread::spawn(move || {
            let _ = std::panic::catch_unwind(move || run(ui));
            ALLOW_CLOSE.store(true, Ordering::SeqCst);
            PostMessageW(ui.main as Hwnd, WM_CLOSE, 0, 0);
        });

        let mut msg = Msg { hwnd: null_mut(), message: 0, wparam: 0, lparam: 0, time: 0, pt_x: 0, pt_y: 0, private: 0 };
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha(data: &[u8]) -> String {
        let mut h = Sha256::new();
        h.update(data);
        h.finish()
    }

    #[test]
    fn sha256_vectors() {
        assert_eq!(sha(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let long = vec![b'a'; 1_000_000];
        assert_eq!(sha(&long), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
        // chunked updates cross block boundaries
        let mut h = Sha256::new();
        for chunk in long.chunks(777) {
            h.update(chunk);
        }
        assert_eq!(h.finish(), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    }

    #[test]
    fn user_cfg_only_touches_language_line() {
        let a = |s: &str| apply_language_setting(s.as_bytes()).map(|v| String::from_utf8(v).unwrap());
        // missing / empty file
        assert_eq!(a(""), Some("g_language = english\r\n".into()));
        // append, preserving everything and the file's line-ending style
        assert_eq!(a("r_width = 1\nr_height = 2"), Some("r_width = 1\nr_height = 2\ng_language = english\n".into()));
        assert_eq!(a("r_width = 1\r\n"), Some("r_width = 1\r\ng_language = english\r\n".into()));
        // commented-out setting is not a g_language setting
        assert_eq!(a("-- g_language = german\r\n"), Some("-- g_language = german\r\ng_language = english\r\n".into()));
        // already english (any spacing/case): untouched
        assert_eq!(a("x = 1\r\n  G_Language=English \r\ny = 2\r\n"), None);
        // other language: only that line changes
        assert_eq!(
            a("x = 1\r\ng_language = german\r\ny = 2\r\n"),
            Some("x = 1\r\ng_language = english\r\ny = 2\r\n".into())
        );
        // non-UTF-8 bytes elsewhere survive untouched
        let mut data = vec![0xEF, 0xBB, 0xBF, 0xE9, b'\n'];
        data.extend_from_slice(b"g_language = fr\n");
        let out = apply_language_setting(&data).unwrap();
        assert_eq!(&out[..5], &[0xEF, 0xBB, 0xBF, 0xE9, b'\n']);
        assert_eq!(&out[5..], b"g_language = english\n");
    }

    #[test]
    fn json_extraction() {
        let j = r#"{"author":{"name":"x"},"name":"v1 \"q\"","assets":[{"name":"a.zip","size":5},{"name":"StarStrings-LIVE.zip","digest":"sha256:AB","size":12,"browser_download_url":"https://x/y"}]}"#;
        assert_eq!(json_string(obj_get(j, "name").unwrap()), "v1 \"q\"");
        let items = arr_items(obj_get(j, "assets").unwrap());
        assert_eq!(items.len(), 2);
        assert_eq!(json_string(obj_get(items[1], "digest").unwrap()), "sha256:AB");
        assert_eq!(obj_get(items[1], "size").unwrap(), "12");
    }
}
