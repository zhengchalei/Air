//! Small Windows helpers: elevation check, relaunch as administrator, showing /
//! hiding the main window (used by the tray integration) and docking the side
//! mini window to the right edge of the League client window.

#![cfg(windows)]

use std::ffi::c_void;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GWL_EXSTYLE, GW_OWNER, GetSystemMetrics, GetWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOPMOST, ICON_BIG, ICON_SMALL, IMAGE_ICON, IsIconic,
    IsWindow, IsWindowVisible, IsZoomed, LR_DEFAULTCOLOR, LR_SHARED, LoadImageW, MoveWindow, SM_CXICON, SM_CXSMICON,
    SW_HIDE, SW_RESTORE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_SETICON, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST,
};

/// Logical width of the docked side mini window.
pub const MINI_WIDTH: f32 = 340.0;
/// Largest logical height of the docked side mini window. The panel is a
/// compact sidebar, so it stays capped even when the League client is
/// maximized on a tall monitor (content inside scrolls).
pub const MINI_MAX_HEIGHT: f32 = 720.0;
/// Window title of Air's main window.
const MAIN_TITLE: &str = "Air";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// True when the current process runs with an elevated (administrator) token.
pub fn is_elevated() -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token: *mut c_void = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut returned = 0_u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

/// Start a second elevated copy of Air with the same arguments (UAC prompt).
/// Returns false when the user cancels or the shell call fails.
pub fn relaunch_as_admin() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let params: Vec<u16> = wide(&args.join(" "));
    let params_ptr = if args.is_empty() { std::ptr::null() } else { params.as_ptr() };
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params_ptr,
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    (result as isize) > 32
}

/// Cached handle of Air's own main top-level window (hidden or visible).
static MAIN_HWND: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

struct Finder {
    pid: u32,
    found: HWND,
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> i32 {
    let finder = unsafe { &mut *(lparam as *mut Finder) };
    let mut pid = 0_u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid != finder.pid {
        return 1;
    }
    if unsafe { IsWindowVisible(hwnd) } == 0 || !unsafe { GetWindow(hwnd, GW_OWNER) }.is_null() {
        return 1;
    }
    let mut title = [0_u16; 64];
    let len = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
    if len > 0 {
        // Only the main window carries the exact title "Air"; the side mini
        // window is titled "Air 对局小窗" and must never be mistaken for it.
        let text = String::from_utf16_lossy(&title[..len as usize]);
        if text == MAIN_TITLE {
            finder.found = hwnd;
            return 0;
        }
    }
    1
}

fn find_main_window() -> HWND {
    let mut finder = Finder { pid: std::process::id(), found: std::ptr::null_mut() };
    unsafe {
        EnumWindows(Some(enum_proc), (&mut finder as *mut Finder) as LPARAM);
    }
    finder.found
}

fn main_hwnd() -> HWND {
    let cached = MAIN_HWND.load(Ordering::Relaxed);
    if !cached.is_null() && unsafe { IsWindow(cached) } != 0 {
        return cached;
    }
    let found = find_main_window();
    if !found.is_null() {
        MAIN_HWND.store(found, Ordering::Relaxed);
    }
    found
}

/// Hide the main window completely (removed from taskbar), keeping the process alive.
pub fn hide_main_window() -> bool {
    let hwnd = main_hwnd();
    if hwnd.is_null() {
        return false;
    }
    unsafe { ShowWindow(hwnd, SW_HIDE) != 0 }
}

/// Restore a hidden or minimized main window and bring it to the foreground.
pub fn show_main_window() -> bool {
    let hwnd = main_hwnd();
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);
    }
    true
}

// ───────────────────── game launcher discovery ─────────────────────

/// One locally installed League-related launcher shown as a quick-start button
/// while the client is not connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameLauncher {
    pub id: &'static str,
    pub label: &'static str,
    pub path: PathBuf,
    /// True while a matching process is already running.
    pub running: bool,
}

/// Every running process whose executable name is in `names` (case-insensitive).
fn find_processes(names: &[&str]) -> Vec<(u32, String)> {
    let mut found = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
            return found;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut next = Process32FirstW(snapshot, &mut entry) != 0;
        while next {
            let len = entry.szExeFile.iter().position(|&unit| unit == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            if names.iter().any(|wanted| name.eq_ignore_ascii_case(wanted)) {
                found.push((entry.th32ProcessID, name));
            }
            next = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    found
}

/// Full executable path of one running process, or None when unreadable.
fn process_image_path(pid: u32) -> Option<PathBuf> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buffer = [0_u16; 1024];
        let mut size = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        if ok == 0 || size == 0 {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&buffer[..size as usize])))
    }
}

