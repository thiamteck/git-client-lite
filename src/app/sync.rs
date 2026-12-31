//! The push window, the rebase, and the question of how to combine two branches.

use super::log_panel::file_rows;
use super::view::View;
use super::{App, PushChoice, PushRow, PushWindow, Reply, Slot, dialog_window, model, set_rows, spawn};
use crate::branches::{self, Branch};
use crate::files::Row;
use crate::git::{Cancel, Git, GitError};
use crate::log::{self, Details, PAGE};
use crate::push::{self, Outgoing};
use crate::rebase::{self, Check, Outcome};
use crate::status;
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

/// The selected commit in the push window.
#[derive(Default)]
struct Selected {
    commit: Option<(String, Details)>,
    rows: Vec<Row>,
    closed: HashSet<String>,
}

fn count(commits: usize) -> String {
    match commits {
        1 => "1 commit".into(),
        PAGE => format!("{PAGE} or more commits"),
        _ => format!("{commits} commits"),
    }
}

/// The line below the commits. The second value is true for a warning.
fn note(outgoing: &Outgoing) -> (String, bool) {
    if outgoing.removed.is_empty() {
        let text = match (outgoing.commits.len(), &outgoing.known) {
            (0, Some(_)) => "There is nothing to push.".into(),
            (0, None) => "This creates the branch without new commits.".into(),
            (commits, _) => format!("This sends {}.", count(commits)),
        };
        return (text, false);
    }
    let advice = match outgoing.is_protected() {
        true => "Pull first.",
        false => "Pull first, or use a force push.",
    };
    let removed = count(outgoing.removed.len());
    (format!("{} has {removed} that your branch does not have. {advice}", outgoing.target_label()), true)
}

/// Lists the commits that a force push removes.
fn removed_text(outgoing: &Outgoing) -> String {
    const SHOWN: usize = 10;
    let removed = &outgoing.removed;
    let mut text = format!("This removes {} from {}:\n", count(removed.len()), outgoing.target_label());
    for commit in removed.iter().take(SHOWN) {
        text += &format!("\n{}  {} ({})", &commit.hash[..8], commit.subject, commit.author);
    }
    if removed.len() > SHOWN {
        text += &format!("\nand {} more", removed.len() - SHOWN);
    }
    text
}

/// Tells what a rebase does to other people or to the history. Without a problem, this returns nothing.
fn rebase_warning(check: &Check) -> Option<String> {
    let mut text = vec![];
    if check.pushed > 0 {
        let commits = if check.pushed == 1 { "1 commit is".into() } else { format!("{} commits are", check.pushed) };
        text.push(format!(
            "{commits} already on a remote branch. The rebase replaces them, so a normal push fails after it. \
             Other people can have these commits."
        ));
    }
    if check.merges > 0 {
        let commits =
            if check.merges == 1 { "1 merge commit".into() } else { format!("{} merge commits", check.merges) };
        text.push(format!("The rebase removes {commits}. You solve old conflicts again."));
    }
    (!text.is_empty()).then(|| text.join("\n\n"))
}

impl App {
    pub fn connect_rebase(self: &Rc<Self>) {
        self.ui.on_continue_rebase(self.handler(|app| {
            let app = app.clone();
            spawn(async move {
                app.run_rebase("Continue", rebase::resume).await;
            });
        }));
        self.ui.on_skip_commit(self.handler(|app| spawn(app.clone().skip_commit())));
    }

    async fn skip_commit(self: Rc<Self>) {
        let Some(rebase) = self.commit.borrow().status.rebase.clone() else { return };
        let root = self.root();
        let text = format!(
            "{}\n\nAfter the rebase, your branch does not have this commit. This also discards your changes in its files.",
            rebase.subject
        );
        if self.ask("Skip this commit?", &text, "Skip Commit").await && self.root() == root {
            self.run_rebase("Skip Commit", move |git| rebase::skip(git, &rebase)).await;
        }
    }

