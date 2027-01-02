//! The menus and the questions for changelists.

use super::patches::{self, Source};
use super::view::View;
use super::{App, MenuItem, item, spawn};
use crate::diff::FileBlocks;
use crate::lists::Lists;
use std::rc::Rc;

pub const MOVE: &str = "Move to Another Changelist...";
const NEW: &str = "New Changelist...";
const ACTIVATE: &str = "Set Active Changelist";
const RENAME: &str = "Rename Changelist...";
const DELETE: &str = "Delete Changelist";

/// What the user moves to another list.
#[derive(Clone)]
pub enum Moved {
    /// Each path, and the list from which it goes.
    Files(Vec<(String, String)>),
    Blocks(FileBlocks, Vec<usize>),
}

impl App {
    /// Returns the list of the view, if this file has blocks in it and in other lists.
    pub fn view_list(&self, path: &str) -> Option<String> {
        let Some(View::Worktree { path: shown, list: Some(list), .. }) = &*self.view.borrow() else { return None };
        let tab = self.commit.borrow();
        let lists = tab.shown_lists();
        let found = shown == path && lists.is_split(path) && lists.lists_of(path).contains(&list.as_str());
        found.then(|| list.clone())
    }

    /// Stores the lists after a refresh. Without the right to write, each refresh finds the same result again.
    pub fn save_lists(&self, old: &Lists) {
        let lists = self.commit.borrow().lists.clone();
        if lists != *old {
            let _ = self.store_notes(|notes| notes.lists = lists);
        }
    }

    pub fn note_joined(&self, list: &str) {
        self.ui.set_view_note(format!("Blocks of two changelists joined. The block is in {list} now.").into());
    }

    async fn change_lists(self: &Rc<Self>, change: impl FnOnce(&mut Lists)) {
        let changed = self.commit.borrow().changed_paths();
        self.change_notes(|notes| {
            notes.lists.update(changed.iter().map(String::as_str));
            change(&mut notes.lists);
        })
        .await;
    }

    /// The menu of a list.
    pub fn list_menu(self: &Rc<Self>, list: &str, x: f32, y: f32) {
        let commands = {
            let tab = self.commit.borrow();
            let (lists, on) = (&tab.lists, !tab.status.is_open() && self.writing.borrow().is_none());
            let patch = on && patches::can_create(&tab.status) && !tab.files_in(list).is_empty();
            [
                (NEW, on),
                (ACTIVATE, on && lists.active() != list),
                (RENAME, on),
                (DELETE, on && !lists.is_default(list)),
                (patches::CREATE, patch),
                (patches::COPY, patch),
            ]
        };
        let items = commands.map(|(text, enabled)| MenuItem { enabled, ..item(text, "") });
        let list = list.to_string();
        self.menu(x, y, items.into(), false, move |app, i| {
            let (app, list) = (app.clone(), list.clone());
            spawn(async move {
                match commands[i].0 {
                    NEW => {
                        if let Some(name) = app.ask_list(NEW, "Create", None).await {
                            app.change_lists(|lists| lists.add(&name)).await;
                        }
                    }
                    ACTIVATE => app.activate_list(&list).await,
                    RENAME => {
                        if let Some(name) = app.ask_list(RENAME, "Rename", Some(&list)).await {
                            app.follow_list(&list, &name);
                            app.change_lists(|lists| lists.rename(&list, &name)).await;
                        }
                    }
                    command @ (patches::CREATE | patches::COPY) => {
                        let files = app.commit.borrow().files_in(&list);
                        app.make_patch(Source::Files(files), list, command);
                    }
                    _ => app.delete_list(&list).await,
                }
            });
        });
    }

    /// Asks for the name of a list until the app can use it. Returns nothing if the user cancels.
    async fn ask_list(&self, heading: &str, action: &str, old: Option<&str>) -> Option<String> {
        let (mut name, mut error) = (old.unwrap_or_default().to_string(), "");
        loop {
            let root = self.root();
            let heading = heading.trim_end_matches('.');
            name = self.dialog(heading, "Name", action, Some((&name, error))).await?.trim().to_string();
            if self.root() != root {
                return None;
            }
            match self.commit.borrow().lists.refuses(&name, old) {
                Some(reason) => error = reason,
                None => return Some(name),
            }
        }
    }

    async fn activate_list(self: &Rc<Self>, list: &str) {
        self.change_lists(|lists| lists.activate(list)).await;
        self.commit.borrow_mut().check_active();
        self.update_commit_rows();
    }

    async fn delete_list(self: &Rc<Self>, list: &str) {
        let (root, text) = (self.root(), format!("{list}\n\nIts changes go to the default changelist."));
        let is_empty = self.commit.borrow().lists.is_empty(list);
        if (is_empty || self.ask("Delete the changelist?", &text, "Delete").await) && self.root() == root {
            self.change_lists(|lists| lists.remove(list)).await;
        }
    }

    /// The view keeps showing the blocks of a list with a new name, or of a moved file.
    fn follow_list(&self, old: &str, new: &str) {
        if let Some(View::Worktree { list: Some(list), .. }) = &mut *self.view.borrow_mut()
            && list == old
        {
            *list = new.into();
        }
    }

    /// Shows the other lists, and moves the files or blocks to the one that the user selects.
    pub fn move_menu(self: &Rc<Self>, x: f32, y: f32, moved: Moved) {
        let mut names: Vec<String> = self.commit.borrow().lists.names().into_iter().map(String::from).collect();
        let from = match &moved {
            Moved::Files(files) => files.iter().map(|(_, list)| list.clone()).collect(),
            Moved::Blocks(file, chosen) => {
                let tab = self.commit.borrow();
                let lists = tab.lists.block_lists(&file.path, &file.blocks);
                chosen.iter().map(|i| lists[*i].to_string()).collect::<Vec<_>>()
            }
        };
        names.retain(|name| from.iter().any(|from| from != name));
        let items = [NEW].into_iter().chain(names.iter().map(String::as_str)).map(|name| item(name, "")).collect();
        self.menu(x, y, items, false, move |app, i| {
            let (app, moved) = (app.clone(), moved.clone());
            let name = i.checked_sub(1).map(|i| names[i].clone());
            spawn(async move {
                let name = match name {
                    Some(name) => name,
                    None => match app.ask_list(NEW, "Create", None).await {
                        Some(name) => name,
                        None => return,
                    },
                };
                app.move_changes(&moved, &name).await;
            });
        });
    }

    pub async fn move_changes(self: &Rc<Self>, moved: &Moved, to: &str) {
        let view = self.view.borrow().clone();
        if let (Moved::Files(files), Some(View::Worktree { path, list: Some(list), .. })) = (moved, view)
            && files.contains(&(path, list.clone()))
        {
            self.follow_list(&list, to);
        }
        let changed = self.commit.borrow().changed_paths();
        let app = self.clone();
        self.change_notes(move |notes| {
            notes.lists.update(changed.iter().map(String::as_str));
            if !notes.lists.names().contains(&to) {
                notes.lists.add(to);
            }
            // The tab also moves the checks.
            let mut tab = app.commit.borrow_mut();
            tab.lists = std::mem::take(&mut notes.lists);
            match moved {
                Moved::Files(files) => tab.move_files(files, to),
                Moved::Blocks(file, chosen) => tab.move_blocks(file, chosen, to),
            }
            notes.lists = tab.lists.clone();
        })
        .await;
        self.update_commit_rows();
    }
}
