//! The list of stashes, with the files of the open one.

use super::log_panel::status_color;
use super::view::View;
use super::{App, FileRow, MenuItem, Slot, item, set_rows, spawn};
use crate::stash::{self, File, Stash};
use std::rc::Rc;

#[derive(Default)]
pub struct StashTab {
    stashes: Vec<Stash>,
    /// The hash of the stash that shows its files.
    open: Option<String>,
    files: Vec<File>,
}

impl StashTab {
    /// The row after the open stash, where its files start.
    fn first_file(&self) -> Option<usize> {
        let open = self.open.as_ref()?;
        Some(self.stashes.iter().position(|stash| stash.hash == *open)? + 1)
    }

    fn file(&self, row: usize) -> Option<&File> {
        self.files.get(row.checked_sub(self.first_file()?)?)
    }

    fn stash(&self, row: usize) -> Option<&Stash> {
        match self.first_file() {
            Some(first) if row >= first + self.files.len() => self.stashes.get(row - self.files.len()),
            Some(first) if row >= first => None,
            _ => self.stashes.get(row),
        }
    }
}

fn stash_rows(stashes: &[Stash], open: Option<(&str, &[File])>) -> Vec<FileRow> {
    let mut rows = vec![];
    for stash in stashes {
        let files = open.filter(|(hash, _)| *hash == stash.hash).map(|(_, files)| files);
        rows.push(FileRow {
            depth: 0,
            name: stash.message.as_str().into(),
            detail: stash.date.as_str().into(),
            folder: true,
            open: files.is_some(),
            kind: 0,
        });
        rows.extend(files.unwrap_or_default().iter().map(|file| FileRow {
            depth: 1,
            name: file.change.path.as_str().into(),
            detail: "".into(),
            folder: false,
            open: false,
            kind: status_color(file.change.status),
        }));
    }
    rows
}

impl App {
    pub fn connect_stash_tab(self: &Rc<Self>) {
        let ui = &self.ui;
        ui.on_stash(self.handler(|app| spawn(app.clone().stash())));
        let app = self.clone();
        ui.on_select_stash_file(move |row| {
            let file = app.stashes.borrow().file(row as usize).cloned();
            if let Some(File { commit, parent, change }) = file {
                app.open_view(View::Commit { hash: commit, parent, change, line: None }, false);
            }
        });
        let app = self.clone();
        ui.on_fold_stash(move |row, open| spawn(app.clone().fold_stash(row as usize, open)));
        let app = self.clone();
        ui.on_stash_menu(move |row, x, y| app.stash_menu(row as usize, x, y));
    }

    pub async fn refresh_stashes(self: Rc<Self>) {
        // An error here also appears in the status, so it is not shown twice.
        let Some(Ok(stashes)) = self.read(Slot::Stashes, stash::list).await else { return };
        {
            let mut tab = self.stashes.borrow_mut();
            if tab.stashes == stashes {
                return;
            }
            tab.stashes = stashes;
            if tab.first_file().is_none() {
                tab.open = None;
                tab.files.clear();
            }
        }
        self.ui.set_current_stash(-1);
        self.update_stash_rows();
    }

    pub fn update_stash_rows(&self) {
        let tab = self.stashes.borrow();
        let open = tab.open.as_deref().map(|hash| (hash, tab.files.as_slice()));
        set_rows(&self.ui.get_stashes(), stash_rows(&tab.stashes, open));
    }

    async fn fold_stash(self: Rc<Self>, row: usize, open: bool) {
        let hash = {
            let mut tab = self.stashes.borrow_mut();
            let Some(hash) = tab.stash(row).map(|stash| stash.hash.clone()) else { return };
            if (tab.open.as_ref() == Some(&hash)) == open {
                return;
            }
            tab.open = open.then(|| hash.clone());
            tab.files.clear();
            // The files of another stash can disappear above this row.
            let position = tab.stashes.iter().position(|stash| stash.hash == hash);
            self.ui.set_current_stash(position.map_or(-1, |row| row as i32));
            hash
        };
        self.update_stash_rows();
        if !open {
            return;
        }
        let of = hash.clone();
        let files = match self.read(Slot::StashFiles, move |git| stash::files(git, &of)).await {
            Some(Ok(files)) => files,
            Some(Err(error)) => return self.error("The stash did not open", &error.to_string()).await,
            None => return,
        };
        if self.stashes.borrow().open.as_ref() == Some(&hash) {
            self.stashes.borrow_mut().files = files;
            self.update_stash_rows();
        }
    }