    /// Runs a step of a rebase, and explains its result. Returns true if the rebase is complete, and all open
    /// changes are back.
    pub async fn run_rebase(
        self: &Rc<Self>,
        title: &str,
        job: impl FnOnce(&Git) -> Result<Outcome, GitError> + Send + 'static,
    ) -> bool {
        match self.run_write(title, move |git, _| job(git)).await {
            Some(Ok(Outcome::Done)) => true,
            Some(Ok(Outcome::Stopped)) => {
                self.ui.set_tab(0);
                false
            }
            Some(Ok(Outcome::Stashed)) => {
                let text = "Git could not restore all changes that you did not commit. The Stash tab has a copy of \
                            them. If the Commit tab shows conflicts, solve them there. \
                            \"Theirs\" is then your open change.";
                self.error("Some open changes do not fit", text).await;
                false
            }
            Some(Err(error)) => self.report(title, Some(Err(error))).await,
            None => false,
        }
    }

    pub async fn rebase_onto(self: Rc<Self>, branch: Branch) {
        let root = self.root();
        let name = branch.full_ref();
        let job = move |git: &Git| Ok::<_, GitError>((branches::place(git)?, rebase::check(git, &name)?));
        let (place, check) = match self.read(Slot::Message, job).await {
            Some(Ok(result)) => result,
            Some(Err(error)) => return self.error("Rebase failed", &error.to_string()).await,
            None => return,
        };
        if self.root() != root {
            return;
        }
        if check.up_to_date {
            let text = format!("{} already contains all commits of {}.", self.ui.get_branch_name(), branch.label());
            return self.error("Nothing to rebase", &text).await;
        }
        self.rebase(place, check, branch.full_ref()).await;
    }

    /// Asks if the rebase has a problem, and then starts it. Returns true if it is complete.
    async fn rebase(self: &Rc<Self>, place: (String, String), check: Check, onto: String) -> bool {
        let root = self.root();
        if let Some(warning) = rebase_warning(&check)
            && (!self.ask("Rebase these commits?", &warning, "Rebase Anyway").await || self.root() != root)
        {
            return false;
        }
        let job = move |git: &Git| {
            branches::check_place(git, &place)?;
            rebase::start(git, &onto)
        };
        self.run_rebase("Rebase", job).await
    }

    /// Asks how to combine the current branch with a remote branch, and does it. Returns the new last commit if this is
    /// complete. With `head`, the current commit must be this one.
    pub async fn combine(
        self: &Rc<Self>,
        heading: &str,
        text: &str,
        remote: String,
        head: Option<&str>,
    ) -> Option<String> {
        #[derive(Clone, Copy)]
        enum Way {
            Merge,
            Rebase,
        }
        let root = self.root();
        let Some(Ok(place)) = self.read(Slot::Message, branches::place).await else { return None };
        if self.root() != root || head.is_some_and(|head| head != place.1) {
            self.error("The update stopped", branches::CHANGED).await;
            return None;
        }
        let window = dialog_window(heading, text, "Merge");
        window.set_other("Rebase".into());
        let reply = Reply::new();
        window.on_done({
            let reply = reply.clone();
            move |accepted| reply.send(accepted.then_some(Way::Merge))
        });
        window.on_other_done({
            let reply = reply.clone();
            move || reply.send(Some(Way::Rebase))
        });
        let size = (window.get_start_width(), window.get_start_height());
        let way = self.modal(&window, size, false, |window| window.invoke_start(), reply).await;
        if self.root() != root {
            return None;
        }
        let done = match way {
            None => false,
            Some(Way::Merge) => {
                let job = move |git: &Git, _: &_| {
                    branches::check_place(git, &place)?;
                    branches::merge_remote(git, &remote)
                };
                self.write("Merge", job).await
            }
            Some(Way::Rebase) => {
                let name = remote.clone();
                match self.read(Slot::Message, move |git| rebase::check(git, &name)).await {
                    Some(Ok(check)) if self.root() == root => self.rebase(place, check, remote).await,
                    Some(Err(error)) => self.report("Rebase", Some(Err(error))).await,
                    _ => false,
                }
            }
        };
        // A merge with conflicts is no error, but it is not complete.
        if !done || self.root() != root {
            return None;
        }
        let head = |git: &Git| {
            let is_open = status::load(git).ok()?.is_open();
            branches::place(git).ok().filter(|_| !is_open).map(|(_, head)| head)
        };
        self.read(Slot::Message, head).await.flatten()
    }

