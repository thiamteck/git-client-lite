//! The edit in the right side of a diff, and its save.

use super::{App, DialogWindow, OWNER, Reply, background, dialog_window, spawn};
use crate::edit::{self, Base, Saved};
use crate::status::Entry;
use crate::win;
use std::rc::Rc;
use std::time::Duration;

/// The file that the user can edit in the view area.
pub struct Edit {
    pub path: String,
    /// The change of the file when the view opened. An edit can take the file out of the list.
    pub entry: Entry,
    pub base: Base,
    /// The text of the file on disk.
    pub saved: String,
    /// The user knows that the app cannot save this edit.
    pub warned: bool,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Answer {
    #[default]
    Cancel,
    Replace,
    Discard,
}

impl App {
    /// Tells if the editor has a text that is not on disk.
    pub fn is_edited(&self) -> bool {
        match (&*self.edit.borrow(), &*self.editor.borrow()) {
            (Some(edit), Some(editor)) => editor.text() != edit.saved,
            _ => false,
        }
    }

    /// Tells if the blocks and colors in the editor can be older than its text.
    pub fn is_stale(&self) -> bool {
        self.edit.borrow().is_some() && self.shown.get() == 0
    }

    /// Runs after each change of the text.
    pub fn edit_changed(self: &Rc<Self>) {
        if self.edit.borrow().is_some() {
            self.shown.set(0);
            self.save_later();
        }
    }

    fn save_later(self: &Rc<Self>) {
        let app = self.clone();
        self.save_timer.start(slint::TimerMode::SingleShot, Duration::from_secs(1), move || app.refresh_status());
    }

    /// Nobody can type while a command runs, or while the view changes.
    pub fn lock_edit(&self, on: bool) {
        if let (Some(_), Some(editor)) = (&*self.edit.borrow(), &*self.editor.borrow()) {
            editor.lock(on || self.writing.borrow().is_some());
        }
    }

    /// Saves without a question, if the user already knows about the problem.
    pub async fn autosave(self: &Rc<Self>) {
        if self.writing.borrow().is_none() {
            self.save_edit(true).await;
        }
    }

    /// Saves before an action. Returns false if the app must stay where it is.
    pub async fn settle_edit(self: &Rc<Self>) -> bool {
        self.save_edit(false).await
    }

    async fn save_edit(self: &Rc<Self>, quiet: bool) -> bool {
        while self.saving.get() {
            background(|| std::thread::sleep(Duration::from_millis(10))).await;
        }
        if !self.is_edited() {
            self.ui.set_not_saved(false);
            return true;
        }
        self.saving.set(true);
        if !quiet {
            self.lock_edit(true);
        }
        let saved = self.try_save(quiet).await;
        self.saving.set(false);
        self.lock_edit(false);
        self.ui.set_not_saved(!saved);
        saved
    }

    async fn try_save(self: &Rc<Self>, quiet: bool) -> bool {
        let mut replace = false;
        loop {
            let Some(git) = self.git.borrow().clone() else { return true };
            let (path, base, warned) = match &*self.edit.borrow() {
                Some(edit) => (edit.path.clone(), edit.base.clone(), edit.warned),
                None => return true,
            };
            let text = self.editor.borrow().as_ref().map(|editor| editor.text()).unwrap_or_default();
            let (file, sent) = (path.clone(), text.clone());
            let reason = match background(move || edit::save(&git, &file, &base, &sent, replace)).await {
                Ok(Saved::Done(base)) => {
                    if let Some(edit) = &mut *self.edit.borrow_mut() {
                        (edit.base, edit.saved, edit.warned) = (base, text, false);
                    }
                    return true;
                }
                Ok(Saved::Changed) => None,
                Ok(Saved::Gone) => Some("Another program deleted the file.".into()),
                Ok(Saved::Conflicts) => Some("The file has conflicts now.".into()),
                Err(error) => {
                    // The reason can go away, such as a lock of another program.
                    self.save_later();
                    Some(error.output)
                }
            };
            if quiet && (warned || OWNER.get().is_some_and(|owner| !win::is_enabled(owner))) {
                if !warned {
                    // Another question is open.
                    self.save_later();
                }
                return false;
            }
            if let Some(edit) = &mut *self.edit.borrow_mut() {
                edit.warned = true;
            }
            self.ui.set_not_saved(true);
            match self.ask_about_edit(&path, reason).await {
                Answer::Replace => replace = true,
                Answer::Cancel => return false,
                Answer::Discard => {
                    self.lock_edit(true);
                    *self.edit.borrow_mut() = None;
                    self.shown.set(0);
                    self.refresh_status();
                    return true;
                }
            }
        }
    }

    /// Without a reason, another program changed the file.
    async fn ask_about_edit(&self, path: &str, reason: Option<String>) -> Answer {
        let window = match &reason {
            None => {
                let text = format!("{path}\n\nAnother program changed the file after you opened it.");
                let window = dialog_window("Replace the file on disk?", &text, "Replace");
                window.set_other("Load from Disk".into());
                window
            }
            Some(reason) => dialog_window("The edit was not saved", &format!("{path}\n\n{reason}"), "Discard My Edit"),
        };
        let action = if reason.is_none() { Answer::Replace } else { Answer::Discard };
        let connect = |window: &DialogWindow, reply: Reply<_>| {
            let other = reply.clone();
            window.on_done(move |accepted| reply.send(if accepted { action } else { Answer::Cancel }));
            window.on_other_done(move || other.send(Answer::Discard));
        };
        self.modal(&window, false, connect).await
    }

    /// Saves, and waits until the blocks fit the text. Returns false if they do not.
    pub async fn settle_blocks(self: &Rc<Self>) -> bool {
        while self.is_stale() {
            if !self.settle_edit().await {
                return false;
            }
            // A refresh can replace this load, and this load can replace the one of a refresh.
            self.clone().load_view_now().await;
        }
        true
    }

    /// Runs an action after the save. Without an open change, it runs at once.
    pub fn after_save(self: &Rc<Self>, action: impl FnOnce(&Rc<App>) + 'static) {
        if !self.saving.get() && !self.is_edited() {
            return action(self);
        }
        let app = self.clone();
        spawn(async move {
            if app.settle_edit().await {
                action(&app);
            } else {
                app.select_edited_file();
            }
        });
    }
}