    fn stash_menu(self: &Rc<Self>, row: usize, x: f32, y: f32) {
        // The list can change while the menu is open, so the menu keeps its stash.
        let Some(stash) = self.stashes.borrow().stash(row).cloned() else { return };
        let enabled = self.writing.borrow().is_none() && !self.commit.borrow().status.is_open();
        let items = ["Apply", "Drop..."].map(|text| MenuItem { enabled, ..item(text, "") });
        self.menu(x, y, items.into(), false, move |app, i| {
            let (app, stash) = (app.clone(), stash.clone());
            match i {
                0 => spawn(app.apply_stash(stash)),
                _ => spawn(app.drop_stash(stash)),
            }
        });
    }

    pub async fn stash(self: Rc<Self>) {
        let text = "This stashes all open changes, also files that are not checked.";
        let root = self.root();
        let answer = self.dialog_with_option("Stash Changes", text, "Stash", "Include unversioned files").await;
        let Some((message, unversioned)) = answer.filter(|_| self.root() == root) else { return };
        match self.run_write("Stash", move |git, _| stash::push(git, message.trim(), unversioned)).await {
            Some(Ok(false)) => {
                let text = "Only unversioned files are open. Turn on \"Include unversioned files\".";
                self.error("Nothing to stash", text).await;
            }
            Some(Err(error)) => {
                self.report("Stash", Some(Err(error))).await;
            }
            Some(Ok(true)) | None => {}
        }
    }

    async fn apply_stash(self: Rc<Self>, stash: Stash) {
        match self.run_write("Apply", move |git, _| stash::apply(git, &stash.hash)).await {
            Some(Ok(true)) => {
                self.ui.set_tab(0);
                let text = "Solve them in the Commit tab. The stash stays in the list until you drop it.";
                self.error("The stash has conflicts", text).await;
            }
            Some(Err(error)) => {
                self.report("Apply", Some(Err(error))).await;
            }
            Some(Ok(false)) | None => {}
        }
    }

    async fn drop_stash(self: Rc<Self>, stash: Stash) {
        let root = self.root();
        let heading = format!("Drop the stash {}?", stash.message);
        if self.ask(&heading, "This deletes the stash. You cannot undo it.", "Drop").await && self.root() == root {
            self.write("Drop", move |git, _| stash::drop(git, &stash.hash)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::Change;

    fn file(path: &str, status: char) -> File {
        let change = Change { status, old_path: path.into(), path: path.into() };
        File { commit: "two".into(), parent: None, change }
    }

    #[test]
    fn only_the_open_stash_shows_its_files() {
        let stash = |name: &str| Stash { hash: name.into(), message: name.into(), date: "2026-12-30 10:00".into() };
        let (stashes, files) =
            ([stash("one"), stash("two"), stash("three")], [file("a.txt", 'M'), file("src/b.rs", 'A')]);
        let rows = stash_rows(&stashes, Some(("two", &files)));
        let names: Vec<_> = rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["one", "two", "a.txt", "src/b.rs", "three"]);
        assert_eq!(rows.iter().map(|row| row.depth).collect::<Vec<_>>(), [0, 0, 1, 1, 0]);
        assert_eq!(rows.iter().map(|row| row.open).collect::<Vec<_>>(), [false, true, false, false, false]);
        assert!(stash_rows(&stashes, None).iter().all(|row| row.folder && !row.open));
    }

    #[test]
    fn finds_the_stash_or_the_file_of_a_row() {
        let stash = |name: &str| Stash { hash: name.into(), message: name.into(), date: String::new() };
        let mut tab = StashTab { stashes: vec![stash("one"), stash("two"), stash("three")], ..StashTab::default() };
        assert_eq!(tab.stash(2).unwrap().hash, "three");
        tab.open = Some("two".into());
        tab.files = vec![file("a.txt", 'M'), file("src/b.rs", 'A')];
        let stashes: Vec<_> = (0..6).map(|row| tab.stash(row).map(|stash| stash.hash.as_str())).collect();
        assert_eq!(stashes, [Some("one"), Some("two"), None, None, Some("three"), None]);
        let files: Vec<_> = (0..6).map(|row| tab.file(row).map(|file| file.change.path.as_str())).collect();
        assert_eq!(files, [None, None, Some("a.txt"), Some("src/b.rs"), None, None]);
    }
}
