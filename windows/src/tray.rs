//! The icon near the Windows clock. It keeps Beside reachable while its window is closed.

use crate::icon;
use anyhow::{ensure, Result};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW};
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("BesideTray");
const ICON_CLICKED: u32 = WM_APP + 1;
const SHOW_REQUESTED: u32 = WM_APP + 2;
const QUIT_REQUESTED: u32 = WM_APP + 3;
const DRAW_INTERVAL: Duration = Duration::from_secs(1);
const MENU_OPEN: usize = 1;
const MENU_QUIT: usize = 2;

pub struct Actions {
    pub show: Box<dyn Fn() + Send + Sync>,
    pub quit: Box<dyn Fn() + Send + Sync>,
    /// Something was copied, in any program.
    pub copied: Box<dyn Fn() + Send + Sync>,
}

static ACTIONS: OnceLock<Actions> = OnceLock::new();
/// Windows sends this when the taskbar restarts and has lost its icons.
static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();

pub fn start(actions: Actions) {
    if ACTIONS.set(actions).is_ok() {
        thread::spawn(|| {
            if let Err(error) = run() {
                eprintln!("tray: {error:#}");
            }
        });
    }
}

/// Returns false if Beside was already running. The running one is then shown, or asked to quit.
pub fn is_first_instance(quit: bool) -> bool {
    unsafe {
        // The handle is kept open on purpose, until Beside ends.
        let created = CreateMutexW(None, false, &named("Beside.SingleInstance"));
        if created.is_err() || GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        if let Ok(running) = FindWindowW(CLASS, &named("Beside")) {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let request = if quit { QUIT_REQUESTED } else { SHOW_REQUESTED };
            let _ = PostMessageW(Some(running), request, WPARAM(0), LPARAM(0));
        }
    }
    false
}

/// Setting BESIDE_INSTANCE lets a test copy run next to the one the user has open.
fn named(name: &str) -> HSTRING {
    HSTRING::from(format!("{name}{}", std::env::var("BESIDE_INSTANCE").unwrap_or_default()))
}

pub fn show_window(window: isize) {
    let window = HWND(window as *mut _);
    unsafe {
        let command = if IsIconic(window).as_bool() { SW_RESTORE } else { SW_SHOW };
        let _ = ShowWindow(window, command);
        let _ = SetForegroundWindow(window);
    }
}

pub fn hide_window(window: isize) {
    let _ = unsafe { ShowWindow(HWND(window as *mut _), SW_HIDE) };
}

/// Draws the window now and then when Windows does not ask for it, because it is hidden or covered.
/// Otherwise eframe would spin while waiting to draw, and closing or locking would not happen.
pub fn keep_drawing(window: isize, was_drawn: impl Fn() -> bool + Send + 'static) {
    thread::spawn(move || loop {
        thread::sleep(DRAW_INTERVAL);
        if !was_drawn() {
            let window = HWND(window as *mut _);
            let limit = DRAW_INTERVAL.as_millis() as u32;
            unsafe { SendMessageTimeoutW(window, WM_PAINT, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, limit, None) };
        }
    });
}

fn run() -> Result<()> {
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = WNDCLASSW { lpfnWndProc: Some(handle_message), hInstance: instance, lpszClassName: CLASS, ..Default::default() };
        ensure!(RegisterClassW(&class) != 0, "could not register the tray window");
        let _ = TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let window =
            CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, &named("Beside"), WINDOW_STYLE(0), 0, 0, 0, 0, None, None, Some(instance), None)?;
        add_icon(window);
        if let Err(error) = AddClipboardFormatListener(window) {
            eprintln!("clipboard: {error}");
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

unsafe extern "system" fn handle_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(actions) = ACTIONS.get() else { return DefWindowProcW(window, message, wparam, lparam) };
    match message {
        ICON_CLICKED => match lparam.0 as u32 {
            WM_LBUTTONUP => (actions.show)(),
            WM_RBUTTONUP => show_menu(window, actions),
            _ => {}
        },
        SHOW_REQUESTED => (actions.show)(),
        QUIT_REQUESTED => quit(window, actions),
        WM_CLIPBOARDUPDATE => (actions.copied)(),
        _ if Some(&message) == TASKBAR_CREATED.get() => add_icon(window),
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    LRESULT(0)
}

unsafe fn show_menu(window: HWND, actions: &Actions) {
    let Ok(menu) = CreatePopupMenu() else { return };
    let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, w!("Open Beside"));
    let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("Quit"));
    let mut pointer = POINT::default();
    let _ = GetCursorPos(&mut pointer);
    // Without this the menu stays open when the user clicks somewhere else.
    let _ = SetForegroundWindow(window);
    let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, pointer.x, pointer.y, None, window, None);
    let _ = DestroyMenu(menu);
    match chosen.0 as usize {
        MENU_OPEN => (actions.show)(),
        MENU_QUIT => quit(window, actions),
        _ => {}
    }
}

unsafe fn quit(window: HWND, actions: &Actions) {
    let _ = Shell_NotifyIconW(NIM_DELETE, &describe_icon(window));
    (actions.quit)();
}

unsafe fn add_icon(window: HWND) {
    let mut data = describe_icon(window);
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = ICON_CLICKED;
    data.hIcon = create_icon();
    for (target, unit) in data.szTip.iter_mut().zip("Beside".encode_utf16()) {
        *target = unit;
    }
    if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
        eprintln!("tray: Windows did not accept the icon");
    }
}

fn describe_icon(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: 1, ..Default::default() }
}

unsafe fn create_icon() -> HICON {
    // Exactly the size of the taskbar's small icons, so that Windows does not have to resize it.
    let size = GetSystemMetrics(SM_CXSMICON).max(16) as u32;
    let mut colors = icon::pixels(size);
    for pixel in colors.chunks_exact_mut(4) {
        pixel.swap(0, 2); // Windows wants blue first.
    }
    // One bit for each pixel, in lines of whole pairs of bytes.
    let mask = vec![0; (size.div_ceil(16) * 2 * size) as usize];
    CreateIcon(None, size as i32, size as i32, 1, 32, mask.as_ptr(), colors.as_ptr()).unwrap_or_default()
}
