//! What the view area shows, and how it loads it again after a refresh.

use super::commit_tab::commands;
use super::{App, Slot, spawn};
use crate::blame;
use crate::diff::{FileDiff, commit_diff, file_at, worktree_diff, worktree_file};
use crate::git::GitError;
use crate::log::Change;
use crate::part::has_parts;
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
        let (as_file, ignore_spaces) = (self.ui.get_view_as_file(), self.ui.get_ignore_spaces());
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
                if self.can_solve() && entry.as_ref().is_some_and(|entry| entry.kind == Kind::Conflicted) {
                    self.ui.set_view_has_diff(false);
                    self.ui.set_can_annotate(false);
                    *self.shown_blocks.borrow_mut() = None;
                    return spawn(app.load_merge(path));
                }
                let entry = entry.filter(|entry| entry.kind != Kind::Unversioned);
                self.ui.set_view_has_diff(entry.is_some());
                let title = match entry.as_ref().map(|entry| &entry.kind) {
                    Some(Kind::Renamed { from }) => format!("{from} → {path}"),
                    _ => path.clone(),
                };
                // An open operation commits complete files.
                let kind = entry.as_ref().map(|entry| entry.kind.clone());
                let kind = kind.filter(|_| !self.commit.borrow().status.is_open());
                spawn(async move {
                    let file = path.clone();
                    let loaded = app.read(Slot::View, move |git| match entry.filter(|_| !as_file) {
                        Some(entry) => worktree_diff(git, &entry, ignore_spaces).map(Loaded::Diff),
                        None => Ok(Loaded::File(worktree_file(git, &file))),
                    });
                    let loaded = loaded.await;
                    app.show_loaded(&title, &path, kind, loaded).await;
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
                        commit_diff(git, parent.as_deref(), &hash, &change.old_path, &change.path, ignore_spaces)
                            .map(Loaded::Diff)
                    });
                    let loaded = loaded.await;
                    app.show_loaded(&title, &path, None, loaded).await;
                });
            }
        }
    }

    /// With a kind of change, the user can choose blocks of the diff.
    async fn show_loaded(
        self: Rc<Self>,
        title: &str,
        path: &str,
        kind: Option<Kind>,
        loaded: Option<Result<Loaded, GitError>>,
    ) {
        let one_text = matches!(loaded, Some(Ok(Loaded::File(Content::Text(_)))));
        match loaded {
            Some(Ok(Loaded::Diff(diff))) => {
                self.show_diff(title, path, &diff);
                let chosen = kind.is_some_and(|kind| has_parts(&kind, &diff.blocks));
                if chosen {
                    self.commit.borrow_mut().carry(path, &diff.blocks);
                }
                *self.shown_blocks.borrow_mut() = chosen.then(|| (path.into(), diff.blocks));
            }
            Some(Ok(Loaded::File(content))) => {
                self.show_file(title, path, &content);
                *self.shown_blocks.borrow_mut() = None;
            }
            Some(Err(error)) => self.clear_view(&error.to_string()),
            None => return,
        }
        self.update_commit_rows();
        self.ui.set_can_annotate(one_text && self.blame_source().is_some());
        self.load_blame().await;
    }

    /// Opens a file with annotations.
    pub fn annotate(self: &Rc<Self>, view: View) {
        self.blame_asked.set(true);
        self.ui.set_annotate(true);
        self.open_view(view, true);
    }

    /// Returns the commit and the path for the annotations. A file on disk has no commit.
    fn blame_source(&self) -> Option<(Option<String>, String)> {
        match self.view.borrow().clone()? {
            View::Worktree { path, unversioned } => {
                let commit = self.commit.borrow();
                let mut entries: Vec<_> = commit.status.entries.iter().filter(|entry| entry.path == path).collect();
                // The Files tab opens an unversioned file without this mark.
                entries.sort_by_key(|entry| (entry.kind == Kind::Unversioned) != unversioned);
                let entry = entries.first();
                let commands = commands(entry.map(|entry| &entry.kind), false);
                commands.last()?.1.then_some((None, path))
            }
            View::Commit { hash, change, .. } => Some((Some(hash), change.path)),
        }
    }

    /// Shows who changed each line of the file in the view, or removes this information.
    pub async fn load_blame(self: Rc<Self>) {
        let ui = &self.ui;
        let source = self.blame_source().filter(|_| ui.get_can_annotate() && ui.get_annotate());
        let Some((commit, path)) = source else {
            self.show_blame(vec![]);
            return self.blame_asked.set(false);
        };
        let shown = self.shown.get();
        let lines = self.read(Slot::Blame, move |git| blame::load(git, commit.as_deref(), &path)).await;
        // The user can open another file, or turn this off, while Git runs.
        let Some(lines) = lines.filter(|_| self.shown.get() == shown && ui.get_annotate()) else { return };
        let result = lines.map_err(|error| error.to_string()).and_then(|lines| {
            self.show_blame(lines).ok_or("Git counts the lines of this file in a different way.".into())
        });
        if let Err(error) = &result {
            self.show_blame(vec![]);
            if self.blame_asked.take() {
                self.error("No annotations", error).await;
            }
        }
        self.blame_asked.set(false);
    }

    /// Returns nothing if the lines do not fit the text in the editor.
    fn show_blame(&self, lines: Vec<blame::Line>) -> Option<()> {
        let labels: Vec<String> = lines.iter().map(blame::Line::label).collect();
        let fits = self.editor.borrow().as_ref()?.annotate(&labels);
        *self.blame.borrow_mut() = if fits { lines } else { vec![] };
        fits.then_some(())
    }
}