fn drive_roots() -> Vec<String> {
    (b'C'..=b'H')
        .filter_map(|letter| {
            let root = format!("{}:\\", letter as char);
            Path::new(&root).exists().then_some(root)
        })
        .collect()
}

/// Installed LeagueClient.exe (running process first, then common install dirs).
fn find_league_client(processes: &[(u32, String)]) -> Option<(PathBuf, bool)> {
    let running = !processes.is_empty();
    let mut candidates: Vec<PathBuf> = Vec::new();
    for (pid, name) in processes {
        if let Some(path) = process_image_path(*pid).filter(|path| path.is_file()) {
            if name.eq_ignore_ascii_case("LeagueClient.exe") {
                candidates.push(path);
            } else if let Some(dir) = path.parent() {
                candidates.push(dir.join("LeagueClient.exe"));
            }
        }
    }
    for root in drive_roots() {
        candidates.push(PathBuf::from(&root).join("WeGameApps").join("英雄联盟").join("LeagueClient").join("LeagueClient.exe"));
        candidates.push(PathBuf::from(&root).join("Riot Games").join("League of Legends").join("LeagueClient.exe"));
    }
    candidates.into_iter().find(|path| path.is_file()).map(|path| (path, running))
}

/// Installed WeGame.exe (running process first, then common install dirs).
fn find_wegame(processes: &[(u32, String)]) -> Option<(PathBuf, bool)> {
    let running = !processes.is_empty();
    let mut candidates: Vec<PathBuf> = Vec::new();
    for (pid, _) in processes {
        if let Some(path) = process_image_path(*pid).filter(|path| path.is_file()) {
            candidates.push(path);
        }
    }
    if let Ok(dir) = std::env::var("ProgramFiles(x86)") {
        candidates.push(PathBuf::from(dir).join("WeGame").join("wegame.exe"));
    }
    if let Ok(dir) = std::env::var("ProgramFiles") {
        candidates.push(PathBuf::from(dir).join("WeGame").join("wegame.exe"));
    }
    for root in drive_roots() {
        for prefix in ["Program Files (x86)", "Program Files"] {
            candidates.push(PathBuf::from(&root).join(prefix).join("WeGame").join("wegame.exe"));
        }
        candidates.push(PathBuf::from(&root).join("WeGame").join("wegame.exe"));
        candidates.push(PathBuf::from(&root).join("WeGameApps").join("WeGame").join("wegame.exe"));
    }
    candidates.into_iter().find(|path| path.is_file()).map(|path| (path, running))
}

/// Installed League launchers on this PC, League client first then WeGame.
pub fn detect_launchers() -> Vec<GameLauncher> {
    let processes = find_processes(&["wegame.exe", "LeagueClient.exe", "LeagueClientUx.exe"]);
    let league_procs: Vec<(u32, String)> = processes
        .iter()
        .filter(|(_, name)| {
            name.eq_ignore_ascii_case("LeagueClient.exe") || name.eq_ignore_ascii_case("LeagueClientUx.exe")
        })
        .cloned()
        .collect();
    let wegame_procs: Vec<(u32, String)> = processes
        .iter()
        .filter(|(_, name)| name.eq_ignore_ascii_case("wegame.exe"))
        .cloned()
        .collect();
    let mut launchers = Vec::new();
    if let Some((path, running)) = find_league_client(&league_procs) {
        launchers.push(GameLauncher { id: "league", label: "英雄联盟", path, running });
    }
    if let Some((path, running)) = find_wegame(&wegame_procs) {
        launchers.push(GameLauncher { id: "wegame", label: "WeGame", path, running });
    }
    launchers
}

/// Start an installed launcher through the shell. Falls back to the runas verb
/// (UAC prompt) when the normal launch is refused, e.g. for elevated launchers.
pub fn launch_game(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("找不到程序文件".to_owned());
    }
    let file = wide(&path.to_string_lossy());
    let verb_open = wide("open");
    let verb_runas = wide("runas");
    let dir = path.parent().map(|parent| wide(&parent.to_string_lossy()));
    let dir_ptr = dir.as_ref().map_or(std::ptr::null(), |buffer| buffer.as_ptr());
    let mut code = unsafe {
        ShellExecuteW(std::ptr::null_mut(), verb_open.as_ptr(), file.as_ptr(), std::ptr::null(), dir_ptr, SW_SHOWNORMAL)
    } as isize;
    if code <= 32 {
        code = unsafe {
            ShellExecuteW(std::ptr::null_mut(), verb_runas.as_ptr(), file.as_ptr(), std::ptr::null(), dir_ptr, SW_SHOWNORMAL)
        } as isize;
    }
    if code > 32 { Ok(()) } else { Err(format!("ShellExecute 返回错误码 {code}")) }
}

