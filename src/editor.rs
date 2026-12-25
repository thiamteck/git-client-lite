//! Shows text in Scintilla, with one, two, or three panes next to each other.
//! The editor is a native child window, so nothing that Slint draws can cover it.

use crate::diff::{Mark, Side};
use crate::language::{Token, language};
use crate::win::{later, listen};
use scintilla_sys::*;
use std::cell::Cell;
use std::ffi::{CString, c_void};
use std::ptr::null_mut;
use std::rc::Rc;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::CreateSolidBrush;
use windows_sys::Win32::UI::Controls::SetWindowTheme;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_ESCAPE, VK_F5, VK_F7, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

const PANES: usize = 3;
const BACKGROUND: u32 = 0x1e1f22;
const TEXT: u32 = 0xbcbec4;
const LINE_NUMBER: u32 = 0x4b5059;
const GAP: u32 = 0x2b2d30;
const SELECTION: u32 = 0x214283;
/// The style of the gaps. Syntax rules use only the numbers up to 127.
const GAP_STYLE: usize = 200;

pub struct Pane<'a> {
    pub text: &'a str,
    pub side: &'a Side,
    pub read_only: bool,
}

/// Keys that the app handles while the editor has the keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EditorKey {
    Refresh,
    NextChange,
    PreviousChange,
    Find,
    Escape,
}

pub struct Editor {
    host: HWND,
    panes: [HWND; PANES],
    visible: usize,
    /// The first screen line of each change.
    changes: Vec<isize>,
    /// The screen line from which F7 looks for the next change.
    position: Rc<Cell<isize>>,
    /// The pane that the user clicked last.
    active: Rc<Cell<usize>>,
}

fn send(window: HWND, message: u32, w: usize, l: isize) -> isize {
    // SAFETY: `window` is a Scintilla window of this thread. Pointers in `l` live until the call returns.
    unsafe { SendMessageW(window, message, w, l) }
}

fn send_text(window: HWND, message: u32, w: usize, text: &str) -> isize {
    let text = CString::new(text.replace('\0', " ")).unwrap();
    send(window, message, w, text.as_ptr() as isize)
}

/// Windows stores colors as blue, green, red.
fn color(rgb: u32) -> isize {
    ((rgb & 0xff) << 16 | rgb & 0xff00 | rgb >> 16) as isize
}

fn token_color(token: Token) -> isize {
    color(match token {
        Token::Comment => 0x7a7e85,
        Token::Keyword => 0xcf8e6d,
        Token::Text => 0x6aab73,
        Token::Number => 0x2aacb8,
        Token::Name => 0xc77dbb,
        Token::Meta => 0xb3ae60,
    })
}

#[cfg(test)]
pub fn has_lexer(name: &str) -> bool {
    let name = CString::new(name).unwrap();
    // SAFETY: The name is a valid C string. The small leak is fine in a test.
    unsafe { !CreateLexer(name.as_ptr()).is_null() }
}

impl Editor {
    pub fn new(parent: isize, on_key: Rc<dyn Fn(EditorKey)>) -> Editor {
        // SAFETY: Plain window creation on the thread of `parent`. All results are tested before use.
        let (host, panes) = unsafe {
            let parent = parent as HWND;
            let instance = GetWindowLongPtrW(parent, GWLP_HINSTANCE) as *mut c_void;
            assert!(Scintilla_RegisterClasses(instance) != 0, "Scintilla did not start");
            let class = WNDCLASSW {
                lpfnWndProc: Some(host_proc),
                hInstance: instance,
                hbrBackground: CreateSolidBrush(color(GAP) as u32),
                lpszClassName: w!("GitClientLiteEditor"),
                ..std::mem::zeroed()
            };
            RegisterClassW(&class);
            let create = |class, parent, id: usize| {
                let style = WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS;
                let menu = id as *mut c_void;
                CreateWindowExW(0, class, null_mut(), style, 0, 0, 0, 0, parent, menu, instance, null_mut())
            };
            let host = create(class.lpszClassName, parent, 0);
            let panes = std::array::from_fn(|i| create(w!("Scintilla"), host, i + 1));
            assert!(!host.is_null() && panes.iter().all(|pane| !pane.is_null()), "The editor window did not start");
            (host, panes)
        };
        let (position, active) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        for (i, pane) in panes.into_iter().enumerate() {
            prepare_pane(pane);
            listen(pane as isize, pane_listener(pane, i, on_key.clone(), position.clone(), active.clone()));
        }
        Editor { host, panes, visible: 0, changes: vec![], position, active }
    }

