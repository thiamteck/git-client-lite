//! Shows text in Scintilla, with one, two, or three panes next to each other.
//! The editor is a native child window, so nothing that Slint draws can cover it.

use crate::diff::{Hunk, Mark, OldLines, Side, TAB_WIDTH};
use crate::language::language;
use crate::merge::{Block, Take};
use crate::part::Unit;
use crate::theme::{Colors, DARK};
use crate::win::{is_held, later, listen};
use scintilla_sys::*;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::{CString, c_void};
use std::ops::{Range, RangeInclusive};
use std::ptr::null_mut;
use std::rc::Rc;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, CreateSolidBrush, DeleteObject, InvalidateRect};
use windows_sys::Win32::UI::Controls::SetWindowTheme;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_ESCAPE, VK_F5, VK_F7, VK_SHIFT, VK_SPACE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

const PANES: usize = 3;
/// The pane in the middle of a merge, and the right one of a diff. Only this one can be editable.
const RESULT: usize = 1;
/// The style of the gaps. Syntax rules use only the numbers up to 127.
const GAP_STYLE: usize = 200;
/// The style of the buttons on a conflict block.
const BUTTON_STYLE: usize = 201;
/// The style of the date and the author next to a line.
const BLAME_STYLE: usize = 202;
/// The style of the old lines in one column.
const OLD_STYLE: usize = 203;
/// The margin with the checkbox of each block, and its two symbols. The numbers of `Mark` come before them.
const CHECK_MARGIN: usize = 2;
const CHECKED: usize = 4;
const UNCHECKED: usize = 5;
/// The margin with the arrow that reverts a block.
const REVERT_MARGIN: usize = 3;
const REVERT: usize = 6;
/// The color of a block that is in another changelist. It covers the color of the change.
const OTHER: usize = 7;
/// The background of a changed word. The lexers use the numbers before 8.
const WORD_INDICATOR: usize = 8;

type OnEvent = Rc<dyn Fn(EditorEvent)>;

thread_local! {
    /// The window procedure of the editor has no access to `Editor`. The app has only one.
    static ON_EVENT: RefCell<Option<OnEvent>> = const { RefCell::new(None) };
}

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
    Space,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EditorEvent {
    Key(EditorKey),
    /// The text of the editable pane changed.
    Changed,
    /// The user clicked the text next to this line: the button of a conflict block, or an annotation.
    Button(usize),
    /// The user clicked the margin for checkboxes next to this line.
    Check {
        pane: usize,
        line: usize,
    },
    /// The user wants the menu at this position of the screen.
    Menu {
        pane: usize,
        x: i32,
        y: i32,
    },
    /// The user clicked the arrow next to this line.
    Revert(usize),
}

/// The symbols of a block, or of a row in a split block.
struct Symbols {
    pane: usize,
    line: usize,
    /// The screen lines of the block.
    lines: Range<isize>,
}