    /// Gets the new commits after the remote refused a push, combines them, and pushes again.
    async fn update_and_push(self: &Rc<Self>, old: Outgoing) {
        let (root, remote) = (self.root(), old.remote.clone());
        let (tracking, label) = (old.tracking(), old.target_label());
        let fetch = move |git: &Git, cancel: &Cancel| {
            branches::run_remote(git, &["fetch", &remote], cancel)?;
            git.run(&["rev-parse", "--verify", "--quiet", &tracking]).map(drop).map_err(|error| {
                let output = format!(
                    "{label} has new commits, but this repository does not fetch that branch. \
                     Change the fetch rule of the remote."
                );
                GitError { output, ..error }
            })
        };
        if !self.write("Fetch", fetch).await || self.root() != root {
            return;
        }
        let text = format!("{} has new commits, so the push did not work.", old.target_label());
        let heading = "Merge or rebase, and push again?";
        let head = self.combine(heading, &text, old.tracking(), Some(&old.head)).await;
        if let Some(head) = head.filter(|_| self.root() == root) {
            self.write("Push", move |git, cancel| push::push_again(git, &old, &head, cancel)).await;
        }
    }

    /// Shows the commits, and then pushes them.
    pub async fn push(self: Rc<Self>) {
        let root = self.root();
        let outgoing = match self.read(Slot::Push, push::outgoing).await {
            Some(Ok(outgoing)) => outgoing,
            Some(Err(error)) => return self.error("Push failed", &error.output).await,
            None => return,
        };
        if self.root() != root {
            return;
        }
        let force = loop {
            match self.push_window(&outgoing).await {
                PushChoice::Cancel => return,
                PushChoice::Push => break false,
                PushChoice::Force => {
                    let heading = format!("Force push to {}?", outgoing.target_label());
                    if self.ask(&heading, &removed_text(&outgoing), "Force Push").await {
                        break true;
                    }
                }
            }
        };
        let sent = outgoing.clone();
        match self.run_write("Push", move |git, cancel| push::push(git, &sent, force, cancel)).await {
            Some(Err(error)) if !force && push::is_rejected(&error) => self.update_and_push(outgoing).await,
            result => {
                self.report("Push", result).await;
            }
        }
    }

