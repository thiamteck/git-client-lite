//! What the view area shows, and how it loads it again after a refresh.

use super::commit_tab::commands;
use super::edit_view::Edit;
use super::{App, Slot, spawn};
use crate::blame;
use crate::diff::{FileBlocks, FileDiff, commit_diff, file_at, worktree_diff, worktree_file};
use crate::edit::{self, Base};
use crate::git::{Git, GitError};
use crate::log::Change;
use crate::notes;
use crate::part::has_parts;
use crate::status::{Entry, Kind};
use crate::text::Content;
use std::rc::Rc;

#[derive(Clone)]
pub enum View {
    /// A file on disk. One path can be both deleted from the index and unversioned.
    Worktree {
        path: String,
        unversioned: bool,
        /// The changelist of the row that the user clicked.
        list: Option<String>,
    },
    Commit {
        hash: String,
        parent: Option<String>,
        change: Change,
        /// The line that the view shows first. Without it, this is the first change.
        line: Option<usize>,
    },
}

enum Loaded {
    /// With the entry and the bytes on disk, the user can edit the file.
    Diff(Box<FileDiff>, Option<Box<(Entry, Base)>>),
    File(Content),
}

/// Compares a file on disk with the last commit. The user can edit it if both sides are text that the app can write.
fn editable_diff(git: &Git, mut entry: Entry, ignore_spaces: bool) -> Result<Loaded, GitError> {
    let mut diff = worktree_diff(git, &entry, ignore_spaces)?;
    if matches!(entry.kind, Kind::Renamed { .. }) && diff.old == Content::Missing {
        // A commit completed the rename.
        entry.kind = Kind::Modified;
        diff = worktree_diff(git, &entry, ignore_spaces)?;
    }
    let base = match (&diff.old, &diff.new) {
        (Content::Text(_), Content::Text(new)) => {
            edit::open(git, &entry.path).filter(|(text, _)| text == new).map(|(_, base)| base)
        }
        _ => None,
    };
    Ok(Loaded::Diff(Box::new(diff), base.map(|base| Box::new((entry, base)))))
}

impl App {
    pub fn view_worktree(self: &Rc<Self>, path: &str, unversioned: bool) {
        self.open_view(View::Worktree { path: path.into(), unversioned, list: None }, false);
    }

    /// Opens a view as a diff, or as the plain file.
    pub fn open_view(self: &Rc<Self>, view: View, as_file: bool) {
        self.after_save(move |app| {
            let same = matches!(&view, View::Worktree { path, .. }
                if app.edit.borrow().as_ref().is_some_and(|edit| edit.path == *path));
            if !same || as_file {
                app.lock_edit(true);
                *app.edit.borrow_mut() = None;
            }
            *app.view.borrow_mut() = Some(view);
            app.ui.set_view_as_file(as_file);
            app.ui.set_view_note("".into());
            app.load_view();
        });
    }

    pub fn load_view(self: &Rc<Self>) {
        spawn(self.clone().load_view_now());
    }

