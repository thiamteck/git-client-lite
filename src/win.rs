//! Small Win32 helpers. All `unsafe` code of the app is here and in `editor`.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar, WideCharToMultiByte};
use windows_sys::Win32::Graphics::Dwm::{DWM_BB_ENABLE, DWM_BLURBEHIND, DwmEnableBlurBehindWindow};
use windows_sys::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
    ScreenToClient,
};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetKeyState, IsWindowEnabled, SetFocus};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

/// Tells if the user holds a key, also if another window of the app has the keyboard.
pub fn is_held(key: u16) -> bool {
    // SAFETY: The call has no conditions.
    unsafe { GetKeyState(key as i32) < 0 }
}

/// Decodes text in the encoding of the Windows language, such as GBK.
pub fn from_system_code_page(bytes: &[u8]) -> String {
    let length = bytes.len() as i32;
    // SAFETY: Both calls get the real length of each buffer. A null output with length 0 asks for the size.
    unsafe {
        let size = MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), length, null_mut(), 0);
        let mut wide = vec![0u16; size as usize];
        MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), length, wide.as_mut_ptr(), size);
        String::from_utf16_lossy(&wide)
    }
}

/// Encodes text in the encoding of the Windows language. A character that it does not have becomes another one.
pub fn to_system_code_page(text: &str) -> Vec<u8> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let length = wide.len() as i32;
    // SAFETY: Both calls get the real length of each buffer. A null output with length 0 asks for the size.
    unsafe {
        let size = WideCharToMultiByte(CP_ACP, 0, wide.as_ptr(), length, null_mut(), 0, null(), null_mut());
        let mut bytes = vec![0u8; size as usize];
        WideCharToMultiByte(CP_ACP, 0, wide.as_ptr(), length, bytes.as_mut_ptr(), size, null(), null_mut());
        bytes
    }
}

/// Returns the native window. It exists only after the event loop has shown the window.
pub fn handle(window: &slint::Window) -> Option<isize> {
    let handle = window.window_handle();
    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

/// Tells if Windows uses the light theme for apps.
pub fn apps_are_light() -> bool {
    let (mut value, mut size) = (1u32, 4);
    // SAFETY: The names are constants, and `size` is the size of `value`. Without the value, Windows uses light.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &mut size,
        );
    }
    value != 0
}

/// Runs a callback after the current event. Slint can be busy while a window message arrives.
pub fn later(callback: &Rc<dyn Fn()>) {
    let callback = callback.clone();
    slint::Timer::single_shot(Duration::ZERO, move || callback());
}

/// Gets the message and its first parameter. The result `true` stops the message.
type Listener = Box<dyn Fn(u32, usize) -> bool>;
const LISTENER_ID: usize = 1;

/// Calls `listener` for each message of a window. Call this only once for a window.
pub fn listen(hwnd: isize, listener: Listener) {
    let data = Box::into_raw(Box::new(listener)) as usize;
    // SAFETY: The subclass entry is the only owner of `data`, and it frees it when the window ends.
    unsafe {
        SetWindowSubclass(hwnd as HWND, Some(listener_proc), LISTENER_ID, data);
    }
}

unsafe extern "system" fn listener_proc(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: Windows calls this only while the subclass entry exists, so `data` is a live `Listener`.
    unsafe {
        if message == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(listener_proc), LISTENER_ID);
            drop(Box::from_raw(data as *mut Listener));
        } else if (*(data as *const Listener))(message, w) {
            return 0;
        }
        DefSubclassProc(hwnd, message, w, l)
    }
}

pub struct WindowEvents {
    pub activated: Rc<dyn Fn()>,
    /// The user switched to another program.
    pub deactivated: Rc<dyn Fn()>,
    pub resized: Rc<dyn Fn()>,
    /// The user changed something in Windows, such as the theme.
    pub settings_changed: Rc<dyn Fn()>,
}

/// Prepares the main window for a native child window.
pub fn prepare_main_window(hwnd: isize, events: WindowEvents) {
    let blur = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE, fEnable: 0, hRgnBlur: null_mut(), fTransitionOnMaximized: 0 };
    // SAFETY: `hwnd` is a live window of this thread.
    unsafe {
        // The window starts as see-through, and the editor does not draw transparency values.
        DwmEnableBlurBehindWindow(hwnd as HWND, &blur);
    }
    listen(
        hwnd,
        Box::new(move |message, w| {
            match message {
                // The window does not take the keyboard back from a child window on its own.
                WM_LBUTTONDOWN | WM_RBUTTONDOWN => focus(hwnd),
                WM_ACTIVATEAPP if w != 0 => later(&events.activated),
                WM_ACTIVATEAPP => later(&events.deactivated),
                WM_SIZE | WM_DPICHANGED => later(&events.resized),
                WM_SETTINGCHANGE => later(&events.settings_changed),
                _ => {}
            }
            false
        }),
    );
}

