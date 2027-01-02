//! The three panes of a file with conflicts, and the commands that solve it.

use super::repositories::CLONE;
use super::view::View;
use super::{App, Slot, spawn};
use crate::commit;
use crate::editor::Pane;
use crate::merge::{self, Loaded, Merge, Take};
use crate::status::Operation;
use slint::ComponentHandle;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

/// The repository and the path of a file with conflicts.
pub type Key = (PathBuf, String);

/// An unfinished result. `merge.result` always has the current text of the result pane.
pub struct Draft {
    merge: Merge,
    pub edited: bool,
}

/// What the view area shows of a merge. The numbers are the values of `merge-view` in main.slint.
const NO_MERGE: i32 = 0;
const NOTICE: i32 = 1;
const PANES: i32 = 2;

impl App {
    pub fn connect_merge_view(self: &Rc<Self>) {
        let ui = &self.ui;
        let app = self.clone();
        ui.on_accept_side(move |yours| {
            if let Some((_, path)) = app.solving() {
                spawn(app.clone().accept(path, if yours { Take::Yours } else { Take::Theirs }));
            }
        });
        ui.on_apply_merge(self.handler(|app| spawn(app.clone().apply_merge())));
        let app = self.clone();
        ui.window().on_close_requested(move || {
            let edited = app.merges.borrow().values().any(|draft| draft.edited);
            let busy = app.ui.get_busy();
            if !edited && busy.is_empty() && !app.saving.get() && !app.is_edited() {
                return slint::CloseRequestResponse::HideWindow;
            }
            let app = app.clone();
            spawn(async move {
                if !app.settle_edit().await {
                    return;
                }
                let text = format!("{busy} still runs. If you close the app now, it cannot complete all steps.");
                let can_close = match busy.as_str() {
                    "" => true,
                    CLONE => app.stop_clone().await,
                    _ => app.ask("Close during a Git command?", &text, "Close").await,
                };
                if !can_close {
                    return;
                }
                let text = "A file has a merge result that you did not apply. The app does not save it.";
                if !edited || app.ask("Close without Apply?", text, "Close").await {
                    app.ui.hide().unwrap();
                }
            });
            slint::CloseRequestResponse::KeepWindowShown
        });
    }

    /// The file that the buttons above the panes solve. After a click on another file, `merging` is still the
    /// old file until the new one is loaded. Then this returns nothing.
    fn solving(&self) -> Option<Key> {
        let key = self.merging.borrow().clone()?;
        let same = matches!(&*self.view.borrow(), Some(View::Worktree { path, .. }) if *path == key.1);
        same.then_some(key)
    }

    /// Loads a file with conflicts. If the panes already show it, they stay as they are.
    pub async fn load_merge(self: Rc<Self>, path: String) {
        let Some(root) = self.root() else { return };
        let file = path.clone();
        let loaded = match self.read(Slot::View, move |git| merge::load(git, &file)).await {
            Some(Ok(Loaded::Merge(merge))) => merge,
            _ if self.is_edited() => return,
            Some(Ok(Loaded::Notice(text))) => {
                self.clear_view(&text);
                self.ui.set_view_title(path.as_str().into());
                self.ui.set_merge_view(NOTICE);
                *self.merging.borrow_mut() = Some((root, path));
                return;
            }
            Some(Err(error)) => return self.clear_view(&error.to_string()),
            None => return,
        };
        let mut hasher = DefaultHasher::new();
        (&root, &path, &loaded.id).hash(&mut hasher);
        let hash = hasher.finish();
        if self.shown.get() == hash {
            return;
        }
        let key = (root, path);
        let merge = match self.merges.borrow().get(&key) {
            Some(draft) if draft.merge.id == loaded.id => draft.merge.clone(),
            _ => loaded,
        };
        let shown = merge.clone();
        let sides =
            self.read(Slot::View, move |git| merge::sides(git, &shown.yours, &shown.result, &shown.theirs)).await;
        let sides = match sides {
            Some(Ok(sides)) => sides,
            Some(Err(error)) => return self.clear_view(&error.to_string()),
            None => return,
        };
        // The user typed before the merge started.
        if self.is_edited() {
            return;
        }
        *self.edit.borrow_mut() = None;
        self.shown.set(hash);
        self.ui.set_view_title(format!("{}: Yours | Result | Theirs", key.1).into());
        self.ui.set_notice("".into());
        self.ui.set_merge_view(PANES);
        if let Some(editor) = &mut *self.editor.borrow_mut() {
            let texts = [&merge.yours, &merge.result, &merge.theirs];
            let pane = |i: usize| Pane { text: texts[i], side: &sides[i], read_only: i != 1 };
            editor.show(&key.1, &[pane(0), pane(1), pane(2)], None);
            editor.realign(&sides.each_ref(), &merge::blocks(&merge.result), None);
        }
        *self.merging.borrow_mut() = Some(key.clone());
        let mut merges = self.merges.borrow_mut();
        let edited = merges.get(&key).is_some_and(|draft| draft.edited && draft.merge.id == merge.id);
        merges.insert(key, Draft { merge, edited });
    }

    /// Tells the window that the view area shows something else now. The result stays in `merges`.
    pub fn leave_merge(&self) {
        *self.merging.borrow_mut() = None;
        self.ui.set_merge_view(NO_MERGE);
    }

    /// Saves the text of the result pane after each change. The panes line up again after a short pause.
    pub fn result_changed(self: &Rc<Self>) {
        let (editor, merging, mut merges) = (self.editor.borrow(), self.merging.borrow(), self.merges.borrow_mut());
        let (Some(editor), Some(key)) = (&*editor, &*merging) else { return };
        let Some(draft) = merges.get_mut(key) else { return };
        draft.merge.result = editor.text();
        draft.edited = true;
        let app = self.clone();
        self.align_timer
            .start(slint::TimerMode::SingleShot, Duration::from_millis(300), move || spawn(app.clone().align()));
    }

