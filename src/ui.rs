//! Shared Win32 UI plumbing: DPI scaling, light/dark theme, fonts, windows and
//! controls.

use crate::config::{Config, HKCU, ROOT};
use crate::ffi::*;
use crate::log::log;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::Mutex;

static DPI: AtomicI32 = AtomicI32::new(96);
static DARK: AtomicBool = AtomicBool::new(false);
static BG_BRUSH: AtomicUsize = AtomicUsize::new(0);
static FONTS: [AtomicUsize; 3] = [AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0)];

pub const FONT_UI: usize = 0;
pub const FONT_BOLD: usize = 1;
pub const FONT_TITLE: usize = 2;

/// Static labels with an id at or above this are drawn in the muted colour.
pub const MUTED_ID_BASE: i32 = 5000;

const PERSONALIZE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";

static EDIT_BRUSH: AtomicUsize = AtomicUsize::new(0);

pub struct Palette {
    pub edit: u32,
    pub bg: u32,
    pub fg: u32,
    pub muted: u32,
    pub accent: u32,
    pub track: u32,
}

pub fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | g << 8 | b << 16
}

pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

pub fn palette() -> Palette {
    if is_dark() {
        Palette { edit: rgb(48, 48, 48), bg: rgb(32, 32, 32), fg: rgb(238, 238, 238), muted: rgb(150, 150, 150), accent: rgb(0, 190, 240), track: rgb(60, 60, 60) }
    } else {
        Palette { edit: rgb(255, 255, 255), bg: rgb(243, 243, 243), fg: rgb(24, 24, 24), muted: rgb(100, 100, 100), accent: rgb(0, 150, 200), track: rgb(216, 216, 216) }
    }
}

/// Scale a 96-dpi measurement to the system DPI.
pub fn sx(v: i32) -> i32 {
    (v * DPI.load(Ordering::Relaxed) + 48) / 96
}

fn make_font(points: i32, weight: i32) -> usize {
    let height = -(points * DPI.load(Ordering::Relaxed) / 72);
    let face = wide("Segoe UI");
    // DEFAULT_CHARSET = 1, CLEARTYPE_QUALITY = 5
    unsafe { CreateFontW(height, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr()) as usize }
}

/// Call once at startup, before creating any window.
pub fn init() {
    unsafe {
        DPI.store((GetDpiForSystem() as i32).max(96), Ordering::Relaxed);
        // `theme` = auto (follow Windows, the default) | dark | light. Read without
        // creating the settings key, so merely opening a window leaves no trace.
        let theme = Config::open_read(HKCU, ROOT).get_str("theme").unwrap_or_default();
        let dark = match theme.trim().to_ascii_lowercase().as_str() {
            "dark" => true,
            "light" => false,
            _ => Config::open(PERSONALIZE).get_dword("AppsUseLightTheme") == Some(0),
        };
        DARK.store(dark, Ordering::Relaxed);

        // uxtheme ordinal 135 = SetPreferredAppMode(AllowDark); lets common
        // controls render dark when the system is dark.
        let lib = LoadLibraryW(wide("uxtheme.dll").as_ptr());
        if !lib.is_null() {
            let f = GetProcAddress(lib, 135usize as *const u8);
            if !f.is_null() {
                let set_mode: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
                set_mode(1);
            }
        }

        InitCommonControlsEx(&InitCommonControlsEx { size: 8, icc: 0x20 }); // ICC_PROGRESS_CLASS
        BG_BRUSH.store(CreateSolidBrush(palette().bg) as usize, Ordering::Relaxed);
        EDIT_BRUSH.store(CreateSolidBrush(palette().edit) as usize, Ordering::Relaxed);
        FONTS[FONT_UI].store(make_font(9, 400), Ordering::Relaxed);
        FONTS[FONT_BOLD].store(make_font(10, 700), Ordering::Relaxed);
        FONTS[FONT_TITLE].store(make_font(15, 700), Ordering::Relaxed);
    }
}

