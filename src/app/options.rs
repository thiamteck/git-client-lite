//! The author and the sign-off line of a commit.

use super::{App, CommitOptionsWindow, Slot, model, set_rows};
use crate::commit;
use crate::git::GitError;
use crate::notes::{self, Notes};
use crate::status::Operation;
use slint::{ComponentHandle, SharedString};
use std::rc::Rc;

impl App {
    /// Changes what the app remembers about the repository. Another window can change the file too, so read it first.
    pub async fn change_notes(self: &Rc<Self>, change: impl FnOnce(&mut Notes)) {
        // Drop the notes that a refresh reads right now.
        let status = &self.reads[Slot::Status as usize];
        status.set(status.get() + 1);
        let saved = self.store_notes(change);
        self.update_commit_rows();
        self.refresh_status();
        if let Err(error) = saved {
            self.error("The app cannot save this", &error.to_string()).await;
        }
    }

    pub fn store_notes(&self, change: impl FnOnce(&mut Notes)) -> Result<(), GitError> {
        let Some(git) = self.git.borrow().clone() else { return Ok(()) };
        let mut notes = notes::load(&git)?;
        change(&mut notes);
        let saved = notes::save(&git, &notes);
        self.ui.set_sign_off(notes.sign_off);
        self.commit.borrow_mut().lists = notes.lists;
        saved
    }

    pub async fn set_star(self: Rc<Self>, branch: String, on: bool) {
        self.change_notes(|notes| {
            notes.stars.insert(branch, on);
        })
        .await;
        self.refresh_branches().await;
    }

    pub async fn commit_options(self: Rc<Self>) {
        let root = self.root();
        let Some(authors) = self.read(Slot::Authors, commit::recent_authors).await else { return };
        let window = CommitOptionsWindow::new().unwrap();
        window.set_author(self.ui.get_author());
        // Git or the operation decides who the author is.
        window.set_author_enabled(self.commit.borrow().status.operation == Operation::None);
        window.set_sign_off(self.ui.get_sign_off());
        window.set_authors(model(vec![]));
        window.on_edited({
            let window = window.as_weak();
            move |text| {
                let text = text.trim().to_lowercase();
                let found = authors.iter().filter(|author| author.to_lowercase().contains(&text));
                set_rows(&window.unwrap().get_authors(), found.map(SharedString::from).collect());
            }
        });
        window.invoke_edited(window.get_author());
        let accepted = self.modal(&window, false, |window, reply| {
            let this = window.as_weak();
            window.on_done(move |accepted| {
                let window = this.unwrap();
                let author = window.get_author();
                if accepted && !author.trim().is_empty() && !commit::is_author(author.trim()) {
                    return window.set_error("Use the form Name <email>.".into());
                }
                reply.send(accepted);
            });
        });
        if !accepted.await || self.root() != root {
            return;
        }
        self.ui.set_author(window.get_author().trim().into());
        let sign_off = window.get_sign_off();
        if sign_off != self.ui.get_sign_off() {
            self.change_notes(|notes| notes.sign_off = sign_off).await;
        }
    }
}
