//! Shows the editor with a small diff. The keys 1, 2, and 3 set the number of panes. Key 3 shows a merge.
//! Start it in a Git repository.

use git_client_lite::diff::{Side, parse_hunks, sides};
use git_client_lite::editor::{Editor, EditorEvent, Pane};
use git_client_lite::git::Git;
use git_client_lite::merge::{self, Merge, blocks, button_at, take};
use git_client_lite::text::Encoding;
use git_client_lite::win::{WindowEvents, handle, prepare_main_window};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

slint::slint! {
    #[edition = "1.19"]
    export component Main inherits Window {
        title: "Editor example";
        preferred-width: 1000px;
        preferred-height: 600px;
        callback key(string);
        callback relayout();
        out property <length> top: 40px;
        out property <length> area-width: area.width;
        out property <length> area-height: area.height;
        changed area-width => { relayout(); }
        changed area-height => { relayout(); }
        forward-focus: keys;
        keys := FocusScope {
            key-pressed(event) => { root.key(event.text); accept }
            Text { x: 8px; y: 8px; text: "Press 1, 2, or 3"; }
            area := Rectangle { y: root.top; height: parent.height - self.y; }
        }
    }
}

fn main() {
    let filler: String = (1..=60).map(|i| format!("    int field{i} = {i};\n")).collect();
    let old = format!("class Order {{\n    int total;\n{filler}    // 旧的说明\n    void gone() {{}}\n}}\n");
    let new = format!("// Licensed\npackage shop;\nclass Order {{\n    long total; // 订单总额\n{filler}}}\n");
    let (left, right) = sides(&parse_hunks(b"@@ -0,0 +1,2 @@\n@@ -2 +4 @@\n@@ -63,2 +64,0 @@\n"));

    let ui = Main::new().unwrap();
    let editor: Rc<RefCell<Option<Editor>>> = Rc::default();
    let block = |yours: &str, theirs: &str| {
        format!("<<<<<<< yours\n{yours}||||||| base\n    // 说明\n=======\n{theirs}>>>>>>> theirs\n")
    };
    let version = |first: &str, second: &str| format!("// 订单\nclass Order {{\n{first}{filler}{second}}}\n");
    let (yours, theirs) = (["    long total;\n", ""], ["    int sum;\n    int tax;\n", "    // 新的说明\n"]);
    let merge = Merge {
        id: String::new(),
        yours: version(yours[0], yours[1]),
        theirs: version(theirs[0], theirs[1]),
        result: version(&block(yours[0], theirs[0]), &block(yours[1], theirs[1])),
        encoding: Encoding::Utf8,
    };
    let git = Git::open(".".as_ref()).unwrap();
    let realign: Rc<dyn Fn()> = Rc::new({
        let (editor, merge) = (editor.clone(), merge.clone());
        move || {
            if let Some(editor) = &mut *editor.borrow_mut() {
                let text = editor.text();
                editor.realign(&merge::sides(&git, &merge.yours, &text, &merge.theirs).unwrap(), &blocks(&text));
            }
        }
    });
    let on_event = Rc::new({
        let (editor, merge, realign) = (editor.clone(), merge.clone(), realign.clone());
        move |event| match event {
            EditorEvent::Button(line) => {
                let editor = editor.borrow();
                let editor = editor.as_ref().unwrap();
                let text = editor.text();
                let (block, side) = button_at(&text, line).unwrap();
                let (range, new) = take(&merge, &text, &block, side);
                editor.replace(range, &new);
            }
            EditorEvent::Changed => realign(),
            EditorEvent::Key(key) => println!("{key:?}"),
            EditorEvent::Check(_) | EditorEvent::Revert(_) => {}
        }
    });
    let show = {
        let editor = editor.clone();
        move |count: usize| {
            let none = Side::default();
            let pane = |text, side| Pane { text, side, read_only: true };
            let panes = match count {
                1 => vec![pane(&new, &none)],
                2 => vec![pane(&old, &left), pane(&new, &right)],
                _ => vec![
                    pane(&merge.yours, &none),
                    Pane { text: &merge.result, side: &none, read_only: false },
                    pane(&merge.theirs, &none),
                ],
            };
            if let Some(editor) = &mut *editor.borrow_mut() {
                editor.show("Order.java", &panes);
            }
            if count == 3 {
                realign();
            }
        }
    };
    let place: Rc<dyn Fn()> = {
        let (ui, editor) = (ui.as_weak(), editor.clone());
        Rc::new(move || {
            let ui = ui.unwrap();
            let real = |value: f32| (value * ui.window().scale_factor()).round() as i32;
            if let Some(editor) = &*editor.borrow() {
                editor.place(0, real(ui.get_top()), real(ui.get_area_width()), real(ui.get_area_height()));
            }
        })
    };
    ui.on_relayout({
        let place = place.clone();
        move || place()
    });
    ui.on_key({
        let show = show.clone();
        move |key| {
            if let Ok(count @ 1..=3) = key.parse() {
                show(count);
            }
        }
    });

    let timer = Rc::new(slint::Timer::default());
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(10), {
        let (ui, timer) = (ui.as_weak(), timer.clone());
        move || {
            let Some(window) = handle(ui.unwrap().window()) else { return };
            timer.stop();
            prepare_main_window(
                window,
                WindowEvents { activated: Rc::new(|| println!("activated")), resized: place.clone() },
            );
            *editor.borrow_mut() = Some(Editor::new(window, on_event.clone()));
            place();
            show(2);
        }
    });
    ui.run().unwrap();
}
