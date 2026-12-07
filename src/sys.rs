//! Системные данные: загрузка CPU, список окон и размер экрана.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

pub struct CpuMonitor {
    load: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl CpuMonitor {
    pub fn new() -> Self {
        let load = Arc::new(AtomicU32::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let load_thread = load.clone();
        let stop_thread = stop.clone();

        let handle = std::thread::spawn(move || {
            let mut previous = read_times();
            while !stop_thread.load(Ordering::Relaxed) {
                for _ in 0..10 {
                    if stop_thread.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                let Some(current) = read_times() else {
                    continue;
                };
                if let Some(prev) = previous {
                    let total = current
                        .kernel
                        .saturating_sub(prev.kernel)
                        .saturating_add(current.user.saturating_sub(prev.user));
                    let idle = current.idle.saturating_sub(prev.idle);
                    let value = if total > 0 {
                        ((total.saturating_sub(idle) * 100) / total).min(100) as u32
                    } else {
                        0
                    };
                    load_thread.store(value, Ordering::Relaxed);
                }
                previous = Some(current);
            }
        });

        Self {
            load,
            stop,
            handle: Some(handle),
        }
    }

    pub fn load(&self) -> u32 {
        self.load.load(Ordering::Relaxed)
    }
}

impl Drop for CpuMonitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[derive(Clone, Copy)]
struct Times {
    idle: u64,
    kernel: u64,
    user: u64,
}

#[cfg(windows)]
fn read_times() -> Option<Times> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::GetSystemTimes;

    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe {
        GetSystemTimes(
            Some(&mut idle as *mut FILETIME),
            Some(&mut kernel as *mut FILETIME),
            Some(&mut user as *mut FILETIME),
        )
        .ok()?;
    }
    Some(Times {
        idle: filetime(idle),
        kernel: filetime(kernel),
        user: filetime(user),
    })
}

#[cfg(windows)]
fn filetime(value: windows::Win32::Foundation::FILETIME) -> u64 {
    ((value.dwHighDateTime as u64) << 32) | value.dwLowDateTime as u64
}

#[cfg(not(windows))]
fn read_times() -> Option<Times> {
    None
}

/// Видимые окна с непустым заголовком — удобно выбирать игру или браузер.
#[cfg(windows)]
pub fn list_windows() -> Vec<String> {
    use windows::Win32::Foundation::{HWND, LPARAM, TRUE};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible,
    };

    unsafe extern "system" fn collect(
        hwnd: HWND,
        lparam: LPARAM,
    ) -> windows::Win32::Foundation::BOOL {
        unsafe {
            if IsWindowVisible(hwnd).as_bool() {
                let len = GetWindowTextLengthW(hwnd);
                if len > 0 {
                    let mut buffer = vec![0u16; len as usize + 1];
                    let written = GetWindowTextW(hwnd, &mut buffer);
                    if written > 0 {
                        let title = String::from_utf16_lossy(&buffer[..written as usize]);
                        let title = title.trim().to_string();
                        if !title.is_empty() {
                            let list = &mut *(lparam.0 as *mut Vec<String>);
                            if !list.iter().any(|item| item == &title) {
                                list.push(title);
                            }
                        }
                    }
                }
            }
        }
        TRUE
    }

    let mut windows: Vec<String> = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(collect),
            LPARAM(&mut windows as *mut Vec<String> as isize),
        );
    }
    windows.sort_by_key(|name| name.to_lowercase());
    windows
}

#[cfg(not(windows))]
pub fn list_windows() -> Vec<String> {
    Vec::new()
}

#[cfg(windows)]
pub fn screen_size() -> (u32, u32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    unsafe {
        (
            GetSystemMetrics(SM_CXSCREEN).max(320) as u32,
            GetSystemMetrics(SM_CYSCREEN).max(240) as u32,
        )
    }
}

#[cfg(not(windows))]
pub fn screen_size() -> (u32, u32) {
    (1280, 720)
}
