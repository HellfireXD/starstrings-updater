//! Raw Win32 declarations (hand-written FFI; no crates).
#![allow(dead_code)]

use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;

pub type Hwnd = *mut c_void;
pub type Hinst = *mut c_void;
pub type Hkey = *mut c_void;
pub type WndProc = extern "system" fn(Hwnd, u32, usize, isize) -> isize;

pub fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

#[repr(C)]
pub struct WndClassExW {
    pub cb_size: u32,
    pub style: u32,
    pub wnd_proc: WndProc,
    pub cb_cls_extra: i32,
    pub cb_wnd_extra: i32,
    pub instance: Hinst,
    pub icon: *mut c_void,
    pub cursor: *mut c_void,
    pub background: *mut c_void,
    pub menu_name: *const u16,
    pub class_name: *const u16,
    pub icon_sm: *mut c_void,
}

#[repr(C)]
pub struct Msg {
    pub hwnd: Hwnd,
    pub message: u32,
    pub wparam: usize,
    pub lparam: isize,
    pub time: u32,
    pub pt_x: i32,
    pub pt_y: i32,
    pub private: u32,
}

impl Msg {
    pub fn new() -> Msg {
        Msg { hwnd: std::ptr::null_mut(), message: 0, wparam: 0, lparam: 0, time: 0, pt_x: 0, pt_y: 0, private: 0 }
    }
}

#[repr(C)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct InitCommonControlsEx {
    pub size: u32,
    pub icc: u32,
}

#[repr(C)]
pub struct BrowseInfoW {
    pub owner: Hwnd,
    pub root: *mut c_void,
    pub display_name: *mut u16,
    pub title: *const u16,
    pub flags: u32,
    pub callback: *const c_void,
    pub lparam: isize,
    pub image: i32,
}

#[repr(C)]
pub struct OpenFileNameW {
    pub size: u32,
    pub owner: Hwnd,
    pub instance: Hinst,
    pub filter: *const u16,
    pub custom_filter: *mut u16,
    pub max_custom_filter: u32,
    pub filter_index: u32,
    pub file: *mut u16,
    pub max_file: u32,
    pub file_title: *mut u16,
    pub max_file_title: u32,
    pub initial_dir: *const u16,
    pub title: *const u16,
    pub flags: u32,
    pub file_offset: u16,
    pub file_extension: u16,
    pub def_ext: *const u16,
    pub cust_data: isize,
    pub hook: *const c_void,
    pub template_name: *const u16,
    pub reserved: *mut c_void,
    pub reserved2: u32,
    pub flags_ex: u32,
}

#[repr(C)]
pub struct SystemTime {
    pub year: u16,
    pub month: u16,
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub millis: u16,
}

#[repr(C)]
pub struct ShellExecuteInfoW {
    pub size: u32,
    pub mask: u32,
    pub hwnd: Hwnd,
    pub verb: *const u16,
    pub file: *const u16,
    pub parameters: *const u16,
    pub directory: *const u16,
    pub show: i32,
    pub inst_app: Hinst,
    pub id_list: *mut c_void,
    pub class: *const u16,
    pub hkey_class: Hkey,
    pub hot_key: u32,
    pub icon_or_monitor: *mut c_void,
    pub process: *mut c_void,
}

#[repr(C)]
pub struct Guid {
    pub d1: u32,
    pub d2: u16,
    pub d3: u16,
    pub d4: [u8; 8],
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetLocalTime(st: *mut SystemTime);
    pub fn GetCurrentProcess() -> *mut c_void;
    pub fn WaitForSingleObject(handle: *mut c_void, ms: u32) -> u32;
    pub fn GetExitCodeProcess(handle: *mut c_void, code: *mut u32) -> i32;
    pub fn CloseHandle(handle: *mut c_void) -> i32;
    pub fn GetLastError() -> u32;
    pub fn GetModuleHandleW(name: *const u16) -> Hinst;
    pub fn LoadLibraryW(name: *const u16) -> *mut c_void;
    pub fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassExW(wc: *const WndClassExW) -> u16;
    pub fn CreateWindowExW(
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
    pub fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    pub fn UpdateWindow(hwnd: Hwnd) -> i32;
    pub fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    pub fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
    pub fn IsWindowEnabled(hwnd: Hwnd) -> i32;
    pub fn TranslateMessage(msg: *const Msg) -> i32;
    pub fn DispatchMessageW(msg: *const Msg) -> isize;
    pub fn DefWindowProcW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize;
    pub fn PostQuitMessage(code: i32);
    pub fn DestroyWindow(hwnd: Hwnd) -> i32;
    pub fn PostMessageW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> i32;
    pub fn SendMessageW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize;
    pub fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> i32;
    pub fn GetSystemMetrics(index: i32) -> i32;
    pub fn AdjustWindowRectEx(rect: *mut Rect, style: u32, menu: i32, ex_style: u32) -> i32;
    pub fn LoadCursorW(inst: Hinst, name: *const u16) -> *mut c_void;
    pub fn LoadImageW(inst: Hinst, name: *const u16, ty: u32, cx: i32, cy: i32, flags: u32) -> *mut c_void;
    pub fn IsDialogMessageW(hwnd: Hwnd, msg: *const Msg) -> i32;
    pub fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    pub fn GetDlgItem(hwnd: Hwnd, id: i32) -> Hwnd;
    pub fn GetDlgCtrlID(hwnd: Hwnd) -> i32;
    pub fn EnableWindow(hwnd: Hwnd, enable: i32) -> i32;
    pub fn MessageBoxW(hwnd: Hwnd, text: *const u16, caption: *const u16, flags: u32) -> i32;
    pub fn GetAsyncKeyState(key: i32) -> i16;
    pub fn GetDpiForSystem() -> u32;
    pub fn GetWindowTextW(hwnd: Hwnd, text: *mut u16, max: i32) -> i32;
    pub fn GetFocus() -> Hwnd;
    pub fn SetFocus(hwnd: Hwnd) -> Hwnd;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateSolidBrush(color: u32) -> *mut c_void;
    pub fn SetTextColor(hdc: *mut c_void, color: u32) -> u32;
    pub fn SetBkMode(hdc: *mut c_void, mode: i32) -> i32;
    pub fn SetBkColor(hdc: *mut c_void, color: u32) -> u32;
    pub fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_family: u32,
        face: *const u16,
    ) -> *mut c_void;
}

