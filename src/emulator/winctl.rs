//! Windows-only window control for emulators: save a state, close them politely, and
//! notice the Esc key. Everything here is best effort; callers fall back to killing.

use std::process::Child;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_ESCAPE, VK_F2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
    SetForegroundWindow, ShowWindow, SW_RESTORE, WM_CLOSE,
};

fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

struct Search {
    pid: u32,
    found: Vec<HWND>,
}

unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let search = &mut *(lparam.0 as *mut Search);
    if pid_of(hwnd) == search.pid && IsWindowVisible(hwnd).as_bool() {
        search.found.push(hwnd);
    }
    BOOL(1)
}

/// Visible top-level windows that belong to `pid`.
pub fn windows_of(pid: u32) -> Vec<HWND> {
    let mut search = Search { pid, found: Vec::new() };
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut search as *mut Search as isize));
    }
    search.found
}

/// Is a window of `pid` the one the player is looking at?
pub fn is_foreground(pid: u32) -> bool {
    let hwnd = unsafe { GetForegroundWindow() };
    pid_of(hwnd) == pid
}

/// Is Esc held down right now?
pub fn esc_down() -> bool {
    (unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) } as u16) & 0x8000 != 0
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Press and release F2, PPSSPP's quick-save key.
fn tap_quick_save() {
    let inputs = [key(VK_F2, false), key(VK_F2, true)];
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}

/// Bring the first window of `pid` to the front. Returns whether one was found.
pub fn focus(pid: u32) -> bool {
    match windows_of(pid).first() {
        Some(&hwnd) => unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
            true
        },
        None => false,
    }
}

/// Ask every window of `pid` to close, like pressing the X button. Returns whether it has one.
pub fn request_close(pid: u32) -> bool {
    let windows = windows_of(pid);
    for &hwnd in &windows {
        unsafe {
            let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    !windows.is_empty()
}

fn wait_exit(child: &mut Child, limit: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < limit {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// Stop the emulator without losing progress. `quick_save` taps F2 first (PPSSPP); PCSX2
/// saves its own resume state when it is closed politely. Returns true if a state was
/// requested. Kills the process if it will not close in time.
pub fn graceful_stop(child: &mut Child, quick_save: bool) -> bool {
    let pid = child.id();
    let mut saved = false;
    if quick_save && focus(pid) {
        std::thread::sleep(Duration::from_millis(300));
        tap_quick_save();
        // Let the emulator write the state before the window goes away.
        std::thread::sleep(Duration::from_millis(1500));
        saved = true;
    }
    request_close(pid);
    let limit = Duration::from_secs(if quick_save { 5 } else { 12 });
    if !wait_exit(child, limit) {
        let _ = child.kill();
    }
    saved
}