    async fn push_window(self: &Rc<Self>, outgoing: &Outgoing) -> PushChoice {
        let window = PushWindow::new().unwrap();
        let (note, warning) = note(outgoing);
        window.set_target(outgoing.label().into());
        window.set_note(note.into());
        window.set_warning(warning);
        window.set_can_push(!outgoing.commits.is_empty() || outgoing.known.is_none());
        window.set_can_force(!outgoing.removed.is_empty() && !outgoing.is_protected());
        let row = |commit: &log::Commit| PushRow {
            subject: commit.subject.as_str().into(),
            author: commit.author.as_str().into(),
            date: commit.date.as_str().into(),
        };
        window.set_commits(model(outgoing.commits.iter().map(row).collect()));
        window.set_files(model(vec![]));
        let selected = Rc::new(RefCell::new(Selected::default()));
        let show_files = {
            let (app, window, selected) = (self.clone(), window.as_weak(), selected.clone());
            Rc::new(move || {
                let (Some(window), mut selected) = (window.upgrade(), selected.borrow_mut()) else { return };
                let changes = selected.commit.as_ref().map_or(&[][..], |(_, details)| &details.changes);
                let (rows, shown) = file_rows(changes, app.ui.get_folder_tree(), &selected.closed);
                set_rows(&window.get_files(), shown);
                selected.rows = rows;
            })
        };

        let hashes: Vec<String> = outgoing.commits.iter().map(|commit| commit.hash.clone()).collect();
        let settle = Timer::default();
        window.on_select({
            let (app, window, selected, show_files) =
                (self.clone(), window.as_weak(), selected.clone(), show_files.clone());
            move |row| {
                let hash = hashes[row as usize].clone();
                let (app, window, selected, show_files) =
                    (app.clone(), window.clone(), selected.clone(), show_files.clone());
                // With a held arrow key, load only the commit where the selection stops.
                settle.start(TimerMode::SingleShot, Duration::from_millis(100), move || {
                    let (app, window, selected, show_files, hash) =
                        (app.clone(), window.clone(), selected.clone(), show_files.clone(), hash.clone());
                    spawn(async move {
                        let commit = hash.clone();
                        let details = app.read(Slot::Push, move |git| log::details(git, &commit)).await;
                        let (Some(details), Some(window)) = (details, window.upgrade()) else { return };
                        let commit = details.ok().map(|details| (hash, details));
                        *selected.borrow_mut() = Selected { commit, ..Selected::default() };
                        window.set_current_file(-1);
                        show_files();
                    });
                });
            }
        });
        window.on_fold_file({
            let (selected, show_files) = (selected.clone(), show_files.clone());
            move |row, open| {
                {
                    let mut selected = selected.borrow_mut();
                    let row = selected.rows.get(row as usize).filter(|row| row.folder).cloned();
                    let Some(row) = row else { return };
                    if open {
                        selected.closed.remove(&row.path)
                    } else {
                        selected.closed.insert(row.path)
                    };
                }
                show_files();
            }
        });
        window.on_select_file({
            let app = self.clone();
            move |row| {
                let view = {
                    let selected = selected.borrow();
                    let row = selected.rows.get(row as usize).filter(|row| !row.folder);
                    let (Some(row), Some((hash, details))) = (row, &selected.commit) else { return };
                    let change = details.changes.iter().find(|change| change.path == row.path);
                    let Some(change) = change.cloned() else { return };
                    View::Commit { hash: hash.clone(), parent: details.parent.clone(), change }
                };
                app.open_view(view, false);
            }
        });

        let reply = Reply::new();
        window.on_done({
            let reply = reply.clone();
            move |choice| reply.send(choice)
        });
        let size = (window.get_start_width(), window.get_start_height());
        self.modal(&window, size, true, |window| window.invoke_start(), reply).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::Commit;

    fn commits(count: usize) -> Vec<Commit> {
        let commit = |i| Commit {
            hash: format!("{i:040}"),
            parents: vec![],
            author: "Ann".into(),
            date: String::new(),
            subject: format!("change {i}"),
            labels: vec![],
        };
        (0..count).map(commit).collect()
    }

    fn outgoing(new: usize, removed: usize, branch: &str) -> Outgoing {
        Outgoing {
            branch: branch.into(),
            head: String::new(),
            remote: "origin".into(),
            target: format!("refs/heads/{branch}"),
            known: Some(String::new()),
            first: false,
            commits: commits(new),
            removed: commits(removed),
        }
    }

    #[test]
    fn note_of_each_push() {
        let text = |outgoing: Outgoing| note(&outgoing);
        assert_eq!(text(outgoing(2, 0, "f")), ("This sends 2 commits.".into(), false));
        assert_eq!(text(outgoing(0, 0, "f")), ("There is nothing to push.".into(), false));
        let new = Outgoing { known: None, ..outgoing(0, 0, "f") };
        assert_eq!(text(new), ("This creates the branch without new commits.".into(), false));
        let has = "has 1 commit that your branch does not have. Pull first";
        let force = format!("origin/f {has}, or use a force push.");
        assert_eq!(text(outgoing(1, 1, "f")), (force, true));
        assert_eq!(text(outgoing(1, 1, "main")), (format!("origin/main {has}."), true));
    }

    #[test]
    fn warns_before_a_rebase() {
        let check = |pushed, merges| rebase_warning(&Check { commits: 9, pushed, merges, up_to_date: false });
        assert_eq!(check(0, 0), None);
        assert!(check(1, 0).unwrap().starts_with("1 commit is already on a remote branch."));
        assert_eq!(check(0, 2).unwrap(), "The rebase removes 2 merge commits. You solve old conflicts again.");
        assert!(check(2, 1).unwrap().contains("commits.\n\nThe rebase removes 1 merge commit."));
    }

    #[test]
    fn a_force_push_names_what_it_removes() {
        let text = removed_text(&outgoing(1, 12, "f"));
        assert!(text.starts_with("This removes 12 commits from origin/f:\n\n00000000  change 0 (Ann)\n"));
        assert!(text.ends_with("change 9 (Ann)\nand 2 more"));
    }
}
