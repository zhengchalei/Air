//! Native Win32 notification-area icon with a small context menu
//! ("显示主窗口" / "退出 Air"). Runs its own message pump on a dedicated thread.

#![cfg(windows)]

use std::ffi::c_void;
use std::sync::OnceLock;

use flume::Sender;
use windows_sys::Win32::Foundation::{GetLastError, HWND, HINSTANCE, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, HGDIOBJ,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DispatchMessageW, GetCursorPos, GetMessageW, ICONINFO, MF_SEPARATOR, MF_STRING, MSG,
    PostMessageW, PostQuitMessage, RegisterClassExW, SetForegroundWindow, TPM_RIGHTBUTTON, TrackPopupMenu,
    TranslateMessage, WM_APP, WM_COMMAND, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP,
    WNDCLASSEXW,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

/// Events the tray sends to the UI thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    Show,
    Quit,
}

static TRAY_EVENTS: OnceLock<Sender<TrayEvent>> = OnceLock::new();

const WM_TRAYICON: u32 = WM_APP + 1;
const ID_SHOW: u32 = 1;
const ID_QUIT: u32 = 2;
const TRAY_CLASS: &str = "AirTrayWindow";
const TRAY_TIP: &str = "Air · 英雄联盟助手";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn send(event: TrayEvent) {
    if let Some(sender) = TRAY_EVENTS.get() {
        let _ = sender.send(event);
    }
}

/// Start the tray thread. Returns false if the thread cannot be spawned.
pub fn spawn(events: Sender<TrayEvent>) -> bool {
    if TRAY_EVENTS.set(events).is_err() {
        return false;
    }
    std::thread::Builder::new()
        .name("air-tray".to_owned())
        .spawn(tray_thread)
        .is_ok()
}

unsafe fn show_context_menu(hwnd: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let show = wide("显示主窗口");
        let quit = wide("退出 Air");
        AppendMenuW(menu, MF_STRING, ID_SHOW as usize, show.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, ID_QUIT as usize, quit.as_ptr());
        let mut point = POINT { x: 0, y: 0 };
        GetCursorPos(&mut point);
        // Required by the shell so the menu closes when clicking elsewhere.
        SetForegroundWindow(hwnd);
        TrackPopupMenu(menu, TPM_RIGHTBUTTON, point.x, point.y, 0, hwnd, std::ptr::null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_TRAYICON => {
                let event = (lparam & 0xFFFF) as u32;
                if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                    send(TrayEvent::Show);
                } else if event == WM_RBUTTONUP {
                    show_context_menu(hwnd);
                }
                0
            }
            WM_COMMAND => {
                match (wparam & 0xFFFF) as u32 {
                    ID_SHOW => send(TrayEvent::Show),
                    ID_QUIT => send(TrayEvent::Quit),
                    _ => {}
                }
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

/// Draw a 32×32 brand icon (pink→cyan gradient disc with a white spark) into an HICON.
unsafe fn create_tray_icon() -> *mut c_void {
    const SIZE: i32 = 32;
    unsafe {
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE, // top-down rows
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0, // BI_RGB
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(std::ptr::null_mut(), &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            return std::ptr::null_mut();
        }
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (SIZE * SIZE) as usize);
        let half = SIZE as f32 / 2.0;
        let radius = half - 1.0;
        for y in 0..SIZE {
            for x in 0..SIZE {
                let fx = x as f32 + 0.5 - half;
                let fy = y as f32 + 0.5 - half;
                let dist = (fx * fx + fy * fy).sqrt();
                let alpha = (radius + 1.0 - dist).clamp(0.0, 1.0);
                let t = ((fx + fy) / (SIZE as f32) + 0.5).clamp(0.0, 1.0);
                let mut r = lerp(0xF7 as f32, 0x4F as f32, t);
                let mut g = lerp(0x6C as f32, 0xD1 as f32, t);
                let mut b = lerp(0xA8 as f32, 0xE8 as f32, t);
                // Four-point spark made from a diamond plus thin cross spikes.
                let diamond = fx.abs() + fy.abs() < 8.0;
                let spike = (fx.abs() < 1.8 && fy.abs() < 12.5) || (fy.abs() < 1.8 && fx.abs() < 12.5);
                if diamond || spike {
                    r = 255.0;
                    g = 255.0;
                    b = 255.0;
                }
                let pr = (r * alpha) as u32;
                let pg = (g * alpha) as u32;
                let pb = (b * alpha) as u32;
                let pa = (alpha * 255.0) as u32;
                pixels[(y * SIZE + x) as usize] = (pa << 24) | (pr << 16) | (pg << 8) | pb;
            }
        }
        // AND mask: all zeros (the colour bitmap's alpha decides visibility).
        let mask_bits = [0_u8; 128];
        let mask = CreateBitmap(SIZE, SIZE, 1, 1, mask_bits.as_ptr().cast());
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: dib,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(dib as HGDIOBJ);
        if !mask.is_null() {
            DeleteObject(mask as HGDIOBJ);
        }
        icon
    }
}

fn tray_thread() {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(std::ptr::null());
        let class_name = wide(TRAY_CLASS);
        let window_name = wide("AirTray");
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        let atom = RegisterClassExW(&class);
        log::debug!("tray RegisterClassExW atom={atom} err={}", GetLastError());
        // A hidden top-level window (no WS_VISIBLE) so TrackPopupMenu can own the foreground.
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            window_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            log::warn!("tray CreateWindowExW failed err={}", GetLastError());
            return;
        }
        let loaded_icon = crate::winutil::load_app_icon(32);
        let shared_icon = !loaded_icon.is_null();
        let icon = if shared_icon { loaded_icon } else { create_tray_icon() };
        log::debug!("tray hwnd={hwnd:?} icon_null={} shared={shared_icon}", icon.is_null());
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = WM_TRAYICON;
        data.hIcon = icon;
        for (slot, unit) in data.szTip.iter_mut().zip(TRAY_TIP.encode_utf16().chain(std::iter::once(0))) {
            *slot = unit;
        }
        if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
            log::warn!("Shell_NotifyIconW(NIM_ADD) failed err={}", GetLastError());
            if !icon.is_null() && !shared_icon {
                DestroyIcon(icon);
            }
            return;
        }
        log::debug!("tray icon added");
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        Shell_NotifyIconW(NIM_DELETE, &data);
        if !icon.is_null() && !shared_icon {
            DestroyIcon(icon);
        }
    }
}
