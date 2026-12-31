//! The push window, and the questions of a pull and a push.

use super::log_panel::file_rows;
use super::view::View;
use super::{App, PushChoice, PushRow, PushWindow, Reply, Slot, model, set_rows, spawn};
use crate::files::Row;
use crate::log::{self, Details, PAGE};
use crate::push::{self, Outgoing};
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
        false => "Pull first, or replace them with a force push.",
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

impl App {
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
        self.write("Push", move |git, cancel| push::push(git, &outgoing, force, cancel)).await;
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
        let force = format!("origin/f {has}, or replace them with a force push.");
        assert_eq!(text(outgoing(1, 1, "f")), (force, true));
        assert_eq!(text(outgoing(1, 1, "main")), (format!("origin/main {has}."), true));
    }

    #[test]
    fn a_force_push_names_what_it_removes() {
        let text = removed_text(&outgoing(1, 12, "f"));
        assert!(text.starts_with("This removes 12 commits from origin/f:\n\n00000000  change 0 (Ann)\n"));
        assert!(text.ends_with("change 9 (Ann)\nand 2 more"));
    }
}
