//! The Scintilla editor control and its Lexilla syntax rules, compiled from source.

use std::ffi::{c_char, c_void};

include!(concat!(env!("OUT_DIR"), "/constants.rs"));

unsafe extern "C" {
    /// Registers the window class `Scintilla`. Returns 0 after a failure.
    pub fn Scintilla_RegisterClasses(instance: *mut c_void) -> i32;
    /// Creates the syntax rules with this name, or returns null. The editor frees them.
    pub fn CreateLexer(name: *const c_char) -> *mut c_void;
}
