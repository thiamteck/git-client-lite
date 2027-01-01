//! The dialogs for worktrees, and the switch to a branch that another worktree can use.

use super::{App, NewWorktreeWindow, Slot, WorktreeAction, WorktreeRow, WorktreesWindow};
use super::{display, model, spawn};
use crate::branches::{self, Branch};
use crate::worktrees::{self, Losses, Worktree, names};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

/// The command of the repository menu.
pub const WORKTREES: &str = "Worktrees...";
const ADD: &str = "New Worktree";
const DELETE: &str = "Delete Worktree";

fn row(worktree: &Worktree) -> WorktreeRow {
    let marks = [
        (worktree.main, "main"),
        (worktree.bare, "bare"),
        (worktree.current, "current"),
        (worktree.missing, "missing"),
    ];
    let marks: Vec<_> = marks.iter().filter(|(on, _)| *on).map(|(_, mark)| *mark).collect();
    WorktreeRow {
        name: worktree.folder.file_name().unwrap_or(worktree.folder.as_os_str()).to_string_lossy().as_ref().into(),
        parent: worktree.folder.parent().map(display).unwrap_or_default().into(),
        branch: worktree.branch.as_deref().unwrap_or(worktree.head.get(..8).unwrap_or_default()).into(),
        mark: marks.join(", ").into(),
        can_open: !worktree.current && !worktree.missing && !worktree.bare,
        can_delete: !worktree.current && !worktree.main,
    }
}

/// Returns the heading, the text, and the button of the question before a delete.
fn question(worktree: &Worktree, losses: &Losses) -> (&'static str, String, &'static str) {
    let folder = display(&worktree.folder);
    if worktree.missing {
        let text = format!(
            "Git does not find {folder}. Perhaps the folder is on a drive that is not connected, or it has a new name.\
             \n\nThis removes only the entry in Git. It deletes no file."
        );
        return ("Remove the entry of this worktree?", text, "Remove");
    }
    let mut text = format!("This deletes the folder {folder}.");
    if worktree.branch.is_some() {
        text += " The branch and its commits stay.";
    }
    if !losses.ignored.is_empty() {
        text += &format!("\n\nGit ignores these files, so you cannot get them back:\n\n{}", names(&losses.ignored));
    }
    ("Delete this worktree?", text, "Delete")
}

impl App {
    /// Switches to a branch, or offers to open the worktree that uses it.
    pub async fn switch(self: Rc<Self>, branch: Branch) {
        let Some(folder) = branch.worktree.clone() else {
            self.write("Switch", move |git, _| branches::switch(git, &branch)).await;
            return;
        };
        let heading = format!("{} is open in another worktree", branch.name);
        let text = format!("Git allows a branch in only one folder at a time. This one is in {}.", display(&folder));
        if self.ask(&heading, &text, "Open Worktree").await {
            self.open_worktree(&folder).await;
        }
    }

    /// Opens a folder in a new window of the app.
    pub async fn open_worktree(&self, folder: &Path) {
        let start = std::env::current_exe().and_then(|exe| Command::new(exe).arg(folder).spawn());
        if let Err(error) = start {
            self.error("The app cannot open a new window", &error.to_string()).await;
        }
    }

    async fn worktree_list(&self) -> Option<Vec<Worktree>> {
        match self.read(Slot::Worktrees, worktrees::list).await? {
            Ok(list) => Some(list),
            Err(error) => {
                self.error("Git cannot list the worktrees", &error.to_string()).await;
                None
            }
        }
    }