    /// Shows one to three texts, and scrolls to the first change.
    pub fn show(&mut self, path: &str, panes: &[Pane]) {
        self.visible = panes.len();
        self.active.set(panes.len() - 1);
        // Scintilla can add space only below a line. For a gap above line 1, all panes get one empty line first.
        let shift = panes.iter().any(|pane| pane.side.gaps.iter().any(|gap| gap.0 == 0)) as usize;
        for (pane, window) in panes.iter().zip(self.panes) {
            fill_pane(window, path, pane, shift);
        }
        self.changes = self.find_changes(panes, shift);
        for (i, window) in self.panes.into_iter().enumerate() {
            // SAFETY: `window` is a live child window.
            unsafe { ShowWindow(window, if i < self.visible { SW_SHOW } else { SW_HIDE }) };
        }
        // SAFETY: As above.
        unsafe { ShowWindow(self.host, SW_SHOW) };
        self.layout();
        self.go_to(self.changes.first().copied().unwrap_or(0));
    }

    pub fn hide(&mut self) {
        self.visible = 0;
        // SAFETY: `host` is a live child window.
        unsafe { ShowWindow(self.host, SW_HIDE) };
    }

    /// Moves the editor. All values are real pixels of the parent window.
    pub fn place(&self, x: i32, y: i32, width: i32, height: i32) {
        // SAFETY: `host` is a live child window.
        unsafe { MoveWindow(self.host, x, y, width.max(0), height.max(0), 1) };
        self.layout();
    }

    fn layout(&self) {
        // SAFETY: An all-zero RECT is valid, and `host` is a live child window.
        let area = unsafe {
            let mut area = std::mem::zeroed();
            GetClientRect(self.host, &mut area);
            area
        };
        let count = self.visible as i32;
        for (i, pane) in self.panes.into_iter().take(self.visible).enumerate() {
            let line = 2;
            let (left, right) = (area.right * i as i32 / count, area.right * (i as i32 + 1) / count);
            let width = right - left - if i as i32 + 1 < count { line } else { 0 };
            // SAFETY: `pane` is a live child window.
            unsafe { MoveWindow(pane, left, 0, width.max(0), area.bottom, 1) };
            // The width of a digit changes with the scale of the monitor.
            let digits = send(pane, SCI_GETLINECOUNT, 0, 0).to_string().len().max(3);
            let margin = send_text(pane, SCI_TEXTWIDTH, STYLE_LINENUMBER as usize, &"9".repeat(digits + 2));
            send(pane, SCI_SETMARGINWIDTHN, 0, margin);
        }
    }

    /// Returns the screen lines where a block of colored lines starts, on any side.
    fn find_changes(&self, panes: &[Pane], shift: usize) -> Vec<isize> {
        let mut changes = vec![];
        for (pane, window) in panes.iter().zip(self.panes) {
            let mut previous = None;
            for (line, _) in &pane.side.marks {
                if previous.is_none_or(|previous| previous + 1 != *line) {
                    changes.push(send(window, SCI_VISIBLEFROMDOCLINE, line + shift, 0));
                }
                previous = Some(*line);
            }
        }
        changes.sort();
        changes.dedup();
        changes
    }

    pub fn next_change(&self) {
        if let Some(line) = self.changes.iter().find(|line| **line > self.position.get()) {
            self.go_to(*line);
        }
    }

    pub fn previous_change(&self) {
        if let Some(line) = self.changes.iter().rfind(|line| **line < self.position.get()) {
            self.go_to(*line);
        }
    }

    fn go_to(&self, screen_line: isize) {
        self.position.set(screen_line);
        for pane in self.panes.into_iter().take(self.visible) {
            let line = send(pane, SCI_DOCLINEFROMVISIBLE, screen_line as usize, 0);
            send(pane, SCI_GOTOLINE, line as usize, 0);
            let top = (screen_line - send(pane, SCI_LINESONSCREEN, 0, 0) / 3).max(0);
            send(pane, SCI_SETFIRSTVISIBLELINE, top as usize, 0);
            send(pane, SCI_SETXOFFSET, 0, 0);
        }
    }

