//! Win32 window operations and the single-instance guard.
//!
//! [`Handle`] wraps a raw window handle. The free functions [`hide`], [`restore`],
//! and [`set_always_on_top`] operate on a Win32 `HWND`.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, HWND_NOTOPMOST, HWND_TOPMOST, SW_HIDE, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SetForegroundWindow, SetWindowPos, ShowWindow,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_SHARED, LoadImageW, SendMessageW, WM_SETICON,
};
use windows::core::PCWSTR;
use windows::core::w;

const SINGLE_INSTANCE_ID: &str = "com.cadence.media-downloader";

/// Native window handle, stored as a number so it can move between threads.
#[derive(Clone, Copy)]
pub struct Handle(isize);

impl Handle {
    /// Finds the app window by its Rune class name and title.
    pub fn find() -> Option<Self> {
        unsafe {
            FindWindowW(w!("RuneWindow"), w!("Trae - Media Downloader"))
                .ok()
                .map(|hwnd| Self(hwnd.0 as isize))
        }
    }

    fn hwnd(self) -> HWND {
        HWND(self.0 as *mut _)
    }

    pub fn set_icons(self) {
        unsafe {
            let Ok(module) = GetModuleHandleW(None) else {
                return;
            };
            // Resource 1 is assets/logo.ico. Shared handles live for the process lifetime.
            let resource = PCWSTR(std::ptr::without_provenance(1));
            for (kind, size) in [(ICON_SMALL, 16), (ICON_BIG, 32)] {
                if let Ok(icon) = LoadImageW(
                    Some(module.into()),
                    resource,
                    IMAGE_ICON,
                    size,
                    size,
                    LR_SHARED,
                ) {
                    SendMessageW(
                        self.hwnd(),
                        WM_SETICON,
                        Some(WPARAM(kind as usize)),
                        Some(LPARAM(icon.0 as isize)),
                    );
                }
            }
        }
    }

    /// Hides the window.
    pub fn hide(self) {
        hide(self.hwnd());
    }

    /// Shows, restores, and focuses the window.
    pub fn restore(self) {
        restore(self.hwnd());
    }

    /// Sets whether the window stays above other windows.
    pub fn set_always_on_top(self, on: bool) {
        set_always_on_top(self.hwnd(), on);
    }
}

/// Hides the window that has this `HWND`.
pub fn hide(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

/// Shows, restores, and focuses the window that has this `HWND`.
pub fn restore(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Sets whether the window that has this `HWND` stays above other windows.
pub fn set_always_on_top(hwnd: HWND, on: bool) {
    let order = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(order),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Claims the app's single-instance name.
///
/// Returns false when another Cadence process already runs and received this
/// launch.
pub fn claim_single_instance() -> bool {
    rune::single_instance(SINGLE_INSTANCE_ID)
}

/// Brings the window of the running Cadence process to the front.
pub fn show_running_instance() {
    if let Some(handle) = Handle::find() {
        handle.restore();
    }
}