    pub async fn load_view_now(self: Rc<Self>) {
        let Some(view) = self.view.borrow().clone().filter(|_| !self.is_edited()) else { return };
        let (as_file, ignore_spaces) = (self.ui.get_view_as_file(), self.ui.get_ignore_spaces());
        match view {
            View::Worktree { path, unversioned, .. } => {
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
                    return self.load_merge(path).await;
                }
                let entry = entry.filter(|entry| entry.kind != Kind::Unversioned);
                let kind = entry.as_ref().map(|entry| entry.kind.clone());
                // An edit can take the file out of the list, or out of its rename.
                let edit = self.edit.borrow().as_ref().filter(|edit| edit.path == path).map(|edit| edit.entry.clone());
                let entry = entry.or(edit);
                self.ui.set_view_has_diff(entry.is_some());
                let mut title = match entry.as_ref().map(|entry| &entry.kind) {
                    Some(Kind::Renamed { from }) => format!("{from} → {path}"),
                    _ => path.clone(),
                };
                if let Some(list) = self.view_list(&path) {
                    title += &format!(" ({list})");
                }
                // An open operation commits complete files.
                let kind = kind.filter(|_| !self.commit.borrow().status.is_open());
                let file = path.clone();
                let loaded = self.read(Slot::View, move |git| match entry.filter(|_| !as_file) {
                    Some(entry) => editable_diff(git, entry, ignore_spaces),
                    None => Ok(Loaded::File(worktree_file(git, &file))),
                });
                let loaded = loaded.await;
                self.show_loaded(&title, &path, kind, loaded).await;
            }
            View::Commit { hash, parent, change, line } => {
                self.ui.set_view_has_diff(true);
                let short = &hash[..8];
                let title = match change.old_path == change.path {
                    true => format!("{} ({short})", change.path),
                    false => format!("{} → {} ({short})", change.old_path, change.path),
                };
                let path = change.path.clone();
                let loaded = self.read(Slot::View, move |git| {
                    if as_file {
                        return Ok(Loaded::File(file_at(git, &hash, &change.path)));
                    }
                    commit_diff(git, parent.as_deref(), &hash, &change.old_path, &change.path, ignore_spaces)
                        .map(|diff| Loaded::Diff(Box::new(diff), None))
                });
                let loaded = loaded.await;
                let is_shown = loaded.is_some();
                self.clone().show_loaded(&title, &path, None, loaded).await;
                if let (true, Some(line), Some(editor)) = (is_shown, line, &*self.editor.borrow()) {
                    editor.go_to_line(line);
                }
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
        // The user typed during the load. The next save loads the view again.
        if self.is_edited() {
            return;
        }
        let one_text = matches!(loaded, Some(Ok(Loaded::File(Content::Text(_)))));
        match loaded {
            Some(Ok(Loaded::Diff(mut diff, editable))) => {
                let edited = self.unseen_edit().is_some_and(|edited| edited == path);
                let chosen = kind.is_some_and(|kind| has_parts(&kind, &diff.blocks));
                let (base, blocks) = (std::mem::take(&mut diff.base), std::mem::take(&mut diff.blocks));
                let file = FileBlocks { path: path.into(), base, blocks };
                if chosen {
                    // Another window can change the lists before this window has a refresh.
                    if let Some(Ok(notes)) = self.git.borrow().as_ref().map(notes::load) {
                        self.commit.borrow_mut().lists = notes.lists;
                    }
                    let old = self.commit.borrow().lists.clone();
                    if self.commit.borrow_mut().carry(&file, edited) {
                        self.note_joined(old.active());
                    }
                    self.save_lists(&old);
                }
                let units = self.commit.borrow().units_in(path, &file.blocks, self.view_list(path).as_deref()).0;
                let two_columns = if chosen && units.iter().any(|unit| unit.row.is_some()) {
                    "Two columns: a block is split"
                } else if diff.old_lines.iter().any(|old| old.text.split('\n').count() > i16::MAX as usize) {
                    "Two columns: a block is very long"
                } else {
                    ""
                };
                self.ui.set_two_columns(two_columns.into());
                let one_column = self.ui.get_one_column() && two_columns.is_empty();
                self.show_diff(title, path, &diff, editable.is_some(), one_column);
                let saved = if let Content::Text(text) = diff.new { text } else { String::new() };
                let edit = editable.map(|edit| *edit).map(|(entry, base)| Edit {
                    path: path.into(),
                    entry,
                    base,
                    saved,
                    warned: false,
                    choice: None,
                });
                *self.edit.borrow_mut() = edit;
                self.lock_edit(false);
                *self.shown_blocks.borrow_mut() = chosen.then_some(file);
            }
            Some(Ok(Loaded::File(content))) => {
                *self.edit.borrow_mut() = None;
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

    /// Shows a diff in one column or in two. The user stays at the same line.
    pub async fn change_columns(self: Rc<Self>, one: bool) {
        if !self.settle_edit().await {
            return;
        }
        // A binary file has no text in the editor.
        let line = match &*self.editor.borrow() {
            Some(editor) if editor.panes() > 0 => Some(*editor.selected_lines(editor.panes() - 1).start()),
            _ => None,
        };
        self.ui.set_one_column(one);
        self.clone().load_view_now().await;
        if let (Some(line), Some(editor)) = (line, &*self.editor.borrow())
            && !editor.is_editable()
        {
            editor.go_to_line(line);
        }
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
            View::Worktree { path, unversioned, .. } => {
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
