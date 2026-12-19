#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod stats;
mod theme;

use app::SysStatsApp;
use eframe::egui::{IconData, ViewportBuilder};
use std::sync::Arc;

pub const ICON_RGBA: &[u8] = include_bytes!("../assets/icon.rgba");
pub const ICON_SIZE: u32 = 64;

fn main() -> eframe::Result {
    // Prevent multiple instances from stacking duplicate overlays on the taskbar.
    let Some(_instance_guard) = acquire_single_instance() else {
        focus_existing_settings();
        return Ok(());
    };

    let icon = Arc::new(IconData {
        rgba: ICON_RGBA.to_vec(),
        width: ICON_SIZE,
        height: ICON_SIZE,
    });
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("SysStats")
            .with_icon(icon)
            .with_inner_size([560.0, 620.0])
            .with_min_inner_size([460.0, 380.0])
            .with_position([18.0, 18.0])
            .with_transparent(true),
        ..Default::default()
    };

    eframe::run_native(
        "SysStats",
        options,
        Box::new(|cc| Ok(Box::new(SysStatsApp::new(cc)))),
    )
}

#[cfg(target_os = "windows")]
struct InstanceGuard(*mut std::ffi::c_void);

#[cfg(target_os = "windows")]
impl Drop for InstanceGuard {
    fn drop(&mut self) {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CloseHandle(h_object: *mut std::ffi::c_void) -> i32;
        }
        if !self.0.is_null() {
            // SAFETY: handle was returned by CreateMutexW and is closed once on drop.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn acquire_single_instance() -> Option<InstanceGuard> {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateMutexW(
            lp_mutex_attributes: *mut c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> *mut c_void;
        fn GetLastError() -> u32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
    }

    const ERROR_ALREADY_EXISTS: u32 = 183;
    let name: Vec<u16> = "Local\\SysStats_SingleInstance_Mutex\0"
        .encode_utf16()
        .collect();
    // SAFETY: valid null-terminated UTF-16 mutex name.
    let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
    if handle.is_null() {
        return Some(InstanceGuard(std::ptr::null_mut()));
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            CloseHandle(handle);
        }
        return None;
    }
    Some(InstanceGuard(handle))
}

#[cfg(target_os = "windows")]
fn focus_existing_settings() {
    use std::ffi::c_void;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> *mut c_void;
        fn ShowWindow(hwnd: *mut c_void, n_cmd_show: i32) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
    }

    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    let title: Vec<u16> = "SysStats\0".encode_utf16().collect();
    // SAFETY: valid null-terminated UTF-16 window title.
    let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
    if !hwnd.is_null() {
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(target_os = "windows"))]
struct InstanceGuard;

#[cfg(not(target_os = "windows"))]
fn acquire_single_instance() -> Option<InstanceGuard> {
    Some(InstanceGuard)
}

#[cfg(not(target_os = "windows"))]
fn focus_existing_settings() {}
