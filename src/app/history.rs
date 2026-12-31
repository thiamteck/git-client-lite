//! The questions before a change of the history, a reset, and a comparison.

use super::{App, MessageWindow, Reply, ResetWindow, Slot};
use crate::history::{self, Selection};
use crate::log::{self, Commit};
use crate::reset::{self, Check, Mode};
use std::rc::Rc;

/// The number of commits that a dialog lists.
const SHOWN: usize = 10;

fn commits(count: usize) -> String {
    if count == 1 { "1 commit".into() } else { format!("{count} commits") }
}

/// Warns about commits that other people can have. Without such commits, this returns an empty text.
fn pushed_warning(pushed: usize) -> String {
    match pushed {
        0 => String::new(),
        1 => "This replaces 1 commit that is already on a remote branch. You then need a force push.".into(),
        _ => format!("This replaces {pushed} commits that are already on a remote branch. You then need a force push."),
    }
}

fn drop_text(selection: &Selection) -> String {
    let mut lines: Vec<String> = selection.subjects.iter().take(SHOWN).cloned().collect();
    if selection.subjects.len() > SHOWN {
        lines.push(format!("and {} more", selection.subjects.len() - SHOWN));
    }
    let warning = pushed_warning(selection.pushed);
    let end = if warning.is_empty() { warning } else { format!("\n\n{warning}") };
    format!("{}\n\nThis removes the commits and their changes from the branch.{end}", lines.join("\n"))
}

fn reset_text(check: &Check, branch: &str, commit: &Commit) -> String {
    let mut text = format!("{branch} moves to {} {}.", &commit.hash[..8], commit.subject);
    if !check.inside {
        text += "\nThis commit is not on the current branch, so the branch gets other commits.";
    }
    if check.leaving > 0 {
        let verb = if check.leaving == 1 { "leaves" } else { "leave" };
        text += &format!("\n{} {verb} the branch.", commits(check.leaving));
    }
    if check.lost > 0 {
        let them = if check.lost == 1 { "it" } else { "them" };
        text += &format!("\nYou lose {}, because no other branch or tag has {them}.", commits(check.lost));
    }
    text
}

impl App {
    /// Finds out if the app can change these commits. If not, it shows the reason.
    async fn check_commits(self: &Rc<Self>, title: &str, commits: &[Commit]) -> Option<Selection> {
        let (root, hashes) = (self.root(), commits.iter().map(|commit| commit.hash.clone()).collect::<Vec<_>>());
        match self.read(Slot::Message, move |git| history::check(git, &hashes)).await {
            Some(Ok(selection)) if self.root() == root => Some(selection),
            Some(Err(error)) => {
                self.error(&format!("{title} is not possible"), &error.output).await;
                None
            }
            _ => None,
        }
    }

    /// Edits the message of one commit, or squashes several commits.
    pub async fn edit_commits(self: Rc<Self>, commits: Vec<Commit>) {
        let squash = commits.len() > 1;
        let (title, action) = if squash { ("Squash Commits", "Squash") } else { ("Edit Commit Message", "Save") };
        let root = self.root();
        let Some(selection) = self.check_commits(title, &commits).await else { return };
        let window = MessageWindow::new().unwrap();
        window.set_heading(title.into());
        window.set_warning(pushed_warning(selection.pushed).into());
        window.set_action(action.into());
        window.set_value(selection.message.as_str().into());
        let reply = Reply::new();
        window.on_done({
            let reply = reply.clone();
            move |accepted| reply.send(accepted)
        });
        let size = (window.get_start_width(), window.get_start_height());
        let accepted = self.modal(&window, size, false, |window| window.invoke_start(), reply).await;
        let message = window.get_value().to_string();
        if accepted && self.root() == root && (squash || message != selection.message) {
            self.stop_amend();
            self.run_rebase(title, move |git| history::replace(git, &selection, &message)).await;
        }
    }

    pub async fn drop_commits(self: Rc<Self>, commits: Vec<Commit>) {
        let title = if commits.len() > 1 { "Drop Commits" } else { "Drop Commit" };
        let root = self.root();
        let Some(selection) = self.check_commits(title, &commits).await else { return };
        let heading = if commits.len() > 1 { "Drop these commits?" } else { "Drop this commit?" };
        if self.ask(heading, &drop_text(&selection), "Drop").await && self.root() == root {
            self.stop_amend();
            self.run_rebase(title, move |git| history::drop(git, &selection)).await;
        }
    }

    pub async fn reset_to(self: Rc<Self>, commit: Commit) {
        let (root, hash) = (self.root(), commit.hash.clone());
        let check = match self.read(Slot::Message, move |git| reset::check(git, &hash)).await {
            Some(Ok(check)) => check,
            Some(Err(error)) => return self.error("Reset is not possible", &error.output).await,
            None => return,
        };
        if self.root() != root {
            return;
        }
        let window = ResetWindow::new().unwrap();
        window.set_text(reset_text(&check, &self.ui.get_branch_name(), &commit).into());
        let reply = Reply::new();
        window.on_done({
            let reply = reply.clone();
            move |accepted| reply.send(accepted)
        });
        let size = (window.get_start_width(), window.get_start_height());
        if self.modal(&window, size, false, |window| window.invoke_start(), reply).await && self.root() == root {
            let mode = [Mode::Mixed, Mode::Keep, Mode::Hard][window.get_choice() as usize];
            self.stop_amend();
            self.write("Reset", move |git, _| reset::run(git, &check, mode)).await;
        }
    }

    /// Shows the different files of two states in the details. Each state has a name and a revision.
    pub async fn compare(self: Rc<Self>, left: (String, String), right: (String, String)) {
        let job = move |git: &_| log::compare(git, (&left.0, &left.1), (&right.0, &right.1));
        match self.read(Slot::Details, job).await {
            Some(Ok(details)) => {
                self.ui.set_log_open(true);
                self.show_details(Some(details));
            }
            Some(Err(error)) => self.error("Compare failed", &error.to_string()).await,
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warns_about_pushed_commits() {
        assert_eq!(pushed_warning(0), "");
        assert!(pushed_warning(1).contains("1 commit that is"));
        assert!(pushed_warning(3).contains("3 commits that are"));
    }
}
