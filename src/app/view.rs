//! What the view area shows, and how it loads it again after a refresh.

use super::{App, Slot, spawn};
use crate::diff::{FileDiff, commit_diff, file_at, worktree_diff, worktree_file};
use crate::git::GitError;
use crate::log::Change;
use crate::status::Kind;
use crate::text::Content;
use std::rc::Rc;

#[derive(Clone)]
pub enum View {
    /// A file on disk. One path can be both deleted from the index and unversioned.
    Worktree {
        path: String,
        unversioned: bool,
    },
    Commit {
        hash: String,
        parent: Option<String>,
        change: Change,
    },
}

enum Loaded {
    Diff(FileDiff),
    File(Content),
}

impl App {
    pub fn view_worktree(self: &Rc<Self>, path: &str, unversioned: bool) {
        self.open_view(View::Worktree { path: path.into(), unversioned }, false);
    }

    /// Opens a view as a diff, or as the plain file.
    pub fn open_view(self: &Rc<Self>, view: View, as_file: bool) {
        *self.view.borrow_mut() = Some(view);
        self.ui.set_view_as_file(as_file);
        self.load_view();
    }

    pub fn load_view(self: &Rc<Self>) {
        let Some(view) = self.view.borrow().clone() else { return };
        let app = self.clone();
        let as_file = self.ui.get_view_as_file();
        match view {
            View::Worktree { path, unversioned } => {
                let entry = self
                    .commit
                    .borrow()
                    .status
                    .entries
                    .iter()
                    .find(|entry| entry.path == path && (entry.kind == Kind::Unversioned) == unversioned)
                    .cloned();
                if self.in_merge() && entry.as_ref().is_some_and(|entry| entry.kind == Kind::Conflicted) {
                    self.ui.set_view_has_diff(false);
                    return spawn(app.load_merge(path));
                }
                let entry = entry.filter(|entry| entry.kind != Kind::Unversioned);
                self.ui.set_view_has_diff(entry.is_some());
                let title = match entry.as_ref().map(|entry| &entry.kind) {
                    Some(Kind::Renamed { from }) => format!("{from} → {path}"),
                    _ => path.clone(),
                };
                spawn(async move {
                    let file = path.clone();
                    let loaded = app.read(Slot::View, move |git| match entry.filter(|_| !as_file) {
                        Some(entry) => worktree_diff(git, &entry).map(Loaded::Diff),
                        None => Ok(Loaded::File(worktree_file(git, &file))),
                    });
                    app.show_loaded(&title, &path, loaded.await);
                });
            }
            View::Commit { hash, parent, change } => {
                self.ui.set_view_has_diff(true);
                let short = &hash[..8];
                let title = match change.old_path == change.path {
                    true => format!("{} ({short})", change.path),
                    false => format!("{} → {} ({short})", change.old_path, change.path),
                };
                spawn(async move {
                    let path = change.path.clone();
                    let loaded = app.read(Slot::View, move |git| {
                        if as_file {
                            return Ok(Loaded::File(file_at(git, &hash, &change.path)));
                        }
                        commit_diff(git, parent.as_deref(), &hash, &change.old_path, &change.path).map(Loaded::Diff)
                    });
                    app.show_loaded(&title, &path, loaded.await);
                });
            }
        }
    }

    fn show_loaded(&self, title: &str, path: &str, loaded: Option<Result<Loaded, GitError>>) {
        match loaded {
            Some(Ok(Loaded::Diff(diff))) => self.show_diff(title, path, &diff),
            Some(Ok(Loaded::File(content))) => self.show_file(title, path, &content),
            Some(Err(error)) => self.clear_view(&error.to_string()),
            None => {}
        }
    }
}