#[link(name = "comctl32")]
extern "system" {
    pub fn InitCommonControlsEx(icc: *const InitCommonControlsEx) -> i32;
}

#[link(name = "comdlg32")]
extern "system" {
    pub fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
}

#[link(name = "uxtheme")]
extern "system" {
    pub fn SetWindowTheme(hwnd: Hwnd, sub_app: *const u16, sub_id_list: *const u16) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmSetWindowAttribute(hwnd: Hwnd, attr: u32, value: *const c_void, size: u32) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    pub fn SHBrowseForFolderW(bi: *mut BrowseInfoW) -> *mut c_void;
    pub fn SHGetPathFromIDListW(pidl: *mut c_void, path: *mut u16) -> i32;
    pub fn SHGetFolderPathW(owner: Hwnd, csidl: i32, token: *mut c_void, flags: u32, path: *mut u16) -> i32;
    pub fn ShellExecuteExW(info: *mut ShellExecuteInfoW) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    pub fn CoInitializeEx(reserved: *const c_void, flags: u32) -> i32;
    pub fn CoUninitialize();
    pub fn CoTaskMemFree(ptr: *mut c_void);
    pub fn CoCreateInstance(clsid: *const Guid, outer: *mut c_void, ctx: u32, iid: *const Guid, out: *mut *mut c_void) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegCreateKeyExW(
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
    pub fn RegQueryValueExW(
        key: Hkey,
        name: *const u16,
        reserved: *mut u32,
        ty: *mut u32,
        data: *mut u8,
        size: *mut u32,
    ) -> i32;
    pub fn RegSetValueExW(
        key: Hkey,
        name: *const u16,
        reserved: u32,
        ty: u32,
        data: *const u8,
        size: u32,
    ) -> i32;
    pub fn RegDeleteValueW(key: Hkey, name: *const u16) -> i32;
    pub fn RegCloseKey(key: Hkey) -> i32;
    pub fn RegOpenKeyExW(key: Hkey, subkey: *const u16, options: u32, sam: u32, result: *mut Hkey) -> i32;
    pub fn RegDeleteTreeW(key: Hkey, subkey: *const u16) -> i32;
    pub fn OpenProcessToken(process: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
    pub fn GetTokenInformation(token: *mut c_void, class: u32, info: *mut c_void, len: u32, ret_len: *mut u32) -> i32;
}

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_SETFONT: u32 = 0x0030;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const EN_KILLFOCUS: usize = 0x0200;
pub const EN_CHANGE: usize = 0x0300;
pub const EM_LIMITTEXT: u32 = 0x00C5;
pub const ES_CENTER: u32 = 0x0001;
pub const ES_AUTOHSCROLL: u32 = 0x0080;
pub const ES_NUMBER: u32 = 0x2000;
pub const WS_BORDER: u32 = 0x0080_0000;
pub const WM_CTLCOLORBTN: u32 = 0x0135;
pub const WM_CTLCOLORSTATIC: u32 = 0x0138;
pub const DM_GETDEFID: u32 = 0x0400;
pub const DC_HASDEFID: usize = 0x534B;

pub const BM_GETCHECK: u32 = 0x00F0;
pub const BM_SETCHECK: u32 = 0x00F1;
pub const STM_SETIMAGE: u32 = 0x0172;
pub const PBM_SETPOS: u32 = 0x0402;
pub const PBM_SETRANGE32: u32 = 0x0406;
pub const PBM_SETBARCOLOR: u32 = 0x0409;
pub const PBM_SETBKCOLOR: u32 = 0x2001;

pub const WS_CHILD_VISIBLE: u32 = 0x5000_0000;
pub const WS_TABSTOP: u32 = 0x0001_0000;
pub const WS_CAPTION_SYSMENU: u32 = 0x00C0_0000 | 0x0008_0000;
pub const WS_EX_TOPMOST: u32 = 0x0000_0008;

pub const BS_PUSHBUTTON: u32 = 0;
pub const BS_DEFPUSHBUTTON: u32 = 1;
pub const BS_AUTOCHECKBOX: u32 = 3;
pub const BS_AUTORADIOBUTTON: u32 = 9;
pub const WS_GROUP: u32 = 0x0002_0000;
pub const MB_RETRYCANCEL: u32 = 5;
pub const IDRETRY: i32 = 4;
pub const SW_HIDE: i32 = 0;
pub const SW_SHOW: i32 = 5;
pub const BS_AUTO3STATE: u32 = 6;
pub const SS_ICON: u32 = 0x0003;
pub const SS_NOPREFIX: u32 = 0x0080;
pub const SS_PATHELLIPSIS: u32 = 0x8000;

pub const MB_OK: u32 = 0;
pub const MB_YESNO: u32 = 4;
pub const MB_ICONWARNING: u32 = 0x30;
pub const MB_ICONQUESTION: u32 = 0x20;
pub const MB_DEFBUTTON2: u32 = 0x100;
pub const IDYES: i32 = 6;

pub const ID_OK: usize = 1;
pub const ID_CANCEL: usize = 2;