    pub async fn new_worktree(self: Rc<Self>, from: Branch) {
        let root = self.root();
        let Some(list) = self.worktree_list().await else { return };
        let Some(main) = list.first().map(|worktree| worktree.folder.clone()) else { return };
        let needs_branch = from.current || from.worktree.is_some() || from.remote.is_some();
        let mut branch = match needs_branch {
            true => worktrees::free_name(&from.name, &self.log.borrow().branches),
            false => String::new(),
        };
        let folder_name = move |branch: &str, from: &str| {
            worktrees::folder_name(&main, if branch.trim().is_empty() { from } else { branch.trim() })
        };
        let folder_name = Rc::new(folder_name);
        let (mut folder, mut name) = (display(&self.parent_folder()), folder_name(&branch, &from.name));
        loop {
            let window = NewWorktreeWindow::new().unwrap();
            window.set_from(from.label().into());
            window.set_needs_branch(needs_branch);
            // The folder follows the branch until the user changes it.
            let last = RefCell::new(folder_name(&branch, &from.name));
            window.set_branch(branch.into());
            window.set_folder(folder.into());
            window.set_name(name.into());
            window.on_branch_edited({
                let (window, from, folder_name) = (window.as_weak(), from.name.clone(), folder_name.clone());
                move |branch| {
                    let (window, name) = (window.unwrap(), folder_name(&branch, &from));
                    if window.get_name() == last.replace(name.clone()) {
                        window.set_name(name.into());
                    }
                }
            });
            window.on_browse({
                let window = window.as_weak();
                move || {
                    let window = window.unwrap();
                    spawn(async move {
                        let dialog = rfd::AsyncFileDialog::new().set_parent(&window.window().window_handle());
                        if let Some(folder) = dialog.pick_folder().await {
                            window.set_folder(display(folder.path()).into());
                        }
                    });
                }
            });
            let accepted =
                self.modal(&window, false, |window, reply| window.on_done(move |accepted| reply.send(accepted))).await;
            if !accepted || self.root() != root {
                return;
            }
            (branch, folder, name) = (window.get_branch().into(), window.get_folder().into(), window.get_name().into());
            let (from, new, parent, name) = (from.clone(), branch.clone(), PathBuf::from(folder.trim()), name.clone());
            match self.run_write(ADD, move |git, _| worktrees::add(git, &from, &new, &parent, &name)).await {
                Some(Ok(folder)) => return self.open_worktree(&folder).await,
                Some(Err(error)) => self.error(&format!("{ADD} failed"), &error.to_string()).await,
                None => return self.not_started(ADD).await,
            }
        }
    }

    pub async fn manage_worktrees(self: Rc<Self>) {
        let (root, mut current) = (self.root(), 0);
        while let Some(list) = self.worktree_list().await {
            let window = WorktreesWindow::new().unwrap();
            window.set_rows(model(list.iter().map(row).collect()));
            window.set_current(current.min(list.len() as i32 - 1));
            let action =
                self.modal(&window, false, |window, reply| window.on_done(move |action| reply.send(action))).await;
            if self.root() != root {
                return;
            }
            current = window.get_current();
            let Some(worktree) = list.get(current as usize).cloned() else { return };
            match action {
                WorktreeAction::Open => return self.open_worktree(&worktree.folder).await,
                WorktreeAction::Delete => self.delete_worktree(worktree).await,
                WorktreeAction::Close => return,
            }
            if self.root() != root {
                return;
            }
        }
    }

    async fn delete_worktree(self: &Rc<Self>, worktree: Worktree) {
        let (root, there) = (self.root(), worktree.clone());
        let losses = match self.read(Slot::Worktrees, move |git| worktrees::losses(git, &there)).await {
            Some(Ok(losses)) => losses,
            None => return,
            Some(Err(error)) => return self.error(&format!("{DELETE} failed"), &error.to_string()).await,
        };
        if let Some(reason) = losses.refusal() {
            return self.error("The worktree stays", &reason).await;
        }
        let (heading, text, button) = question(&worktree, &losses);
        if self.ask(heading, &text, button).await && self.root() == root {
            let result = self.run_write(DELETE, move |git, _| worktrees::remove(git, &worktree, &losses)).await;
            if result.is_none() {
                return self.not_started(DELETE).await;
            }
            self.report(DELETE, result).await;
        }
    }
}
