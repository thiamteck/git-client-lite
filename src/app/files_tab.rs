//! The tree of all files in the repository.

use super::commit_tab::{HISTORY, color, commands};
use super::view::View;
use super::{App, FileRow, MenuItem, Slot, item};
use crate::files::{self, Row};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// The position in `Theme.kinds` for a file without changes.
const UNCHANGED: i32 = 6;

#[derive(Default)]
pub struct FilesTab {
    paths: Vec<String>,
    open: HashSet<String>,
    filter: String,
    rows: Vec<Row>,
    shown: Vec<FileRow>,
}

impl App {
    pub fn connect_files_tab(self: &Rc<Self>) {
        let ui = &self.ui;
        let app = self.clone();
        ui.on_filter_files(move |text| {
            app.files.borrow_mut().filter = text.into();
            app.update_file_rows();
        });
        let app = self.clone();
        ui.on_select_file(move |row| {
            let row = app.files.borrow().rows.get(row as usize).cloned();
            if let Some(row) = row.filter(|row| !row.folder) {
                app.view_worktree(&row.path, false);
            }
        });
        let app = self.clone();
        ui.on_file_menu(move |row, x, y| app.file_menu(row as usize, x, y));
        let app = self.clone();
        ui.on_fold_file(move |row, open| {
            {
                let mut tab = app.files.borrow_mut();
                let Some(row) = tab.rows.get(row as usize).filter(|row| row.folder).cloned() else { return };
                if open {
                    tab.open.insert(row.path)
                } else {
                    tab.open.remove(&row.path)
                };
            }
            app.update_file_rows();
        });
    }

    fn file_menu(self: &Rc<Self>, row: usize, x: f32, y: f32) {
        let row = self.files.borrow().rows.get(row).filter(|row| !row.folder).cloned();
        let Some(Row { path, .. }) = row else { return };
        let entry = self.commit.borrow().status.entries.iter().find(|entry| entry.path == path).cloned();
        let mut commands = commands(entry.as_ref().map(|entry| &entry.kind), self.can_solve());
        // The commands that change the repository are only in the Commit tab.
        let commands = commands.split_off(commands.len() - 2);
        let items = commands.iter().map(|(text, enabled)| MenuItem { enabled: *enabled, ..item(text, "") });
        self.menu(x, y, items.collect(), false, move |app, i| {
            if commands[i].0 == HISTORY {
                app.show_history(None, entry.as_ref().map_or(&path, |entry| entry.committed_path()));
            } else {
                app.annotate(View::Worktree { path: path.clone(), unversioned: false, list: None });
            }
        });
    }

    pub async fn refresh_files(self: Rc<Self>) {
        // An error here also appears in the status, so it is not shown twice.
        if let Some(Ok(paths)) = self.read(Slot::Files, files::list).await {
            self.files.borrow_mut().paths = paths;
            self.update_file_rows();
        }
    }

    pub fn update_file_rows(&self) {
        let commit = self.commit.borrow();
        let kinds: HashMap<&str, i32> =
            commit.status.entries.iter().map(|entry| (entry.path.as_str(), color(&entry.kind))).collect();
        let mut tab = self.files.borrow_mut();
        let rows = files::rows(&tab.paths, &tab.open, &tab.filter);
        let shown: Vec<FileRow> = rows
            .iter()
            .map(|row| FileRow {
                depth: row.depth as i32,
                name: row.name.as_str().into(),
                detail: "".into(),
                folder: row.folder,
                open: row.open,
                kind: kinds.get(row.path.as_str()).copied().unwrap_or(UNCHANGED),
            })
            .collect();
        if shown == tab.shown {
            return;
        }
        let current = tab.rows.get(self.ui.get_current_file() as usize);
        let current = current.and_then(|old| rows.iter().position(|row| row.path == old.path));
        self.ui.set_current_file(current.map_or(-1, |row| row as i32));
        super::set_rows(&self.ui.get_files(), shown.clone());
        tab.rows = rows;
        tab.shown = shown;
    }
}