/// Sends an event after the current message. Scintilla does not allow a change of the text during its own messages.
fn emit(event: EditorEvent) {
    let callback: Rc<dyn Fn()> = Rc::new(move || {
        let on_event = ON_EVENT.with_borrow(|on_event| on_event.clone());
        if let Some(on_event) = on_event {
            on_event(event);
        }
    });
    later(&callback);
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
    /// 1 if each pane has an empty line above its text.
    shift: usize,
    /// The old lines of a diff in one column. Its left pane is hidden, and the right pane shows these lines.
    old: Option<Vec<OldLines>>,
    /// The checkboxes, in the order of the units.
    blocks: Vec<Symbols>,
    /// The line of each arrow, and its block.
    arrows: Vec<(usize, usize)>,
    colors: &'static Colors,
    /// The path of the file, which tells the language.
    path: String,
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

/// Draws a checkbox. Each pixel has four bytes: red, green, blue, and opacity. A character is not good enough, because
/// the two characters come from different fonts.
fn checkbox(size: usize, checked: bool, colors: &Colors) -> Vec<u8> {
    let pixel = |x: usize, y: usize| {
        let edge = x.min(y).min(size - 1 - x).min(size - 1 - y) == 0;
        // The check has a short line down to its corner, and a long line up. The unit is the size of the box.
        let (u, v) = ((x as f32 + 0.5) / size as f32, (y as f32 + 0.5) / size as f32);
        let line = if u < 0.42 { 0.72 - (0.42 - u) } else { 0.72 - (u - 0.42) };
        let check = (0.2..0.82).contains(&u) && (v - line).abs() < 0.1;
        let (rgb, opacity) = match checked {
            true if check => (0xffffff, 255),
            true => (colors.button, 255),
            false => (colors.blame, if edge { 255 } else { 0 }),
        };
        [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, opacity]
    };
    (0..size * size).flat_map(|i| pixel(i % size, i / size)).collect()
}

#[cfg(test)]
pub fn has_lexer(name: &str) -> bool {
    let name = CString::new(name).unwrap();
    // SAFETY: The name is a valid C string. The small leak is fine in a test.
    unsafe { !CreateLexer(name.as_ptr()).is_null() }
}

impl Editor {
    pub fn new(parent: isize, on_event: OnEvent) -> Editor {
        ON_EVENT.set(Some(on_event));
        // SAFETY: Plain window creation on the thread of `parent`. All results are tested before use.
        let (host, panes) = unsafe {
            let parent = parent as HWND;
            let instance = GetWindowLongPtrW(parent, GWLP_HINSTANCE) as *mut c_void;
            assert!(Scintilla_RegisterClasses(instance) != 0, "Scintilla did not start");
            let class = WNDCLASSW {
                lpfnWndProc: Some(host_proc),
                hInstance: instance,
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
            listen(pane as isize, pane_listener(pane, i, position.clone(), active.clone()));
        }
        Editor {
            host,
            panes,
            visible: 0,
            changes: vec![],
            position,
            active,
            shift: 0,
            old: None,
            blocks: vec![],
            arrows: vec![],
            colors: &DARK,
            path: String::new(),
        }
    }

    /// Changes only the colors. The text, the cursor, the scroll position, and Undo stay.
    pub fn set_colors(&mut self, colors: &'static Colors) {
        self.colors = colors;
        for pane in self.panes {
            color_pane(pane, &self.path, colors);
            draw_checkboxes(pane, colors);
        }
        // SAFETY: `host` is a live window. Its class has the brush of an earlier call, or none.
        unsafe {
            let brush = CreateSolidBrush(color(colors.gap) as u32);
            DeleteObject(SetClassLongPtrW(self.host, GCLP_HBRBACKGROUND, brush as isize) as *mut c_void);
            InvalidateRect(self.host, null_mut(), 1);
        }
    }

    /// Shows one to three texts, and scrolls to the first change. With `old`, a diff has one column.
    pub fn show(&mut self, path: &str, panes: &[Pane], old: Option<Vec<OldLines>>) {
        self.visible = panes.len();
        self.old = old;
        self.path = path.into();
        self.active.set(panes.iter().position(|pane| !pane.read_only).unwrap_or(panes.len() - 1));
        // Scintilla can add space only below a line. For a gap above line 1, all panes get one empty line first.
        // In an editable pane, this line can get into the file, so there the gap is below line 1.
        let read_only = panes.iter().all(|pane| pane.read_only);
        let is_above = match &self.old {
            Some(old) => old.iter().any(|old| old.above == 0),
            None => panes.iter().any(|pane| pane.side.gaps.iter().any(|gap| gap.0 == 0)),
        };
        let shift = (read_only && is_above) as usize;
        for (i, (pane, window)) in panes.iter().zip(self.panes).enumerate() {
            fill_pane(window, path, pane, self.old.as_deref().filter(|_| i == RESULT), shift, self.colors);
        }
        self.shift = shift;
        self.set_blocks(&[], &[]);
        self.changes = self.find_changes(panes.iter().map(|pane| pane.side), shift);
        for window in self.panes {
            // SAFETY: `window` is a live child window.
            unsafe { ShowWindow(window, if self.shown().contains(&window) { SW_SHOW } else { SW_HIDE }) };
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

    /// The panes that the user sees.
    fn shown(&self) -> &[HWND] {
        let hidden = self.old.is_some() as usize;
        &self.panes[hidden.min(self.visible)..self.visible]
    }

    fn layout(&self) {
        // SAFETY: An all-zero RECT is valid, and `host` is a live child window.
        let area = unsafe {
            let mut area = std::mem::zeroed();
            GetClientRect(self.host, &mut area);
            area
        };
        let count = self.shown().len() as i32;
        for (i, pane) in self.shown().iter().copied().enumerate() {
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

    /// Returns the text of the editable pane.
    pub fn text(&self) -> String {
        self.pane_text(RESULT)
    }

    pub fn is_editable(&self) -> bool {
        self.visible > RESULT && is_editable(self.panes[RESULT])
    }

    pub fn pane_text(&self, i: usize) -> String {
        let pane = self.panes[i];
        let length = send(pane, SCI_GETLENGTH, 0, 0) as usize;
        let mut text = vec![0u8; length + 1];
        send(pane, SCI_GETTEXT, length, text.as_mut_ptr() as isize);
        text.truncate(length);
        String::from_utf8_lossy(&text).into_owned()
    }

    /// Locks the result pane while the app saves its text.
    pub fn lock(&self, on: bool) {
        send(self.panes[RESULT], SCI_SETREADONLY, on as usize, 0);
    }

    /// Replaces a byte range in the editable pane. One Undo takes it back.
    pub fn replace(&self, range: Range<usize>, text: &str) {
        let pane = self.panes[RESULT];
        send(pane, SCI_BEGINUNDOACTION, 0, 0);
        send(pane, SCI_SETTARGETSTART, range.start, 0);
        send(pane, SCI_SETTARGETEND, range.end, 0);
        send_text(pane, SCI_REPLACETARGET, text.len(), text);
        send(pane, SCI_ENDUNDOACTION, 0, 0);
    }

    /// Updates the colors, the gaps, and the block buttons of all panes after a change.
    /// The text, the cursor, the scroll position, and Undo stay.
    pub fn realign(&mut self, sides: &[&Side], blocks: &[Block], old: Option<Vec<OldLines>>) {
        let other_columns = old.is_some() != self.old.is_some();
        self.old = old;
        let result = self.panes[RESULT];
        let first = send(result, SCI_GETFIRSTVISIBLELINE, 0, 0);
        let line = send(result, SCI_DOCLINEFROMVISIBLE, first as usize, 0) as usize;
        // With other columns, the line can have another number of lines below it.
        let offset = if other_columns { 0 } else { first - send(result, SCI_VISIBLEFROMDOCLINE, line, 0) };
        if other_columns {
            self.active.set(RESULT);
            // SAFETY: This is a live child window.
            unsafe { ShowWindow(self.panes[0], if self.old.is_some() { SW_HIDE } else { SW_SHOW }) };
            self.layout();
        }
        // `WM_SETREDRAW` shows a hidden window again, so leave that one out.
        let hidden = self.old.is_some() as usize;
        for (side, window) in sides.iter().zip(self.panes).skip(hidden) {
            send(window, WM_SETREDRAW, 0, 0);
            mark_pane(window, side, self.old.as_deref(), 0);
        }
        send(result, SCI_MARGINTEXTCLEARALL, 0, 0);
        for (line, take) in blocks.iter().flat_map(Block::buttons) {
            let text = match take {
                Take::Yours => "Take Yours",
                Take::Theirs => "Take Theirs",
                Take::Both => "Take Both",
            };
            send_text(result, SCI_MARGINSETTEXT, line, text);
            send(result, SCI_MARGINSETSTYLE, line, BUTTON_STYLE as isize);
        }
        let width = send_text(result, SCI_TEXTWIDTH, BUTTON_STYLE, "Take Theirs ");
        send(result, SCI_SETMARGINWIDTHN, 1, if blocks.is_empty() { 0 } else { width });
        self.changes = self.find_changes(sides.iter().copied(), 0);
        let first = send(result, SCI_VISIBLEFROMDOCLINE, line, 0) + offset;
        for window in self.panes.into_iter().take(sides.len()).skip(hidden) {
            send(window, SCI_SETFIRSTVISIBLELINE, first as usize, 0);
            send(window, WM_SETREDRAW, 1, 0);
            // SAFETY: `window` is a live child window.
            unsafe { InvalidateRect(window, null_mut(), 0) };
        }
    }

    /// Shows a text next to each line of the first pane. An empty list removes the texts.
    /// If the number of texts does not fit the number of lines, it also removes them, and returns false.
    pub fn annotate(&self, labels: &[String]) -> bool {
        let pane = self.panes[0];
        // Git does not count an empty last line.
        let lines = send(pane, SCI_GETLINECOUNT, 0, 0) as usize;
        let fits = labels.is_empty() || (lines - 1..=lines).contains(&labels.len());
        let labels = if fits { labels } else { &[] };
        send(pane, SCI_MARGINTEXTCLEARALL, 0, 0);
        for (line, label) in labels.iter().enumerate() {
            send_text(pane, SCI_MARGINSETTEXT, line, &format!(" {label}"));
            send(pane, SCI_MARGINSETSTYLE, line, BLAME_STYLE as isize);
        }
        let names: HashSet<&String> = labels.iter().collect();
        let width = names.iter().map(|name| send_text(pane, SCI_TEXTWIDTH, BLAME_STYLE, &format!(" {name}  "))).max();
        send(pane, SCI_SETMARGINWIDTHN, 1, width.unwrap_or(0));
        fits
    }

    /// Shows a checkbox for each block or row, and an arrow for each block. An empty list removes them.
    /// The blocks in `others` are gray, and have no checkbox.
    pub fn set_blocks(&mut self, units: &[Unit], others: &[Hunk]) {
        for pane in self.panes {
            for symbol in [CHECKED, UNCHECKED, REVERT, OTHER] {
                send(pane, SCI_MARKERDELETEALL, symbol, 0);
            }
            send(pane, SCI_SETMARGINWIDTHN, CHECK_MARGIN, 0);
            send(pane, SCI_SETMARGINWIDTHN, REVERT_MARGIN, 0);
        }
        // A deleted block has its symbols at the line above it. For a block at the top, this is the empty line, or line 1.
        let right = self.visible.saturating_sub(1);
        let right_line = |unit: &Unit| (unit.hunk.new_start + self.shift).saturating_sub(1);
        let old_rows = self.old_rows();
        let symbols = |unit: &Unit| {
            let hunk = unit.hunk;
            if let Some(old) = &self.old {
                let (above, below) = hunk.new_range();
                let rows = old.binary_search_by_key(&above, |old| old.above).ok().filter(|_| hunk.old_lines > 0);
                let lines = self.block_rows(above, below, rows.map(|i| old_rows[i].clone()));
                return Symbols { pane: right, line: right_line(unit), lines };
            }
            // Only a side with lines knows where the block starts. The other side has a gap there.
            let (side, start) = if hunk.new_lines == 0 { (0, hunk.old_start) } else { (1, hunk.new_start) };
            let line = start + self.shift - 1;
            let first = send(self.panes[side], SCI_VISIBLEFROMDOCLINE, line, 0);
            // Several deleted rows can have the same line above them, so their symbols are on the left.
            let (pane, line) = if side == 0 && unit.row.is_some() { (0, line) } else { (right, right_line(unit)) };
            Symbols { pane, line, lines: first..first + hunk.old_lines.max(hunk.new_lines) as isize }
        };
        self.blocks = units.iter().map(symbols).collect();
        let first_rows = units.iter().filter(|unit| unit.row.unwrap_or(0) == 0);
        self.arrows = first_rows.map(|unit| (right_line(unit), unit.block)).collect();
        for hunk in others {
            for (pane, (start, end)) in [(0, hunk.old_range()), (right, hunk.new_range())] {
                for line in start..end {
                    send(self.panes[pane], SCI_MARKERADD, line + self.shift, OTHER as isize);
                }
            }
        }
        if self.blocks.is_empty() || self.visible == 0 {
            return;
        }
        for (i, pane) in self.panes.into_iter().take(self.visible).enumerate() {
            if i != right && self.blocks.iter().all(|symbols| symbols.pane != i) {
                continue;
            }
            // The size of the text depends on the monitor, so draw the symbols again each time.
            draw_checkboxes(pane, self.colors);
            for (symbols, unit) in self.blocks.iter().zip(units).filter(|(symbols, _)| symbols.pane == i) {
                send(pane, SCI_MARKERADD, symbols.line, if unit.checked { CHECKED } else { UNCHECKED } as isize);
            }
            let width = send_text(pane, SCI_TEXTWIDTH, STYLE_DEFAULT as usize, "999");
            send(pane, SCI_SETMARGINWIDTHN, CHECK_MARGIN, width);
            if i == right {
                for (line, _) in &self.arrows {
                    send(pane, SCI_MARKERADD, *line, REVERT as isize);
                }
                send(pane, SCI_SETMARGINWIDTHN, REVERT_MARGIN, width);
            }
        }
    }

    /// Returns the screen lines of the old lines of each block, in one column.
    fn old_rows(&self) -> Vec<Range<isize>> {
        let mut last = (usize::MAX, 0);
        let rows = self.old.iter().flatten().map(|old| {
            let line = old_position(old, self.shift);
            let start = match last.0 == line {
                true => last.1,
                false => send(self.panes[RESULT], SCI_VISIBLEFROMDOCLINE, line, 0) + 1,
            };
            last = (line, start + old.text.split('\n').count() as isize);
            start..last.1
        });
        rows.collect()
    }

    /// Joins the screen lines of a block in one column: its new lines, and its old ones.
    fn block_rows(&self, above: usize, below: usize, old: Option<Range<isize>>) -> Range<isize> {
        let start = send(self.panes[RESULT], SCI_VISIBLEFROMDOCLINE, above + self.shift, 0);
        let new = start..start + (below - above) as isize;
        match old {
            Some(old) if new.is_empty() => old,
            Some(old) => old.start.min(new.start)..old.end.max(new.end),
            None => new,
        }
    }

    /// Returns the block or row that has its checkbox at this line.
    pub fn block_at(&self, pane: usize, line: usize) -> Option<usize> {
        self.blocks.iter().position(|symbols| symbols.pane == pane && symbols.line == line)
    }

    /// The number of texts next to each other.
    pub fn panes(&self) -> usize {
        self.visible
    }

    /// Scrolls to a line of the last text. Lines start at 1.
    pub fn go_to_line(&self, line: usize) {
        let pane = self.panes[self.visible.saturating_sub(1)];
        self.go_to(send(pane, SCI_VISIBLEFROMDOCLINE, (line + self.shift).saturating_sub(1), 0));
    }

    /// Returns the block that has its arrow at this line.
    pub fn arrow_at(&self, line: usize) -> Option<usize> {
        self.arrows.iter().find(|arrow| arrow.0 == line).map(|arrow| arrow.1)
    }

    /// Returns the selected lines of a pane, or the line of the caret. Lines start at 1, and an empty line that the
    /// editor added at the top has the number 0.
    pub fn selected_lines(&self, pane: usize) -> RangeInclusive<usize> {
        let pane = self.panes[pane];
        let (start, end) = (send(pane, SCI_GETSELECTIONSTART, 0, 0), send(pane, SCI_GETSELECTIONEND, 0, 0));
        let line = |position: isize| send(pane, SCI_LINEFROMPOSITION, position as usize, 0) as usize;
        let (first, mut last) = (line(start), line(end));
        // A selection that ends at the start of a line does not show that line as selected.
        if last > first && send(pane, SCI_POSITIONFROMLINE, last, 0) == end {
            last -= 1;
        }
        first + 1 - self.shift..=last + 1 - self.shift
    }

    /// Returns the commands of the menu, and tells which ones work now.
    pub fn commands(&self, pane: usize) -> [(&'static str, u32, bool); 6] {
        let pane = self.panes[pane];
        let is = |message| send(pane, message, 0, 0) != 0;
        let (writable, selected) = (!is(SCI_GETREADONLY), !is(SCI_GETSELECTIONEMPTY));
        [
            ("Undo", SCI_UNDO, writable && is(SCI_CANUNDO)),
            ("Redo", SCI_REDO, writable && is(SCI_CANREDO)),
            ("Cut", SCI_CUT, writable && selected),
            ("Copy", SCI_COPY, selected),
            ("Paste", SCI_PASTE, writable && is(SCI_CANPASTE)),
            ("Select All", SCI_SELECTALL, true),
        ]
    }

    /// Runs a command of the menu.
    pub fn command(&self, pane: usize, message: u32) {
        send(self.panes[pane], message, 0, 0);
    }

    /// Puts a text on the clipboard.
    pub fn copy_text(&self, text: &str) {
        send(self.panes[0], SCI_COPYTEXT, text.len(), text.as_ptr() as isize);
    }

    /// Returns the block or row at the caret, on either side.
    pub fn block_at_caret(&self) -> Option<usize> {
        let pane = self.panes[self.active.get()];
        let caret = send(pane, SCI_LINEFROMPOSITION, send(pane, SCI_GETCURRENTPOS, 0, 0) as usize, 0);
        // The caret cannot be in a gap. After a jump to a gap, only `position` has the correct line.
        let jump = self.position.get();
        let line = match send(pane, SCI_DOCLINEFROMVISIBLE, jump as usize, 0) == caret {
            true => jump,
            false => send(pane, SCI_VISIBLEFROMDOCLINE, caret as usize, 0),
        };
        self.blocks.iter().position(|symbols| symbols.lines.contains(&line))
    }

    /// Returns the screen lines where a block of colored lines starts, on any side.
    /// With open conflicts, it returns only those.
    fn find_changes<'a>(&self, sides: impl Iterator<Item = &'a Side> + Clone, shift: usize) -> Vec<isize> {
        let mut changes = vec![];
        if let Some(old) = &self.old {
            let rows = old.iter().zip(self.old_rows());
            changes.extend(rows.map(|(old, rows)| self.block_rows(old.above, old.below, Some(rows)).start));
        }
        let conflicts = sides.clone().any(|side| side.marks.iter().any(|mark| mark.1 == Mark::Conflict));
        for (side, window) in sides.zip(self.panes) {
            let mut previous = None;
            // In one column, the old lines already tell where all other blocks start.
            let is_start = |mark: &Mark| match self.old {
                Some(_) => *mark == Mark::Added,
                None => !conflicts || *mark == Mark::Conflict,
            };
            for (line, _) in side.marks.iter().filter(|mark| is_start(&mark.1)) {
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
        for pane in self.shown().iter().copied() {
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
    send(pane, SCI_SETTABWIDTH, TAB_WIDTH, 0);
    // The app shows its own menu.
    send(pane, SCI_USEPOPUP, SC_POPUP_NEVER as usize, 0);
    send(pane, SCI_SETMARGINTYPEN, 1, SC_MARGIN_TEXT as isize);
    send(pane, SCI_SETMARGINSENSITIVEN, 1, 1);
    send(pane, SCI_SETMARGINCURSORN, 1, SC_CURSORARROW as isize);
    for (margin, symbols) in [(CHECK_MARGIN, 1 << CHECKED | 1 << UNCHECKED), (REVERT_MARGIN, 1 << REVERT)] {
        send(pane, SCI_SETMARGINTYPEN, margin, SC_MARGIN_SYMBOL as isize);
        send(pane, SCI_SETMARGINMASKN, margin, symbols);
        send(pane, SCI_SETMARGINSENSITIVEN, margin, 1);
        send(pane, SCI_SETMARGINCURSORN, margin, SC_CURSORARROW as isize);
    }
    send(pane, SCI_MARKERDEFINE, REVERT, SC_MARK_CHARACTER as isize + '»' as isize);
    send(pane, SCI_INDICSETSTYLE, WORD_INDICATOR, INDIC_FULLBOX as isize);
    send(pane, SCI_INDICSETALPHA, WORD_INDICATOR, 255);
    send(pane, SCI_INDICSETOUTLINEALPHA, WORD_INDICATOR, 255);
    send(pane, SCI_INDICSETUNDER, WORD_INDICATOR, 1);
    send(pane, SCI_SETINDICATORCURRENT, WORD_INDICATOR, 0);
    // The app does not need events for its own changes.
    send(pane, SCI_SETMODEVENTMASK, 0, 0);
    send(pane, SCI_SETMARGINLEFT, 0, 6);
    send(pane, SCI_SETSCROLLWIDTHTRACKING, 1, 0);
    for mark in [Mark::Added as usize, Mark::Deleted as usize, Mark::Changed as usize, Mark::Conflict as usize, OTHER] {
        send(pane, SCI_MARKERDEFINE, mark, SC_MARK_BACKGROUND as isize);
    }
}

/// Draws the two checkboxes in the size of the text.
fn draw_checkboxes(pane: HWND, colors: &Colors) {
    let size = send(pane, SCI_TEXTHEIGHT, 0, 0) as usize * 7 / 10;
    send(pane, SCI_RGBAIMAGESETWIDTH, size, 0);
    send(pane, SCI_RGBAIMAGESETHEIGHT, size, 0);
    for (symbol, checked) in [(CHECKED, true), (UNCHECKED, false)] {
        send(pane, SCI_MARKERDEFINERGBAIMAGE, symbol, checkbox(size, checked, colors).as_ptr() as isize);
    }
}

/// Sets all colors of a pane, and the font.
fn color_pane(window: HWND, path: &str, colors: &Colors) {
    for margin in [CHECK_MARGIN, REVERT_MARGIN] {
        send(window, SCI_SETMARGINBACKN, margin, color(colors.background));
    }
    send(window, SCI_MARKERSETFORE, REVERT, color(colors.button));
    send(window, SCI_MARKERSETBACK, REVERT, color(colors.background));
    send(window, SCI_INDICSETFORE, WORD_INDICATOR, color(colors.word));
    send(window, SCI_SETCARETFORE, color(colors.text) as usize, 0);
    let marks = [
        (Mark::Added as usize, colors.added),
        (Mark::Deleted as usize, colors.deleted),
        (Mark::Changed as usize, colors.changed),
        (Mark::Conflict as usize, colors.conflict),
        (OTHER, colors.other),
    ];
    for (mark, rgb) in marks {
        send(window, SCI_MARKERSETBACK, mark, color(rgb));
    }
    let opaque = 0xff00_0000_u32 as isize;
    for element in [SC_ELEMENT_SELECTION_BACK, SC_ELEMENT_SELECTION_INACTIVE_BACK] {
        send(window, SCI_SETELEMENTCOLOUR, element as usize, color(colors.selection) | opaque);
    }
    let bars = if colors.dark { w!("DarkMode_Explorer") } else { w!("Explorer") };
    // SAFETY: `window` is a live window, and the names are constants.
    unsafe { SetWindowTheme(window, bars, null_mut()) };

    send_text(window, SCI_STYLESETFONT, STYLE_DEFAULT as usize, "Consolas");
    send(window, SCI_STYLESETSIZE, STYLE_DEFAULT as usize, 10);
    send(window, SCI_STYLESETFORE, STYLE_DEFAULT as usize, color(colors.text));
    send(window, SCI_STYLESETBACK, STYLE_DEFAULT as usize, color(colors.background));
    send(window, SCI_STYLECLEARALL, 0, 0);
    send(window, SCI_STYLESETFORE, STYLE_LINENUMBER as usize, color(colors.line_number));
    send(window, SCI_STYLESETBACK, STYLE_LINENUMBER as usize, color(colors.background));
    send(window, SCI_STYLESETBACK, GAP_STYLE, color(colors.gap));
    send(window, SCI_STYLESETBACK, OLD_STYLE, color(colors.deleted));
    send(window, SCI_STYLESETFORE, BUTTON_STYLE, color(0xffffff));
    send(window, SCI_STYLESETBACK, BUTTON_STYLE, color(colors.button));
    send(window, SCI_STYLESETFORE, BLAME_STYLE, color(colors.blame));
    for (style, token) in language(path).map_or(&[][..], |language| language.styles) {
        send(window, SCI_STYLESETFORE, *style as usize, color(colors.token(*token)));
    }
}

fn fill_pane(window: HWND, path: &str, pane: &Pane, old: Option<&[OldLines]>, shift: usize, colors: &Colors) {
    color_pane(window, path, colors);
    let language = language(path);
    let lexer = language.map_or(null_mut(), |language| {
        let name = CString::new(language.lexer).unwrap();
        // SAFETY: The name is a valid C string. The editor takes the result and frees it.
        unsafe { CreateLexer(name.as_ptr()) }
    });
    send(window, SCI_SETILEXER, 0, lexer as isize);
    if let Some(language) = language {
        send_text(window, SCI_SETKEYWORDS, 0, language.keywords);
    }

    send(window, SCI_SETREADONLY, 0, 0);
    send(window, SCI_SETMODEVENTMASK, 0, 0);
    send(window, SCI_MARGINTEXTCLEARALL, 0, 0);
    send(window, SCI_SETMARGINWIDTHN, 1, 0);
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

    mark_pane(window, pane.side, old, shift);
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
    if !pane.read_only {
        // Enter must add the line end that the file has.
        let windows = pane.text.split_once('\n').is_some_and(|(line, _)| line.ends_with('\r'));
        send(window, SCI_SETEOLMODE, if windows { SC_EOL_CRLF } else { SC_EOL_LF } as usize, 0);
        send(window, SCI_SETMODEVENTMASK, (SC_MOD_INSERTTEXT | SC_MOD_DELETETEXT) as usize, 0);
    }
}

/// The text of a read-only pane sends no events. A lock does not change this.
fn is_editable(pane: HWND) -> bool {
    send(pane, SCI_GETMODEVENTMASK, 0, 0) != 0
}

/// Moves a gap above line 1 below it, and joins it with the one there.
fn gaps_below(gaps: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut below: Vec<(usize, usize)> = vec![];
    for (above, size) in gaps {
        let line = (*above).max(1);
        match below.last_mut() {
            Some(last) if last.0 == line => last.1 += size,
            _ => below.push((line, *size)),
        }
    }
    below
}

/// Returns the line of the text that has the old lines of a block below it. In an editable pane, nothing can be above
/// line 1, so there the old lines are below the block.
fn old_position(old: &OldLines, shift: usize) -> usize {
    if old.above + shift == 0 { old.below.max(1) - 1 } else { old.above + shift - 1 }
}

/// Shows the old lines of a diff in one column.
fn show_old_lines(window: HWND, old: &[OldLines], shift: usize) {
    for blocks in old.chunk_by(|a, b| old_position(a, shift) == old_position(b, shift)) {
        let line = old_position(&blocks[0], shift);
        let text = blocks.iter().map(|old| old.text.as_str()).collect::<Vec<_>>().join("\n");
        send_text(window, SCI_ANNOTATIONSETTEXT, line, &text);
        send(window, SCI_ANNOTATIONSETSTYLE, line, OLD_STYLE as isize);
    }
}

/// Replaces the colors and the gaps of a pane. With `old`, it has these lines and no gaps.
fn mark_pane(window: HWND, side: &Side, old: Option<&[OldLines]>, shift: usize) {
    // While they are visible, each new annotation takes time for all lines.
    send(window, SCI_ANNOTATIONSETVISIBLE, ANNOTATION_HIDDEN as usize, 0);
    send(window, SCI_ANNOTATIONCLEARALL, 0, 0);
    send(window, SCI_MARKERDELETEALL, usize::MAX, 0);
    for (line, mark) in &side.marks {
        send(window, SCI_MARKERADD, line + shift, *mark as isize);
    }
    let gaps = if shift == 0 { gaps_below(&side.gaps) } else { side.gaps.clone() };
    for (above, size) in gaps.into_iter().filter(|_| old.is_none()) {
        let line = above + shift - 1;
        // The style must cover the text, and an empty text removes the gap.
        send_text(window, SCI_ANNOTATIONSETTEXT, line, &vec![" "; size].join("\n"));
        send(window, SCI_ANNOTATIONSETSTYLE, line, GAP_STYLE as isize);
    }
    show_old_lines(window, old.unwrap_or_default(), shift);
    send(window, SCI_ANNOTATIONSETVISIBLE, ANNOTATION_STANDARD as usize, 0);
    send(window, SCI_INDICATORCLEARRANGE, 0, send(window, SCI_GETLENGTH, 0, 0));
    for (line, words) in &side.words {
        let start = send(window, SCI_POSITIONFROMLINE, line + shift, 0) as usize + words.start;
        send(window, SCI_INDICATORFILLRANGE, start, words.len() as isize);
    }
}

/// Handles the keys of the app, and remembers where the user clicked.
fn pane_listener(
    pane: HWND,
    index: usize,
    position: Rc<Cell<isize>>,
    active: Rc<Cell<usize>>,
) -> Box<dyn Fn(u32, usize) -> bool> {
    Box::new(move |message, w| {
        // SAFETY: Only reads the key state of this thread.
        match message {
            WM_KEYDOWN => {
                let key = match w as u16 {
                    VK_F5 => EditorKey::Refresh,
                    VK_F7 if is_held(VK_SHIFT) => EditorKey::PreviousChange,
                    VK_F7 => EditorKey::NextChange,
                    VK_ESCAPE => EditorKey::Escape,
                    VK_SPACE if is_held(VK_CONTROL) || !is_editable(pane) => {
                        emit(EditorEvent::Key(EditorKey::Space));
                        return false;
                    }
                    key if key == b'F' as u16 && is_held(VK_CONTROL) => EditorKey::Find,
                    _ => return false,
                };
                emit(EditorEvent::Key(key));
                true
            }
            // Keys such as Ctrl+F also arrive as control characters. The editor must not insert them.
            // Enter, Tab, and Backspace already did their work in `WM_KEYDOWN`.
            WM_CHAR => w < 0x20 || w == 0x20 && is_held(VK_CONTROL),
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

/// The start of each notification that Scintilla sends, up to the last field that the app reads.
#[repr(C)]
struct Notification {
    from: HWND,
    id: usize,
    code: u32,
    position: isize,
    _character: [i32; 3],
    _text: *const c_void,
    _change: [isize; 2],
    _message: i32,
    _macro: [usize; 2],
    _line: isize,
    _fold: [i32; 2],
    margin: i32,
}

/// Keeps all panes at the same scroll position.
unsafe extern "system" fn host_proc(host: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Windows passes valid parameters. `WM_NOTIFY` always has a pointer to this structure.
    unsafe {
        if message == WM_CONTEXTMENU {
            let window = w as HWND;
            let mut at = POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
            if (at.x, at.y) == (-1, -1) {
                // The menu key has no position, so use the caret.
                let caret = send(window, SCI_GETCURRENTPOS, 0, 0);
                let point = |message| send(window, message, 0, caret) as i32;
                at = POINT { x: point(SCI_POINTXFROMPOSITION), y: point(SCI_POINTYFROMPOSITION) };
                at.y += send(window, SCI_TEXTHEIGHT, 0, 0) as i32;
                ClientToScreen(window, &mut at);
            }
            let id = GetDlgCtrlID(window) as usize;
            if (1..=PANES).contains(&id) {
                emit(EditorEvent::Menu { pane: id - 1, x: at.x, y: at.y });
            }
            return 0;
        }
        if message != WM_NOTIFY {
            return DefWindowProcW(host, message, w, l);
        }
        // Only Scintilla sends this message here, so the pointer has the complete structure.
        let notification = &*(l as *const Notification);
        match notification.code {
            SCN_MODIFIED => emit(EditorEvent::Changed),
            SCN_MARGINCLICK => {
                let line = send(notification.from, SCI_LINEFROMPOSITION, notification.position as usize, 0);
                let line = line as usize;
                emit(match notification.margin as usize {
                    CHECK_MARGIN => EditorEvent::Check { pane: notification.id - 1, line },
                    REVERT_MARGIN => EditorEvent::Revert(line),
                    _ => EditorEvent::Button(line),
                });
            }
            _ => {}
        }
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

#[cfg(test)]
mod tests {
    use super::gaps_below;

    #[test]
    fn a_gap_at_the_top_goes_below_line_1() {
        assert_eq!(gaps_below(&[(0, 2), (1, 3), (5, 1)]), [(1, 5), (5, 1)]);
        assert_eq!(gaps_below(&[(0, 2)]), [(1, 2)]);
    }
}
