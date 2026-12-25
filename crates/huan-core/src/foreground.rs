//! Minimal Win32 foreground-window watcher.
//!
//! We deliberately declare the five user32/kernel32 entry points directly.
//! This keeps the crate independent of large Win32 binding import tables and
//! works with both the GNU and MSVC Rust toolchains.

use crate::models::ForegroundApp;
use std::collections::HashSet;
use std::ffi::c_void;
use std::path::Path;

type Hwnd = *mut c_void;
type Handle = *mut c_void;
type Bool = i32;
type Lparam = isize;
type WndEnumProc = Option<unsafe extern "system" fn(Hwnd, Lparam) -> Bool>;

const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> Hwnd;
    fn GetWindowThreadProcessId(hwnd: Hwnd, process_id: *mut u32) -> u32;
    fn GetWindowTextLengthW(hwnd: Hwnd) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, buffer: *mut u16, max_count: i32) -> i32;
    fn EnumWindows(callback: WndEnumProc, lparam: Lparam) -> Bool;
    fn IsWindowVisible(hwnd: Hwnd) -> Bool;
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit_handle: Bool, process_id: u32) -> Handle;
    fn QueryFullProcessImageNameW(
        process: Handle,
        flags: u32,
        buffer: *mut u16,
        size: *mut u32,
    ) -> Bool;
    fn CloseHandle(object: Handle) -> Bool;
}

pub fn get_foreground_app() -> Option<ForegroundApp> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        let path = process_path(pid)?;
        let process_name = Path::new(&path)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        Some(ForegroundApp {
            process_name,
            executable_path: path,
            window_title: window_title(hwnd),
            pid,
        })
    }
}

/// Enumerate visible, titled top-level windows for the rule editor's app picker.
pub fn list_visible_apps() -> Vec<ForegroundApp> {
    let mut context = EnumContext {
        apps: Vec::new(),
        seen: HashSet::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_window),
            (&mut context as *mut EnumContext) as Lparam,
        );
    }
    context.apps.sort_by(|a, b| {
        a.process_name
            .to_lowercase()
            .cmp(&b.process_name.to_lowercase())
    });
    context.apps
}

struct EnumContext {
    apps: Vec<ForegroundApp>,
    seen: HashSet<String>,
}

unsafe extern "system" fn enum_window(hwnd: Hwnd, lparam: Lparam) -> Bool {
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let title = window_title(hwnd);
    if title.trim().is_empty() || title == "Program Manager" {
        return 1;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == 0 {
        return 1;
    }
    let Some(path) = process_path(pid) else {
        return 1;
    };
    let process_name = Path::new(&path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if process_name.is_empty() {
        return 1;
    }
    let context = &mut *(lparam as *mut EnumContext);
    let key = format!("{}|{}", process_name.to_lowercase(), title.to_lowercase());
    if context.seen.insert(key) {
        context.apps.push(ForegroundApp {
            process_name,
            executable_path: path,
            window_title: title,
            pid,
        });
    }
    1
}

unsafe fn window_title(hwnd: Hwnd) -> String {
    let length = GetWindowTextLengthW(hwnd);
    if length <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; (length as usize + 1).min(512)];
    let written = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
    if written <= 0 {
        return String::new();
    }
    let count = (written as usize).min(buffer.len());
    String::from_utf16_lossy(&buffer[..count])
}

unsafe fn process_path(pid: u32) -> Option<String> {
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if handle.is_null() {
        return None;
    }
    let mut buffer = vec![0u16; 32_768];
    let mut length = buffer.len() as u32;
    let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut length) != 0;
    CloseHandle(handle);
    if !ok {
        return None;
    }
    let count = (length as usize).min(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..count]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_foreground_app_in_this_desktop_session() {
        if let Some(app) = get_foreground_app() {
            assert!(!app.executable_path.contains('\0'));
            assert!(!app.process_name.is_empty());
        }
        let apps = list_visible_apps();
        assert!(apps.iter().all(|app| !app.process_name.is_empty()));
    }
}