    async fn align(self: Rc<Self>) {
        let Some(key) = self.merging.borrow().clone() else { return };
        let Some(merge) = self.merges.borrow().get(&key).map(|draft| draft.merge.clone()) else { return };
        let text = merge.result.clone();
        let sides = self.read(Slot::Align, move |git| merge::sides(git, &merge.yours, &merge.result, &merge.theirs));
        // Without new sides, the panes only keep their old gaps.
        let Some(Ok(sides)) = sides.await else { return };
        // After a newer change, the next pause brings newer sides.
        let current = self.merging.borrow().as_ref() == Some(&key)
            && self.merges.borrow().get(&key).is_some_and(|draft| draft.merge.result == text);
        if let Some(editor) = &mut *self.editor.borrow_mut()
            && current
        {
            editor.realign(&sides.each_ref(), &merge::blocks(&text), None);
        }
    }

    /// Runs the button of a conflict block.
    pub fn block_button(&self, line: usize) {
        let (editor, merging, merges) = (self.editor.borrow(), self.merging.borrow(), self.merges.borrow());
        let (Some(editor), Some(key)) = (&*editor, &*merging) else { return };
        let Some(draft) = merges.get(key) else { return };
        let text = editor.text();
        if let Some((block, side)) = merge::button_at(&text, line) {
            let (range, new) = merge::take(&draft.merge, &text, &block, side);
            editor.replace(range, &new);
        }
    }

    /// Asks before a command that does not use the result of the user. Returns true if the command can run.
    pub async fn can_discard_result(&self, path: &str) -> bool {
        let Some(root) = self.root() else { return false };
        let edited = self.merges.borrow().get(&(root, path.into())).is_some_and(|draft| draft.edited);
        let text = format!("{path}\n\nYou changed the result in the merge panes. This command does not use it.");
        !edited || self.ask("Discard your result?", &text, "Discard").await
    }

    /// Asks before a command that overwrites an edit from another program.
    async fn can_replace_file(&self, path: &str) -> bool {
        let file = path.to_string();
        let Some(edited) = self.read(Slot::Message, move |git| merge::edited_outside(git, &file)).await else {
            return false;
        };
        let text = format!("{path}\n\nThe file changed after the conflict appeared. This replaces those changes.");
        !edited || self.ask("Replace the file on disk?", &text, "Replace").await
    }

    pub async fn accept(self: Rc<Self>, path: String, take: Take) {
        let root = self.root();
        if !self.can_discard_result(&path).await {
            return;
        }
        let file = path.clone();
        let Some(submodule) = self.read(Slot::Message, move |git| merge::is_submodule(git, &file)).await else {
            return;
        };
        let title = if take == Take::Yours { "Accept Yours" } else { "Accept Theirs" };
        if submodule {
            // `merge::accept` protects the work in a submodule. Both commits stay in it.
            if self.root() == root {
                self.write(title, move |git, _| merge::accept(git, &path, take)).await;
            }
            return;
        }
        // Git keeps both versions of a file in the commits of an operation. Without one, a version can be the only copy.
        let safe = self.commit.borrow().status.operation != Operation::None;
        let text =
            format!("{path}\n\nThis keeps only one version of the file. The other version can be the only copy.");
        let replace = match safe {
            true => self.can_replace_file(&path).await,
            false => self.ask("Replace the file?", &text, "Replace").await,
        };
        if !replace {
            return;
        }
        let file = path.clone();
        let markers = self.read(Slot::Message, move |git| merge::side_has_markers(git, &file, take)).await;
        let Some(markers) = markers else { return };
        if markers && !self.ask_about_markers(&path).await || self.root() != root {
            return;
        }
        self.write(title, move |git, _| merge::accept(git, &path, take)).await;
    }

    async fn apply_merge(self: Rc<Self>) {
        let Some(key) = self.solving() else { return };
        let Some(merge) = self.merges.borrow().get(&key).map(|draft| draft.merge.clone()) else { return };
        // Text that the user types from now on would be lost.
        self.lock_result(&key, true);
        if !self.apply(&key, merge).await {
            self.lock_result(&key, false);
        }
    }

    fn lock_result(&self, key: &Key, on: bool) {
        if let Some(editor) = &*self.editor.borrow()
            && self.merging.borrow().as_ref() == Some(key)
        {
            editor.lock(on);
        }
    }

    /// Returns true if the file is solved.
    async fn apply(self: &Rc<Self>, key: &Key, merge: Merge) -> bool {
        let path = key.1.clone();
        if commit::has_conflict_markers(merge.result.as_bytes()) && !self.ask_about_markers(&path).await {
            return false;
        }
        if !self.can_replace_file(&path).await || self.root().as_ref() != Some(&key.0) {
            return false;
        }
        self.write("Apply", move |git, _| merge::apply(git, &path, &merge.result, merge.encoding)).await
    }

    pub async fn ask_about_markers(&self, path: &str) -> bool {
        let text = format!("{path}\n\nThe file still has conflict markers.");
        self.ask("Mark as resolved?", &text, "Mark as Resolved").await
    }

    /// Forgets the results of files that have no conflict anymore.
    pub fn drop_solved_merges(&self, conflicts: &[&str]) {
        let Some(root) = self.root() else { return };
        self.merges
            .borrow_mut()
            .retain(|(repository, path), _| *repository != root || conflicts.contains(&path.as_str()));
    }
}
