//! Small Win32 helpers. All `unsafe` code of the app is here and in `editor`.

use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};

/// Decodes text in the encoding of the Windows language, such as GBK.
pub fn from_system_code_page(bytes: &[u8]) -> String {
    let length = bytes.len() as i32;
    // SAFETY: Both calls get the real length of each buffer. A null output with length 0 asks for the size.
    unsafe {
        let size = MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), length, std::ptr::null_mut(), 0);
        let mut wide = vec![0u16; size as usize];
        MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), length, wide.as_mut_ptr(), size);
        String::from_utf16_lossy(&wide)
    }
}
