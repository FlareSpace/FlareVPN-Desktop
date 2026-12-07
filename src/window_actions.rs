use gpui::{App, Window};

pub fn show(window: &mut Window, cx: &mut App) {
    #[cfg(target_os = "windows")]
    {
        if let Ok(handle) = raw_window_handle::HasWindowHandle::window_handle(window) {
            if let raw_window_handle::RawWindowHandle::Win32(handle) = handle.as_raw() {
                unsafe {
                    use windows_sys::Win32::UI::WindowsAndMessaging::{
                        SetForegroundWindow, ShowWindow, SW_RESTORE,
                    };
                    let hwnd = handle.hwnd.get() as _;
                    ShowWindow(hwnd, SW_RESTORE);
                    SetForegroundWindow(hwnd);
                }
                cx.activate(true);
                return;
            }
        }
    }

    window.activate_window();
    cx.activate(true);
}
