//! The list of the actions of the user, with the Git commands that each one ran.

use super::{App, ConsoleRow};
use crate::console::{self, MAX_ACTIONS};
use crate::git::{CANCELED, Git, GitError, Recorder};
use crate::win;
use slint::{Model, ModelRc, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Running,
    Done,
    Canceled,
    Failed,
}

struct Action {
    time: String,
    title: String,
    root: PathBuf,
    state: State,
}

#[derive(Default)]
pub struct ConsolePanel {
    /// The actions of `rows`.
    actions: RefCell<Vec<Action>>,
    rows: Rc<VecModel<ConsoleRow>>,
}

/// The commands of a running action that the list does not show yet.
pub struct Running {
    texts: Arc<Mutex<Vec<String>>>,
    /// Looks for new commands.
    _timer: Timer,
}

/// An action from another repository also shows the name of its folder.
fn heading(action: &Action, root: Option<&PathBuf>) -> String {
    let place = match Some(&action.root) == root {
        true => String::new(),
        false => format!(" in {}", action.root.file_name().unwrap_or(action.root.as_os_str()).to_string_lossy()),
    };
    let state = match action.state {
        State::Running => " ...",
        State::Done => "",
        State::Canceled => " canceled",
        State::Failed => " failed",
    };
    format!("{}  {}{place}{state}", action.time, action.title)
}

impl App {
    pub fn connect_console(self: &Rc<Self>) {
        self.ui.set_console_rows(ModelRc::from(self.console.rows.clone()));
        self.ui.on_clear_console(self.handler(|app| {
            // A running action still adds its commands.
            let keep = app.console.actions.borrow().last().is_some_and(|action| action.state == State::Running);
            app.trim_console(keep as usize);
        }));
    }

    /// Keeps only the newest actions.
    fn trim_console(&self, keep: usize) {
        let mut actions = self.console.actions.borrow_mut();
        while actions.len() > keep {
            actions.remove(0);
            self.console.rows.remove(0);
        }
    }

    /// Adds an action to the console. The returned `Git` reports its commands there.
    pub fn start_action(self: &Rc<Self>, git: &Git, title: &str) -> (Git, Running) {
        let root = git.root().to_path_buf();
        let action = Action { time: win::local_time(), title: title.into(), root, state: State::Running };
        let row = ConsoleRow { heading: heading(&action, self.root().as_ref()).into(), text: "".into(), failed: false };
        self.change_console(|app| {
            app.console.actions.borrow_mut().push(action);
            app.console.rows.push(row);
            app.trim_console(MAX_ACTIONS);
        });
        let texts = Arc::new(Mutex::new(vec![]));
        let (list, sent) = (texts.clone(), texts.clone());
        let recorder: Recorder = Arc::new(move |record| list.lock().unwrap().push(console::text(&record)));
        let timer = Timer::default();
        let app = self.clone();
        timer.start(TimerMode::Repeated, Duration::from_millis(200), move || app.show_commands(&sent));
        (git.recorded(recorder), Running { texts, _timer: timer })
    }

    pub fn end_action<T>(self: &Rc<Self>, running: Running, result: &Result<T, GitError>) {
        self.show_commands(&running.texts);
        if let Some(action) = self.console.actions.borrow_mut().last_mut() {
            action.state = match result {
                Ok(_) => State::Done,
                Err(error) if error.output == CANCELED => State::Canceled,
                Err(_) => State::Failed,
            };
        }
        self.update_headings();
    }

    /// Adds the new commands to the last action.
    fn show_commands(self: &Rc<Self>, texts: &Mutex<Vec<String>>) {
        let texts = std::mem::take(&mut *texts.lock().unwrap());
        let rows = &self.console.rows;
        let Some(last) = rows.row_count().checked_sub(1).filter(|_| !texts.is_empty()) else { return };
        let mut row = rows.row_data(last).unwrap();
        for text in texts {
            row.text = if row.text.is_empty() { text } else { format!("{}\n{text}", row.text) }.into();
        }
        self.change_console(|app| app.console.rows.set_row_data(last, row));
    }

    /// Another repository can be open now, or an action ended.
    pub fn update_headings(&self) {
        let root = self.root();
        for (i, action) in self.console.actions.borrow().iter().enumerate() {
            let row = self.console.rows.row_data(i).unwrap();
            let (heading, failed) = (heading(action, root.as_ref()).into(), action.state == State::Failed);
            if row.heading != heading || row.failed != failed {
                self.console.rows.set_row_data(i, ConsoleRow { heading, failed, ..row });
            }
        }
    }

    /// The list stays at its end if it was there.
    fn change_console(self: &Rc<Self>, change: impl FnOnce(&Rc<Self>)) {
        let at_end = self.ui.invoke_console_is_at_end();
        change(self);
        if at_end {
            // The list knows its new height only after it is drawn.
            let app = self.clone();
            Timer::single_shot(Duration::from_millis(50), move || app.ui.invoke_console_go_to_end());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_an_action_of_another_repository() {
        let action = |state| Action { time: "10:00:00".into(), title: "Pull".into(), root: "C:/a/shop".into(), state };
        let (here, other) = (PathBuf::from("C:/a/shop"), PathBuf::from("C:/a/b"));
        assert_eq!(heading(&action(State::Done), Some(&here)), "10:00:00  Pull");
        assert_eq!(heading(&action(State::Failed), Some(&here)), "10:00:00  Pull failed");
        assert_eq!(heading(&action(State::Canceled), Some(&other)), "10:00:00  Pull in shop canceled");
        assert_eq!(heading(&action(State::Running), None), "10:00:00  Pull in shop ...");
    }
}