/// Calls `deactivated` when the user clicks outside a popup window.
pub fn watch_popup(hwnd: isize, deactivated: Rc<dyn Fn()>) {
    listen(
        hwnd,
        Box::new(move |message, w| {
            if message == WM_ACTIVATE && (w & 0xFFFF) as u32 == WA_INACTIVE {
                later(&deactivated);
            }
            false
        }),
    );
}

/// Returns the text on the clipboard.
pub fn clipboard_text() -> Option<String> {
    const CF_UNICODETEXT: u32 = 13;
    let mut tries = 0;
    // Another program can use the clipboard for a moment.
    // SAFETY: A null window is valid.
    while unsafe { OpenClipboard(null_mut()) } == 0 {
        tries += 1;
        if tries == 10 {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // SAFETY: The clipboard is open. The handle and its memory are valid until it closes.
    unsafe {
        let handle = GetClipboardData(CF_UNICODETEXT);
        let data = if handle.is_null() { null() } else { GlobalLock(handle).cast::<u16>() };
        let text = (!data.is_null()).then(|| {
            let text = std::slice::from_raw_parts(data, GlobalSize(handle) / 2);
            let text = String::from_utf16_lossy(text.split(|unit| *unit == 0).next().unwrap_or_default());
            GlobalUnlock(handle);
            text
        });
        CloseClipboard();
        text.filter(|text| !text.is_empty())
    }
}

/// The time of the day, such as `09:05:00`.
pub fn local_time() -> String {
    // SAFETY: An all-zero SYSTEMTIME is valid.
    let time = unsafe {
        let mut time = std::mem::zeroed();
        GetLocalTime(&mut time);
        time
    };
    format!("{:02}:{:02}:{:02}", time.wHour, time.wMinute, time.wSecond)
}

/// Gives the keyboard to a window of this app.
pub fn focus(hwnd: isize) {
    // SAFETY: `SetFocus` accepts any value, and it fails for a window that is gone.
    unsafe {
        SetFocus(hwnd as HWND);
    }
}

/// Blocks or allows all input for a window, while a dialog is open.
pub fn enable(hwnd: isize, enabled: bool) {
    // SAFETY: `EnableWindow` accepts any value, and it fails for a window that is gone.
    unsafe {
        EnableWindow(hwnd as HWND, enabled as i32);
    }
}

/// Tells if no dialog blocks the window.
pub fn is_enabled(hwnd: isize) -> bool {
    // SAFETY: `IsWindowEnabled` accepts any value.
    unsafe { IsWindowEnabled(hwnd as HWND) != 0 }
}

/// Tells if a window is not larger than the usable part of its monitor.
pub fn fits_on_screen(hwnd: isize) -> bool {
    // SAFETY: All pointers are to local values, and `cbSize` has the real size.
    unsafe {
        let (mut window, mut info) = (std::mem::zeroed::<RECT>(), std::mem::zeroed::<MONITORINFO>());
        info.cbSize = size_of::<MONITORINFO>() as u32;
        GetWindowRect(hwnd as HWND, &mut window);
        GetMonitorInfoW(MonitorFromWindow(hwnd as HWND, MONITOR_DEFAULTTONEAREST), &mut info);
        let area = info.rcWork;
        window.right - window.left <= area.right - area.left && window.bottom - window.top <= area.bottom - area.top
    }
}

/// Changes a screen position to a position in a window.
pub fn from_screen(hwnd: isize, x: i32, y: i32) -> (i32, i32) {
    let mut point = POINT { x, y };
    // SAFETY: The pointer is to a local value.
    unsafe {
        ScreenToClient(hwnd as HWND, &mut point);
    }
    (point.x, point.y)
}

/// Changes a position in a window to a screen position at which a popup of this size is fully visible.
pub fn popup_position(hwnd: isize, x: i32, y: i32, width: i32, height: i32) -> (i32, i32) {
    let mut point = POINT { x, y };
    // SAFETY: All pointers are to local values, and `cbSize` has the real size.
    let area = unsafe {
        ClientToScreen(hwnd as HWND, &mut point);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
        GetMonitorInfoW(MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST), &mut info);
        info.rcWork
    };
    (point.x.min(area.right - width).max(area.left), point.y.min(area.bottom - height).max(area.top))
}