    /// Selects the next match in the active pane. The search ignores case and starts again at the end.
    pub fn find(&self, text: &str, forward: bool) -> bool {
        if text.is_empty() || self.visible == 0 {
            return false;
        }
        let pane = self.panes[self.active.get().min(self.visible - 1)];
        let end = send(pane, SCI_GETLENGTH, 0, 0);
        let search = |from: isize, to: isize| {
            send(pane, SCI_SETTARGETSTART, from as usize, 0);
            send(pane, SCI_SETTARGETEND, to as usize, 0);
            send_text(pane, SCI_SEARCHINTARGET, text.len(), text) >= 0
        };
        let found = if forward {
            search(send(pane, SCI_GETSELECTIONEND, 0, 0), end) || search(0, end)
        } else {
            search(send(pane, SCI_GETSELECTIONSTART, 0, 0), 0) || search(end, 0)
        };
        if found {
            let (start, end) = (send(pane, SCI_GETTARGETSTART, 0, 0), send(pane, SCI_GETTARGETEND, 0, 0));
            send(pane, SCI_SETSEL, start as usize, end);
            // The next change is the one after the match.
            let line = send(pane, SCI_LINEFROMPOSITION, start as usize, 0);
            self.position.set(send(pane, SCI_VISIBLEFROMDOCLINE, line as usize, 0));
        }
        found
    }
}

fn prepare_pane(pane: HWND) {
    send(pane, SCI_SETCODEPAGE, SC_CP_UTF8 as usize, 0);
    send(pane, SCI_SETTABWIDTH, 4, 0);
    send(pane, SCI_SETMARGINWIDTHN, 1, 0);
    send(pane, SCI_SETMARGINLEFT, 0, 6);
    send(pane, SCI_SETSCROLLWIDTHTRACKING, 1, 0);
    send(pane, SCI_SETCARETFORE, color(TEXT) as usize, 0);
    send(pane, SCI_ANNOTATIONSETVISIBLE, ANNOTATION_STANDARD as usize, 0);
    for (mark, rgb) in [(Mark::Added, 0x294436), (Mark::Deleted, 0x484a4a), (Mark::Changed, 0x385570)] {
        send(pane, SCI_MARKERDEFINE, mark as usize, SC_MARK_BACKGROUND as isize);
        send(pane, SCI_MARKERSETBACK, mark as usize, color(rgb));
    }
    let opaque = 0xff00_0000_u32 as isize;
    for element in [SC_ELEMENT_SELECTION_BACK, SC_ELEMENT_SELECTION_INACTIVE_BACK] {
        send(pane, SCI_SETELEMENTCOLOUR, element as usize, color(SELECTION) | opaque);
    }
    // SAFETY: `pane` is a live window, and the name is a constant.
    unsafe { SetWindowTheme(pane, w!("DarkMode_Explorer"), null_mut()) };
}

fn fill_pane(window: HWND, path: &str, pane: &Pane, shift: usize) {
    send_text(window, SCI_STYLESETFONT, STYLE_DEFAULT as usize, "Consolas");
    send(window, SCI_STYLESETSIZE, STYLE_DEFAULT as usize, 10);
    send(window, SCI_STYLESETFORE, STYLE_DEFAULT as usize, color(TEXT));
    send(window, SCI_STYLESETBACK, STYLE_DEFAULT as usize, color(BACKGROUND));
    send(window, SCI_STYLECLEARALL, 0, 0);
    send(window, SCI_STYLESETFORE, STYLE_LINENUMBER as usize, color(LINE_NUMBER));
    send(window, SCI_STYLESETBACK, STYLE_LINENUMBER as usize, color(BACKGROUND));
    send(window, SCI_STYLESETBACK, GAP_STYLE, color(GAP));

    let language = language(path);
    let lexer = language.map_or(null_mut(), |language| {
        let name = CString::new(language.lexer).unwrap();
        // SAFETY: The name is a valid C string. The editor takes the result and frees it.
        unsafe { CreateLexer(name.as_ptr()) }
    });
    send(window, SCI_SETILEXER, 0, lexer as isize);
    if let Some(language) = language {
        send_text(window, SCI_SETKEYWORDS, 0, language.keywords);
        for (style, token) in language.styles {
            send(window, SCI_STYLESETFORE, *style as usize, token_color(*token));
        }
    }

    send(window, SCI_SETREADONLY, 0, 0);
    // The document that this replaces takes its gaps and marks with it.
    send(window, SCI_ANNOTATIONCLEARALL, 0, 0);
    send(window, SCI_MARKERDELETEALL, usize::MAX, 0);
    send(window, SCI_MARGINTEXTCLEARALL, 0, 0);
    send(window, SCI_SETSCROLLWIDTH, 1, 0);
    let shifted;
    let text = if shift == 1 {
        shifted = format!("\n{}", pane.text);
        &shifted
    } else {
        pane.text
    };
    send_text(window, SCI_SETTEXT, 0, text);
    send(window, SCI_EMPTYUNDOBUFFER, 0, 0);

    for (line, mark) in &pane.side.marks {
        send(window, SCI_MARKERADD, line + shift, *mark as isize);
    }
    for (above, size) in &pane.side.gaps {
        let line = above + shift - 1;
        // The style must cover the text, and an empty text removes the gap.
        send_text(window, SCI_ANNOTATIONSETTEXT, line, &vec![" "; *size].join("\n"));
        send(window, SCI_ANNOTATIONSETSTYLE, line, GAP_STYLE as isize);
    }
    if shift == 1 {
        send(window, SCI_SETMARGINTYPEN, 0, SC_MARGIN_RTEXT as isize);
        for line in 1..send(window, SCI_GETLINECOUNT, 0, 0) as usize {
            send_text(window, SCI_MARGINSETTEXT, line, &format!("{line} "));
            send(window, SCI_MARGINSETSTYLE, line, STYLE_LINENUMBER as isize);
        }
    } else {
        send(window, SCI_SETMARGINTYPEN, 0, SC_MARGIN_NUMBER as isize);
    }
    send(window, SCI_SETREADONLY, pane.read_only as usize, 0);
}