/// Window procedure fallback: themed colours for static text and buttons.
pub fn default_proc(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        match msg {
            WM_CTLCOLOREDIT => {
                let p = palette();
                SetTextColor(wp as *mut c_void, p.fg);
                SetBkColor(wp as *mut c_void, p.edit);
                EDIT_BRUSH.load(Ordering::Relaxed) as isize
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                let p = palette();
                let ctl = lp as Hwnd;
                let muted = GetDlgCtrlID(ctl) >= MUTED_ID_BASE;
                SetTextColor(wp as *mut c_void, if muted { p.muted } else { p.fg });
                SetBkMode(wp as *mut c_void, 1); // TRANSPARENT
                BG_BRUSH.load(Ordering::Relaxed) as isize
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

pub fn load_icon(cx: i32, cy: i32) -> *mut c_void {
    // Resource id 1 is the application icon embedded by build.rs.
    unsafe { LoadImageW(GetModuleHandleW(null()), 1usize as *const u16, 1, cx, cy, 0) }
}

fn dark_title_bar(hwnd: Hwnd) {
    let on: i32 = is_dark() as i32;
    unsafe {
        DwmSetWindowAttribute(hwnd, 20, &on as *const i32 as *const c_void, 4); // DWMWA_USE_IMMERSIVE_DARK_MODE
    }
}

/// Create a centred, fixed-size window whose client area is `cw` x `ch`
/// (in 96-dpi units).
pub fn create_window(class: &str, proc_: WndProc, title: &str, cw: i32, ch: i32, topmost: bool) -> Hwnd {
    unsafe {
        let inst = GetModuleHandleW(null());
        let cls = wide(class);
        let wc = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            wnd_proc: proc_,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            instance: inst,
            icon: load_icon(GetSystemMetrics(11), GetSystemMetrics(12)), // SM_CXICON, SM_CYICON
            cursor: LoadCursorW(null_mut(), 32512 as *const u16),         // IDC_ARROW
            background: BG_BRUSH.load(Ordering::Relaxed) as *mut c_void,
            menu_name: null(),
            class_name: cls.as_ptr(),
            icon_sm: load_icon(GetSystemMetrics(49), GetSystemMetrics(50)), // SM_CXSMICON, SM_CYSMICON
        };
        RegisterClassExW(&wc);

        let ex = if topmost { WS_EX_TOPMOST } else { 0 };
        let mut r = Rect { left: 0, top: 0, right: sx(cw), bottom: sx(ch) };
        AdjustWindowRectEx(&mut r, WS_CAPTION_SYSMENU, 0, ex);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let x = (GetSystemMetrics(0) - w) / 2;
        let y = (GetSystemMetrics(1) - h) / 2;
        let t = wide(title);
        let hwnd = CreateWindowExW(
            ex, cls.as_ptr(), t.as_ptr(), WS_CAPTION_SYSMENU, x, y, w, h,
            null_mut(), null_mut(), inst, null_mut(),
        );
        if !hwnd.is_null() {
            dark_title_bar(hwnd);
        }
        hwnd
    }
}

/// Create a child control. Position and size are in 96-dpi units.
pub fn ctl(parent: Hwnd, class: &str, text: &str, style: u32, x: i32, y: i32, w: i32, h: i32, id: i32, font: usize) -> Hwnd {
    unsafe {
        let (c, t) = (wide(class), wide(text));
        let hwnd = CreateWindowExW(
            0, c.as_ptr(), t.as_ptr(), WS_CHILD_VISIBLE | style, sx(x), sx(y), sx(w), sx(h),
            parent, id as isize as *mut c_void, GetModuleHandleW(null()), null_mut(),
        );
        SendMessageW(hwnd, WM_SETFONT, FONTS[font].load(Ordering::Relaxed), 1);
        if is_dark() && class == "BUTTON" && style & 0xF == BS_AUTORADIOBUTTON {
            // The dark button theme leaves radio-button text black; without a
            // visual style the text takes the colour from WM_CTLCOLORBTN.
            SetWindowTheme(hwnd, wide("").as_ptr(), wide("").as_ptr());
        } else if is_dark() && class == "BUTTON" {
            SetWindowTheme(hwnd, wide("DarkMode_Explorer").as_ptr(), null());
        } else if is_dark() && class == "EDIT" {
            SetWindowTheme(hwnd, wide("DarkMode_CFD").as_ptr(), null());
        }
        hwnd
    }
}

/// An application-icon picture control of `size` x `size` (96-dpi units).
pub fn icon_ctl(parent: Hwnd, x: i32, y: i32, size: i32, id: i32) -> Hwnd {
    let hwnd = ctl(parent, "STATIC", "", SS_ICON, x, y, size, size, id, FONT_UI);
    unsafe {
        SendMessageW(hwnd, STM_SETIMAGE, 1, load_icon(sx(size), sx(size)) as isize);
    }
    hwnd
}

/// Flat progress bar in the accent colour.
pub fn style_progress(bar: Hwnd) {
    let p = palette();
    unsafe {
        SetWindowTheme(bar, wide("").as_ptr(), wide("").as_ptr()); // drop visual styles so colours apply
        SendMessageW(bar, PBM_SETBARCOLOR, 0, p.accent as isize);
        SendMessageW(bar, PBM_SETBKCOLOR, 0, p.track as isize);
        SendMessageW(bar, PBM_SETRANGE32, 0, 100);
        SendMessageW(bar, PBM_SETPOS, 0, 0);
    }
}

pub fn set_text(hwnd: Hwnd, text: &str) {
    let w = wide(text);
    unsafe {
        SetWindowTextW(hwnd, w.as_ptr());
    }
}

/// Show the window and run its message loop until it is destroyed.
/// Keyboard navigation (Tab, Enter, Esc) works via `IsDialogMessageW`.
pub fn run_window(hwnd: Hwnd) {
    unsafe {
        ShowWindow(hwnd, 5); // SW_SHOW
        UpdateWindow(hwnd);
        SetForegroundWindow(hwnd);
        let mut msg = Msg::new();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

pub fn message_box(owner: Hwnd, text: &str, flags: u32) -> i32 {
    unsafe { MessageBoxW(owner, wide(text).as_ptr(), wide("StarStrings Updater").as_ptr(), flags) }
}

/// Handles of the progress window's controls, usable from the worker thread.
#[derive(Clone, Copy)]
pub struct Ui {
    pub main: usize,
    pub label: usize,
    pub bar: usize,
}

/// Update the status text and (if `pct >= 0`) the progress bar.
pub fn set_status(ui: Ui, text: &str, pct: i32) {
    // Progress ticks repeat the same text; only log changes.
    static LAST: Mutex<String> = Mutex::new(String::new());
    if let Ok(mut last) = LAST.lock() {
        if *last != text {
            log(text);
            *last = text.to_string();
        }
    }
    set_text(ui.label as Hwnd, text);
    if pct >= 0 {
        unsafe {
            SendMessageW(ui.bar as Hwnd, PBM_SETPOS, pct as usize, 0);
        }
    }
}