// ───────────────────── side mini window docking ─────────────────────

static MINI_HWND: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static MINI_WANTED: AtomicBool = AtomicBool::new(false);
static MINI_DOCK_STARTED: AtomicBool = AtomicBool::new(false);

/// Load the embedded application icon (resource ID 1) at the requested size.
/// The returned handle is shared (LR_SHARED) and must not be destroyed.
pub(crate) fn load_app_icon(size: i32) -> *mut c_void {
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        LoadImageW(
            instance,
            1 as *const u16,
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR | LR_SHARED,
        )
    }
}

/// Apply the embedded app icon to one window (taskbar, titlebar and Alt+Tab).
pub fn apply_window_icon(hwnd: *mut c_void) {
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let big = load_app_icon(GetSystemMetrics(SM_CXICON).max(32));
        let small = load_app_icon(GetSystemMetrics(SM_CXSMICON).max(16));
        if !big.is_null() {
            SendMessageW(hwnd as HWND, WM_SETICON, ICON_BIG as usize, big as isize);
        }
        if !small.is_null() {
            SendMessageW(hwnd as HWND, WM_SETICON, ICON_SMALL as usize, small as isize);
        }
    }
}

/// The main window is created asynchronously by GPUI; poll briefly for its
/// HWND and apply the icon once it exists.
pub fn apply_main_window_icon() {
    std::thread::Builder::new()
        .name("air-window-icon".to_owned())
        .spawn(|| {
            for _ in 0..50 {
                let hwnd = main_hwnd();
                if !hwnd.is_null() {
                    apply_window_icon(hwnd as *mut c_void);
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        })
        .ok();
}

/// Remember the mini window's HWND, mark it as a tool window (no taskbar
/// button, not in Alt+Tab) and start the background docking loop.
pub fn register_mini_window(hwnd: *mut c_void) {
    MINI_HWND.store(hwnd, Ordering::Relaxed);
    apply_window_icon(hwnd);
    unsafe {
        let ex = GetWindowLongPtrW(hwnd as HWND, GWL_EXSTYLE) as u32;
        let ex = (ex | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
        SetWindowLongPtrW(hwnd as HWND, GWL_EXSTYLE, ex as isize);
        // GPUI creates hidden windows with CW_USEDEFAULT and only applies its
        // stored placement when it shows the window itself; shrink the hidden
        // window right away so it can never flash at the huge default size.
        let _ = MoveWindow(hwnd as HWND, 0, 0, MINI_WIDTH as i32, MINI_MAX_HEIGHT as i32, 0);
    }
    start_dock_loop();
}

/// Ask for the mini window to be shown. The dock loop only shows it while the
/// League client window is visible and not minimized.
pub fn set_mini_wanted(wanted: bool) {
    MINI_WANTED.store(wanted, Ordering::Relaxed);
}

fn mini_hwnd() -> HWND {
    let raw = MINI_HWND.load(Ordering::Relaxed);
    if raw.is_null() || unsafe { IsWindow(raw as HWND) } == 0 {
        return std::ptr::null_mut();
    }
    raw as HWND
}

/// Bring the visible mini window to the foreground (used by "聚焦小窗").
pub fn focus_mini_window() -> bool {
    let hwnd = mini_hwnd();
    if hwnd.is_null() {
        return false;
    }
    unsafe { SetForegroundWindow(hwnd) != 0 }
}

/// Visible, non-minimized League client window (class `RCLIENT`).
fn league_client_hwnd() -> Option<HWND> {
    let class = wide("RCLIENT");
    unsafe {
        let client = FindWindowW(class.as_ptr(), std::ptr::null());
        if client.is_null() {
            return None;
        }
        if IsWindowVisible(client) == 0 || IsIconic(client) != 0 {
            return None;
        }
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetWindowRect(client, &mut rect) == 0 {
            return None;
        }
        if rect.right - rect.left < 300 || rect.bottom - rect.top < 200 {
            return None;
        }
        Some(client)
    }
}

/// True when a window carries the `WS_EX_TOPMOST` flag (always-on-top).
fn is_window_topmost(hwnd: HWND) -> bool {
    unsafe { (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST) != 0 }
}

/// The mini window mirrors the League client's topmost state; with no client
/// window (test anchor) it keeps the historical topmost behaviour.
fn follow_client_topmost(has_client: bool, client_topmost: bool) -> bool {
    if has_client { client_topmost } else { true }
}

/// Visible, non-minimized League client window rect (physical pixels).
fn league_client_rect() -> Option<(i32, i32, i32, i32)> {
    let client = league_client_hwnd()?;
    unsafe {
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetWindowRect(client, &mut rect) == 0 {
            return None;
        }
        Some((rect.left, rect.top, rect.right, rect.bottom))
    }
}

/// Compute the mini window rect: flush against the client's right edge, top
/// aligned with the client but capped to a compact sidebar height (see
/// `MINI_MAX_HEIGHT`) instead of stretching to the full client height; falls
/// back to the left side when there is no room on the right, then clamps to
/// the monitor work area (all values in physical pixels).
pub(crate) fn dock_rect(
    client: (i32, i32, i32, i32),
    work: (i32, i32, i32, i32),
    scale: f32,
) -> Option<(i32, i32, i32, i32)> {
    let (left, top, right, bottom) = client;
    let (work_left, work_top, work_right, work_bottom) = work;
    let work_w = work_right - work_left;
    let work_h = work_bottom - work_top;
    if work_w <= 0 || work_h <= 0 {
        return None;
    }
    let panel_w = ((MINI_WIDTH * scale).round() as i32).max(240).min(work_w);
    let mut x = right;
    if x + panel_w > work_right {
        let on_left = left - panel_w;
        x = if on_left >= work_left { on_left } else { work_right - panel_w };
    }
    let y = top.max(work_top);
    let bottom_clamped = bottom.min(work_bottom);
    let max_h = ((MINI_MAX_HEIGHT * scale).round() as i32).max(160).min(work_h);
    let h = (bottom_clamped - y).min(max_h);
    if h < 160 {
        return None;
    }
    Some((x.max(work_left), y, panel_w, h))
}

/// Test-only anchor on the primary work area when the client window is not
/// available (e.g. while an external game is running during mock-LCU tests).
fn test_anchor_rect() -> Option<(i32, i32, i32, i32)> {
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetDesktopWindow;
    unsafe {
        let monitor = MonitorFromWindow(GetDesktopWindow(), MONITOR_DEFAULTTOPRIMARY);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let work = (info.rcWork.left, info.rcWork.top, info.rcWork.right, info.rcWork.bottom);
        let panel_w = MINI_WIDTH as i32;
        let x = work.2 - panel_w - 16;
        let y = work.1 + 40;
        let h = (work.3 - y - 24).min(MINI_MAX_HEIGHT as i32);
        Some((x.max(work.0), y, panel_w, h))
    }
}

fn mini_target_rect() -> Option<(i32, i32, i32, i32)> {
    let client = match league_client_rect() {
        Some(client) => client,
        None if std::env::var("AIR_MINI_TEST_ANCHOR").is_ok_and(|value| value == "1") => {
            return test_anchor_rect();
        }
        None => return None,
    };
    let class = wide("RCLIENT");
    unsafe {
        let client_hwnd = FindWindowW(class.as_ptr(), std::ptr::null());
        let monitor = MonitorFromWindow(client_hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let work = (info.rcWork.left, info.rcWork.top, info.rcWork.right, info.rcWork.bottom);
        let dpi = if client_hwnd.is_null() { 96 } else { GetDpiForWindow(client_hwnd) };
        let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        dock_rect(client, work, scale)
    }
}

fn start_dock_loop() {
    if MINI_DOCK_STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::Builder::new()
        .name("air-mini-dock".to_owned())
        .spawn(|| {
            let mut shown = false;
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let hwnd = mini_hwnd();
                if hwnd.is_null() {
                    shown = false;
                    continue;
                }
                let wanted = MINI_WANTED.load(Ordering::Relaxed);
                let target = if wanted { mini_target_rect() } else { None };
                match target {
                    Some((x, y, w, h)) => {
                        // Mirror the League client's always-on-top state instead of
                        // forcing the mini window topmost forever. When the client is a
                        // normal window, keep the mini window directly above the client
                        // in z-order so it stays alongside it without floating over
                        // other foreground apps.
                        let client = league_client_hwnd();
                        let client_topmost = client.is_some_and(is_window_topmost);
                        let topmost = follow_client_topmost(client.is_some(), client_topmost);
                        let mini_topmost = is_window_topmost(hwnd);
                        // Compare the real window rect (not the last requested one):
                        // if the window was maximized, snapped or resized externally,
                        // the loop must pull it back to the compact sidebar target.
                        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                        let actual = unsafe {
                            if GetWindowRect(hwnd, &mut rect) != 0 {
                                Some((rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top))
                            } else {
                                None
                            }
                        };
                        let zoomed = unsafe { IsZoomed(hwnd) } != 0;
                        let iconic = unsafe { IsIconic(hwnd) } != 0;
                        let size_mismatch = actual != Some((x, y, w, h));
                        if !shown || size_mismatch || mini_topmost != topmost || zoomed || iconic {
                            let resized = unsafe {
                                if zoomed || iconic {
                                    ShowWindow(hwnd, SW_RESTORE);
                                }
                                if mini_topmost != topmost {
                                    SetWindowPos(
                                        hwnd,
                                        if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST },
                                        0,
                                        0,
                                        0,
                                        0,
                                        SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
                                    );
                                }
                                // Never use the League client HWND as the insert-after
                                // target for the geometry call: the client runs elevated
                                // (WeGame) and a normal-permission Air may fail that
                                // cross-integrity z-order call, which used to leave the
                                // shown window at its giant CW_USEDEFAULT size. Move our
                                // own window independently, then re-attach z-order
                                // best-effort.
                                MoveWindow(hwnd, x, y, w, h, 0) != 0
                            };
                            if resized {
                                unsafe {
                                    if topmost {
                                        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
                                    } else if let Some(client) = client {
                                        SetWindowPos(hwnd, client, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
                                    }
                                    if !shown {
                                        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                                    }
                                }
                                shown = true;
                            }
                        } else if !topmost {
                            // Stay just above the normal League client, following its
                            // z-order as other apps come and go.
                            if let Some(client) = client {
                                unsafe {
                                    SetWindowPos(
                                        hwnd,
                                        client,
                                        0,
                                        0,
                                        0,
                                        0,
                                        SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
                                    );
                                }
                            }
                        }
                    }
                    None => {
                        if shown {
                            unsafe {
                                ShowWindow(hwnd, SW_HIDE);
                            }
                            shown = false;
                        }
                    }
                }
            }
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mini_topmost_follows_the_client() {
        assert!(follow_client_topmost(true, true));
        assert!(!follow_client_topmost(true, false));
        // Test anchor without a client window keeps topmost behaviour.
        assert!(follow_client_topmost(false, false));
    }

    #[test]
    fn dock_rect_attaches_to_the_right_edge() {
        let work = (0, 0, 1920, 1040);
        let client = (100, 80, 1400, 880);
        // Height is capped to the compact sidebar height (720), not the 800px client.
        assert_eq!(dock_rect(client, work, 1.0), Some((1400, 80, 340, 720)));
    }

    #[test]
    fn dock_rect_caps_height_for_large_or_small_clients() {
        let work = (0, 0, 2560, 1400);
        // Maximized client on a tall monitor still gets a 340x720 sidebar.
        let huge = (0, 0, 2560, 1400);
        assert_eq!(dock_rect(huge, work, 1.0), Some((2220, 0, 340, 720)));
        // A short client keeps its own height (never taller than the client).
        let small = (200, 100, 1200, 600);
        assert_eq!(dock_rect(small, work, 1.0), Some((1200, 100, 340, 500)));
        // High DPI scales the cap together with the width.
        let hi = (100, 80, 1400, 1280);
        assert_eq!(dock_rect(hi, work, 1.5), Some((1400, 80, 510, 1080)));
    }

    #[test]
    fn dock_rect_falls_back_to_the_left_or_clamps() {
        let work = (0, 0, 1920, 1040);
        // No room on the right: attach to the left edge instead.
        let client = (1300, 80, 1900, 880);
        assert_eq!(dock_rect(client, work, 1.0), Some((960, 80, 340, 720)));
        // Neither side fits: clamp to the work-area right edge.
        let wide = (-200, 80, 2000, 880);
        assert_eq!(dock_rect(wide, work, 1.0), Some((1580, 80, 340, 720)));
        // High DPI (150%): the panel keeps 340 logical px.
        let client = (100, 100, 1400, 900);
        assert_eq!(dock_rect(client, work, 1.5), Some((1400, 100, 510, 800)));
        // Clamp vertically to the work area; a client with too little visible
        // height (or hidden/minimized) yields no placement.
        let tall = (100, 700, 1400, 1100);
        assert_eq!(dock_rect(tall, work, 1.0), Some((1400, 700, 340, 340)));
        let low = (100, 900, 1400, 1200);
        assert_eq!(dock_rect(low, work, 1.0), None);
        assert_eq!(dock_rect((0, 0, 100, 100), work, 1.0), None);
    }
}
