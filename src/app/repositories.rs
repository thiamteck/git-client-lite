//! The dialogs that clone and create repositories, and that manage remotes.

use super::{App, CloneWindow, RemoteAction, RemoteRow, RemoteWindow, RemotesWindow, Reply, Slot};
use super::{background, display, model, spawn};
use crate::git::{CANCELED, Cancel, Git};
use crate::remotes::{self, Remote, hide_password};
use crate::repository::{self, Place};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// The title of the running command.
pub const CLONE: &str = "Clone";
const BUSY: &str = "A Git command still runs. Try again after it ends.";

/// What the list shows for a remote.
fn row(remote: &Remote) -> RemoteRow {
    let push = remote.push_url.iter().map(|url| format!(" (push: {})", hide_password(url)));
    RemoteRow {
        name: remote.name.as_str().into(),
        url: (hide_password(&remote.url) + &push.collect::<String>()).into(),
    }
}

impl App {
    /// Returns the folder where the user probably keeps repositories.
    fn parent_folder(&self) -> PathBuf {
        let last = self.root().or_else(|| self.state.borrow().recent.first().cloned());
        let parent = last.and_then(|folder| folder.parent().map(Path::to_path_buf));
        parent.or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from)).unwrap_or_default()
    }

    pub async fn clone_repository(self: Rc<Self>) {
        let (mut url, mut folder, mut name) = (String::new(), display(&self.parent_folder()), String::new());
        loop {
            let window = CloneWindow::new().unwrap();
            window.set_url(url.into());
            window.set_folder(folder.into());
            window.set_name(name.into());
            // The name follows the URL until the user changes it.
            let last = RefCell::new(repository::folder_name(&window.get_url()));
            window.on_url_edited({
                let window = window.as_weak();
                move |url| {
                    let (window, name) = (window.unwrap(), repository::folder_name(&url));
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
            let reply = Reply::new();
            window.on_done({
                let reply = reply.clone();
                move |accepted| reply.send(accepted)
            });
            let size = (window.get_start_width(), window.get_start_height());
            if !self.modal(&window, size, false, |window| window.invoke_start(), reply).await {
                return;
            }
            (url, folder, name) = (window.get_url().into(), window.get_folder().into(), window.get_name().into());
            let (parent, values) = (PathBuf::from(folder.trim()), (url.clone(), name.clone()));
            let job = move |git: &Git, cancel: &_| repository::clone(&values.0, git.root(), &values.1, cancel);
            match self.run_in(Git::outside(&parent), CLONE, job).await {
                Some(Ok((folder, failure))) => {
                    self.open(&folder).await;
                    if let Some(failure) = failure {
                        self.error("The clone is not complete", &failure.to_string()).await;
                    }
                    return;
                }
                Some(Err(error)) if error.output == CANCELED => return,
                Some(Err(error)) => self.error("Clone failed", &error.to_string()).await,
                None => self.error("Clone failed", BUSY).await,
            }
        }
    }

    /// Asks before the app closes during a clone. Returns true after the clone ended and its folder is gone.
    pub async fn stop_clone(self: &Rc<Self>) -> bool {
        let text = "A clone still runs. If you close the app, it deletes the new folder.";
        if !self.ask("Stop the clone?", text, "Stop").await {
            return false;
        }
        let cancel = self.writing.borrow().clone();
        background(move || cancel.iter().for_each(Cancel::cancel)).await;
        while self.writing.borrow().is_some() {
            background(|| std::thread::sleep(Duration::from_millis(50))).await;
        }
        true
    }

    pub async fn create_repository(self: Rc<Self>) {
        let dialog = rfd::AsyncFileDialog::new().set_parent(&self.ui.window().window_handle());
        let Some(folder) = dialog.pick_folder().await else { return };
        let folder = folder.path().to_path_buf();
        let path = folder.clone();
        match background(move || repository::check(&path)).await {
            Ok(Place::Inside(root)) => {
                let text = format!(
                    "{} is inside the repository {}. That repository then does not see the files in the folder.",
                    display(&folder),
                    display(&root)
                );
                if !self.ask("Create a repository inside another one?", &text, "Create").await {
                    return;
                }
            }
            Ok(Place::Free) => {}
            // `open` also shows the reason if Git cannot open the folder.
            Ok(Place::Repository) | Err(_) => return self.open(&folder).await,
        }
        let job = |git: &Git, _: &_| repository::create(git.root());
        let Some(result) = self.run_in(Git::outside(&folder), "Create Repository", job).await else {
            return self.error("Create Repository failed", BUSY).await;
        };
        if self.report("Create Repository", Some(result)).await {
            self.open(&folder).await;
        }
    }

    pub async fn manage_remotes(self: Rc<Self>) {
        let (root, mut current) = (self.root(), 0);
        loop {
            let list = match self.read(Slot::Remotes, remotes::list).await {
                Some(Ok(list)) => list,
                Some(Err(error)) => return self.error("Git cannot list the remotes", &error.to_string()).await,
                None => return,
            };
            let window = RemotesWindow::new().unwrap();
            window.set_rows(model(list.iter().map(row).collect()));
            window.set_current(current.min(list.len() as i32 - 1));
            let reply = Reply::new();
            window.on_done({
                let reply = reply.clone();
                move |action| reply.send(action)
            });
            let size = (window.get_start_width(), window.get_start_height());
            let action = self.modal(&window, size, false, |window| window.invoke_start(), reply).await;
            // Another repository can finish its start while the list is open.
            if self.root() != root {
                return;
            }
            current = window.get_current();
            let remote = list.get(current as usize).cloned();
            match (action, remote) {
                (RemoteAction::Add, _) => self.edit_remote(None, if list.is_empty() { "origin" } else { "" }).await,
                (RemoteAction::Edit, Some(remote)) => self.edit_remote(Some(remote), "").await,
                (RemoteAction::Remove, Some(remote)) => self.remove_remote(remote.name).await,
                _ => return,
            }
            if self.root() != root {
                return;
            }
        }
    }

    /// Changes a remote, or adds one with this start name. Then this fetches from a new URL.
    async fn edit_remote(self: &Rc<Self>, old: Option<Remote>, new_name: &str) {
        let (heading, root) = (if old.is_some() { "Edit Remote" } else { "Add Remote" }, self.root());
        let first = || Remote { name: new_name.into(), url: String::new(), push_url: None };
        let Remote { mut name, mut url, .. } = old.clone().unwrap_or_else(first);
        loop {
            let window = RemoteWindow::new().unwrap();
            window.set_heading(heading.into());
            window.set_name(name.into());
            window.set_url(url.into());
            let reply = Reply::new();
            window.on_done({
                let reply = reply.clone();
                move |accepted| reply.send(accepted)
            });
            let size = (window.get_start_width(), window.get_start_height());
            let accepted = self.modal(&window, size, false, |window| window.invoke_start(), reply).await;
            if !accepted || self.root() != root {
                return;
            }
            (name, url) = (window.get_name().trim().into(), window.get_url().trim().into());
            let (old, values) = (old.clone(), (name.clone(), url.clone()));
            let is_new_url = old.as_ref().is_none_or(|old| old.url != url);
            let job = move |git: &Git, _: &_| match old {
                Some(old) => remotes::change(git, &old, &values.0, &values.1),
                None => remotes::add(git, &values.0, &values.1),
            };
            let result = self.run_write(heading, job).await;
            if result.is_none() {
                return self.error(&format!("{heading} failed"), BUSY).await;
            }
            if self.report(heading, result).await {
                if is_new_url {
                    self.write("Fetch Remote", move |git, cancel| remotes::fetch(git, &name, cancel)).await;
                }
                return;
            }
        }
    }

    async fn remove_remote(self: &Rc<Self>, name: String) {
        let (heading, root) = (format!("Remove the remote {name}?"), self.root());
        let text = "This removes the entry and its remote branches from this computer. The server does not change.\n\n\
                    Local branches that follow this remote lose this connection. Their commits stay.";
        if self.ask(&heading, text, "Remove").await && self.root() == root {
            self.write("Remove Remote", move |git, _| remotes::remove(git, &name)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_shows_no_password() {
        let url = "https://sam:secret@example.invalid/a";
        let mut remote = Remote { name: "a".into(), url: url.into(), push_url: None };
        assert_eq!(row(&remote).url, "https://sam:***@example.invalid/a");
        remote.push_url = Some(url.into());
        assert_eq!(row(&remote).url, "https://sam:***@example.invalid/a (push: https://sam:***@example.invalid/a)");
    }
}
