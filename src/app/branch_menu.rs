//! The branch menu, and the Fetch, Pull, and Push buttons.

use super::{App, MenuItem, background, item, spawn};
use crate::branches::{self, Branch};
use crate::git::{Cancel, Git, GitError};
use crate::status;
use std::rc::Rc;

/// The output of a pull that needs a merge. The app then asks the user.
const DIVERGED: &str = "Your branch and the remote branch both have new commits.";
const NEW: &str = "New Branch...";
const MERGE: &str = "Merge into Current...";

fn pull(git: &Git, cancel: &Cancel) -> Result<(), GitError> {
    branches::pull(git, cancel).map_err(|error| match status::load(git) {
        // The fetch comes first. If it failed, its error is the important one.
        Ok(status) if status.ahead > 0 && status.behind > 0 && error.command.starts_with("git merge") => {
            GitError { output: DIVERGED.into(), ..error }
        }
        _ => error,
    })
}

/// Builds a branch menu that starts with these commands. Each branch has its position in `branches`.
fn menu_items(commands: &[&str], branches: &[Branch]) -> Vec<(MenuItem, Option<usize>)> {
    let mut items: Vec<_> = commands.iter().map(|command| (item(command, ""), None)).collect();
    let mut group = None;
    for (i, branch) in branches.iter().enumerate() {
        if group != Some(&branch.remote) {
            let name = branch.remote.as_deref().unwrap_or("Local");
            items.push((MenuItem { header: true, ..item(name, "") }, None));
            group = Some(&branch.remote);
        }
        items.push((item(&branch.name, if branch.current { "✓" } else { "" }), Some(i)));
    }
    items
}

impl App {
    pub fn connect_branches(self: &Rc<Self>) {
        let ui = &self.ui;
        ui.on_fetch(self.handler(|app| app.run_remote("Fetch", branches::fetch)));
        ui.on_pull(self.handler(|app| spawn(app.clone().pull())));
        ui.on_push(self.handler(|app| app.run_remote("Push", branches::push)));
        let app = self.clone();
        ui.on_branch_menu(move |x, y| {
            let branches = app.log.borrow().branches.clone();
            let (items, positions): (Vec<_>, Vec<_>) = menu_items(&[NEW, MERGE], &branches).into_iter().unzip();
            app.menu(x, y, items, true, move |app, i| {
                let app = app.clone();
                match positions[i].map(|i| branches[i].clone()) {
                    Some(branch) if branch.current => {}
                    Some(branch) => spawn(async move {
                        app.write("Switch", move |git, _| branches::switch(git, &branch)).await;
                    }),
                    None if i == 0 => spawn(app.new_branch()),
                    None => app.merge_menu(x, y),
                }
            });
        });
    }

    /// Shows all other branches. A click merges one into the current branch.
    fn merge_menu(self: &Rc<Self>, x: f32, y: f32) {
        let mut branches = self.log.borrow().branches.clone();
        branches.retain(|branch| !branch.current);
        let title = format!("Merge into {}", self.ui.get_branch_name());
        let (mut items, positions): (Vec<_>, Vec<_>) = menu_items(&[&title], &branches).into_iter().unzip();
        items[0].header = true;
        self.menu(x, y, items, true, move |app, i| {
            let Some(branch) = positions[i].map(|i| branches[i].clone()) else { return };
            let app = app.clone();
            spawn(async move {
                let Some(git) = app.git.borrow().clone() else { return };
                let (root, name) = (app.root(), branch.clone());
                let merged = background(move || branches::is_merged(&git, &name)).await;
                if app.root() != root {
                    return;
                }
                if merged {
                    let name = branch.remote.iter().chain([&branch.name]).cloned().collect::<Vec<_>>().join("/");
                    let text = format!("{} already contains all commits of {name}.", app.ui.get_branch_name());
                    return app.error("Nothing to merge", &text).await;
                }
                app.write("Merge", move |git, _| branches::merge(git, &branch)).await;
            });
        });
    }

    async fn pull(self: Rc<Self>) {
        let root = self.root();
        match self.run_write("Pull", pull).await {
            Some(Err(error)) if error.output == DIVERGED => {
                if self.ask("Merge the remote branch?", DIVERGED, "Merge").await && self.root() == root {
                    self.write("Merge", |git, _| branches::merge_upstream(git)).await;
                }
            }
            result => {
                self.report("Pull", result).await;
            }
        }
    }

    fn run_remote(
        self: &Rc<Self>,
        title: &'static str,
        job: impl FnOnce(&Git, &Cancel) -> Result<(), GitError> + Send + 'static,
    ) {
        let app = self.clone();
        spawn(async move {
            app.write(title, job).await;
        });
    }

    async fn new_branch(self: Rc<Self>) {
        let root = self.root();
        let (mut name, mut error) = (String::new(), String::new());
        while let Some(input) =
            self.dialog("New Branch", "The branch starts at the current commit.", "Create", Some((&name, &error))).await
        {
            if self.root() != root {
                return;
            }
            name = input.trim().to_string();
            let branch = name.clone();
            match self.run_write("New Branch", move |git, _| branches::create(git, &branch, None)).await {
                Some(Err(failure)) => error = failure.output,
                _ => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_the_branches() {
        let branch = |name: &str, remote: Option<&str>, current| Branch {
            name: name.into(),
            remote: remote.map(String::from),
            current,
        };
        let branches = [branch("dev", None, false), branch("main", None, true), branch("dev", Some("origin"), false)];
        let items = menu_items(&[NEW, MERGE], &branches);
        let rows: Vec<_> =
            items.iter().map(|(item, i)| (item.text.as_str(), item.header, item.detail.as_str(), *i)).collect();
        assert_eq!(
            rows,
            [
                ("New Branch...", false, "", None),
                ("Merge into Current...", false, "", None),
                ("Local", true, "", None),
                ("dev", false, "", Some(0)),
                ("main", false, "✓", Some(1)),
                ("origin", true, "", None),
                ("dev", false, "", Some(2)),
            ]
        );
    }
}
