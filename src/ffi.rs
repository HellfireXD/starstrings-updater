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

#[link(name = "kernel32")]
extern "system" {
    pub fn GetLocalTime(st: *mut SystemTime);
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
}

#[link(name = "ole32")]
extern "system" {
    pub fn CoInitializeEx(reserved: *const c_void, flags: u32) -> i32;
    pub fn CoUninitialize();
    pub fn CoTaskMemFree(ptr: *mut c_void);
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
pub const BS_AUTO3STATE: u32 = 6;
pub const SS_ICON: u32 = 0x0003;
pub const SS_NOPREFIX: u32 = 0x0080;

pub const MB_OK: u32 = 0;
pub const MB_YESNO: u32 = 4;
pub const MB_ICONWARNING: u32 = 0x30;
pub const MB_ICONQUESTION: u32 = 0x20;
pub const MB_DEFBUTTON2: u32 = 0x100;
pub const IDYES: i32 = 6;

pub const ID_OK: usize = 1;
pub const ID_CANCEL: usize = 2;
