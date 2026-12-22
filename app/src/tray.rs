//! System tray icon: left-click opens the window, right-click shows a menu (Open DeKrisp / Quit).
//!
//! Runs on its own thread with its own hidden message window, so it keeps working while the main window is
//! hidden. Closing the window (X) hides it to the tray; only "Quit" in this menu ends the app.

use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering},
    },
    thread,
    time::Duration,
};

use eframe::egui;
use windows_sys::Win32::{
    Foundation::*,
    System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW},
    UI::{Shell::*, WindowsAndMessaging::*},
};

/// Set when the user chose Quit; the window code then closes for real instead of hiding.
pub static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);

static CTX: OnceLock<egui::Context> = OnceLock::new();
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

const WM_TRAY: u32 = WM_APP + 1;
const ID_OPEN: usize = 1;
const ID_QUIT: usize = 2;
const TRAY_UID: u32 = 1;
const TRAY_CLASS: &str = "DeKrispTrayWindow";
const MAIN_CLASS: &str = "Window Class";
const MAIN_TITLE: &str = "DeKrisp";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Start the tray icon thread. `ctx` is used to wake the main window when Quit is chosen.
pub fn spawn(ctx: egui::Context) {
    let _ = CTX.set(ctx);
    let _ = thread::Builder::new().name("dekrisp-tray".into()).spawn(run);
}

fn main_window() -> HWND {
    let (class, title) = (wide(MAIN_CLASS), wide(MAIN_TITLE));
    unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) }
}

/// Show the main window (also when it is hidden in the tray or minimised) and bring it to the front.
pub fn show_main() {
    let h = main_window();
    if h.is_null() {
        return;
    }
    unsafe {
        ShowWindow(h, SW_SHOW);
        ShowWindow(h, SW_RESTORE);
        SetForegroundWindow(h);
    }
}

/// Hide the main window; it then lives only in the tray (no taskbar button).
pub fn hide_main() {
    let h = main_window();
    if !h.is_null() {
        unsafe { ShowWindow(h, SW_HIDE) };
    }
}

/// Remove the tray icon (otherwise Windows keeps a dead icon until the mouse passes over it).
pub fn remove_icon() {
    let h = TRAY_HWND.load(Ordering::SeqCst) as HWND;
    if h.is_null() {
        return;
    }
    unsafe {
        let mut nid: NOTIFYICONDATAW = zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = h;
        nid.uID = TRAY_UID;
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn request_quit() {
    QUIT_REQUESTED.store(true, Ordering::SeqCst);
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
    // If the window cannot react (it is hidden and not drawing), do not hang: leave after a moment.
    // Settings are saved a fraction of a second after every change, and the audio engine is tied to this
    // process, so it stops with us.
    thread::spawn(|| {
        thread::sleep(Duration::from_millis(2500));
        remove_icon();
        std::process::exit(0);
    });
}

unsafe fn load_icon() -> HICON {
    let icon = unsafe {
        LoadImageW(
            GetModuleHandleW(null()),
            1usize as *const u16, // the icon embedded by build.rs has resource id 1
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        )
    };
    if icon.is_null() { unsafe { LoadIconW(null_mut(), IDI_APPLICATION) } } else { icon }
}

unsafe fn add_icon(hwnd: HWND) {
    unsafe {
        let mut nid: NOTIFYICONDATAW = zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_UID;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = load_icon();
        let tip: Vec<u16> = "DeKrisp".encode_utf16().collect();
        nid.szTip[..tip.len()].copy_from_slice(&tip);
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

unsafe fn show_menu(hwnd: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        let open = wide("Open DeKrisp");
        let quit = wide("Quit");
        AppendMenuW(menu, MF_STRING, ID_OPEN, open.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, ID_QUIT, quit.as_ptr());
        SetMenuDefaultItem(menu, ID_OPEN as u32, 0);
        let mut pt: POINT = zeroed();
        GetCursorPos(&mut pt);
        // The menu only closes when clicking elsewhere if our window is the foreground window.
        SetForegroundWindow(hwnd);
        TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_TRAY {
            match (lparam as u32) & 0xFFFF {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => show_main(),
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                _ => {}
            }
            return 0;
        }
        if msg == WM_COMMAND {
            match wparam & 0xFFFF {
                ID_OPEN => show_main(),
                ID_QUIT => request_quit(),
                _ => {}
            }
            return 0;
        }
        let created = TASKBAR_CREATED.load(Ordering::SeqCst);
        if created != 0 && msg == created {
            // Explorer restarted: its tray is empty again.
            add_icon(hwnd);
            return 0;
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

/// Ask Windows to draw our popup menu in dark mode on Windows 10 1903+ / 11 (undocumented uxtheme ordinals,
/// the same trick other apps use; ignored if unavailable).
unsafe fn allow_dark_menus() {
    unsafe {
        let lib = LoadLibraryW(wide("uxtheme.dll").as_ptr());
        if lib.is_null() {
            return;
        }
        if let Some(f) = GetProcAddress(lib, 135usize as *const u8) {
            let set_preferred_app_mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            set_preferred_app_mode(1); // AllowDark
        }
        if let Some(f) = GetProcAddress(lib, 136usize as *const u8) {
            let flush_menu_themes: unsafe extern "system" fn() = std::mem::transmute(f);
            flush_menu_themes();
        }
    }
}

fn run() {
    unsafe {
        allow_dark_menus();
        let hinst = GetModuleHandleW(null());
        let class = wide(TRAY_CLASS);
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(wnd_proc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        // A hidden window (never shown, zero size): receives the tray's messages.
        let hwnd = CreateWindowExW(0, class.as_ptr(), wide("DeKrisp tray").as_ptr(), 0, 0, 0, 0, 0, null_mut(), null_mut(), hinst, null());
        if hwnd.is_null() {
            return;
        }
        TRAY_HWND.store(hwnd as isize, Ordering::SeqCst);
        TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Ordering::SeqCst);
        add_icon(hwnd);

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