/// Handles the keys of the app, and remembers where the user clicked.
fn pane_listener(
    pane: HWND,
    index: usize,
    on_key: Rc<dyn Fn(EditorKey)>,
    position: Rc<Cell<isize>>,
    active: Rc<Cell<usize>>,
) -> Box<dyn Fn(u32, usize) -> bool> {
    Box::new(move |message, w| {
        // SAFETY: Only reads the key state of this thread.
        let down = |key: u16| unsafe { GetKeyState(key as i32) < 0 };
        match message {
            WM_KEYDOWN => {
                let key = match w as u16 {
                    VK_F5 => EditorKey::Refresh,
                    VK_F7 if down(VK_SHIFT) => EditorKey::PreviousChange,
                    VK_F7 => EditorKey::NextChange,
                    VK_ESCAPE => EditorKey::Escape,
                    key if key == b'F' as u16 && down(VK_CONTROL) => EditorKey::Find,
                    _ => return false,
                };
                let on_key = on_key.clone();
                let callback: Rc<dyn Fn()> = Rc::new(move || on_key(key));
                later(&callback);
                true
            }
            // Ctrl+F and Escape also arrive as characters. The editor must not insert them.
            WM_CHAR => w == 0x06 || w == 0x1b,
            WM_SETFOCUS => {
                active.set(index);
                false
            }
            WM_LBUTTONUP => {
                let caret = send(pane, SCI_GETCURRENTPOS, 0, 0);
                let line = send(pane, SCI_LINEFROMPOSITION, caret as usize, 0);
                position.set(send(pane, SCI_VISIBLEFROMDOCLINE, line as usize, 0));
                false
            }
            _ => false,
        }
    })
}

/// The start of each notification that Scintilla sends.
#[repr(C)]
struct Notification {
    from: HWND,
    id: usize,
    code: u32,
}

/// Keeps all panes at the same scroll position.
unsafe extern "system" fn host_proc(host: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Windows passes valid parameters. `WM_NOTIFY` always has a pointer to this header.
    unsafe {
        if message != WM_NOTIFY {
            return DefWindowProcW(host, message, w, l);
        }
        let notification = &*(l as *const Notification);
        if notification.code == SCN_UPDATEUI {
            for id in (1..=PANES).filter(|id| *id != notification.id) {
                let other = GetDlgItem(host, id as i32);
                if IsWindowVisible(other) == 0 {
                    continue;
                }
                for (get, set) in [(SCI_GETFIRSTVISIBLELINE, SCI_SETFIRSTVISIBLELINE), (SCI_GETXOFFSET, SCI_SETXOFFSET)]
                {
                    let value = send(notification.from, get, 0, 0);
                    if send(other, get, 0, 0) != value {
                        send(other, set, value as usize, 0);
                    }
                }
            }
        }
        0
    }
}
