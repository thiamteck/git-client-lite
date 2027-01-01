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
const REBASE: &str = "Rebase Current onto...";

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
        let star = if branch.favorite { 2 } else { 1 };
        items.push((MenuItem { star, ..item(&branch.name, if branch.current { "✓" } else { "" }) }, Some(i)));
    }
    items
}

/// Returns what a click on a star in the menu does.
fn star_of(branches: &[Branch], positions: &[Option<usize>]) -> impl Fn(&Rc<App>, usize, bool) + 'static {
    let names: Vec<_> = positions.iter().map(|i| i.map(|i| branches[i].full_ref())).collect();
    move |app, i, on| {
        if let Some(name) = names[i].clone() {
            spawn(app.clone().set_star(name, on));
        }
    }
}

impl App {
    pub fn connect_branches(self: &Rc<Self>) {
        let ui = &self.ui;
        ui.on_fetch(self.handler(|app| app.run_remote("Fetch", branches::fetch)));
        ui.on_pull(self.handler(|app| spawn(app.clone().pull())));
        ui.on_push(self.handler(|app| spawn(app.clone().push())));
        let app = self.clone();
        ui.on_pull_menu(move |x, y| app.pull_menu(x, y));
        let app = self.clone();
        ui.on_branch_menu(move |x, y| {
            let branches = app.log.borrow().branches.clone();
            let (items, positions): (Vec<_>, Vec<_>) = menu_items(&[NEW, MERGE, REBASE], &branches).into_iter().unzip();
            let star = star_of(&branches, &positions);
            app.menu_with_stars(x, y, items, star, move |app, i| {
                let app = app.clone();
                match positions[i].map(|i| branches[i].clone()) {
                    Some(branch) if branch.current => {}
                    Some(branch) => spawn(async move {
                        app.write("Switch", move |git, _| branches::switch(git, &branch)).await;
                    }),
                    None if i == 0 => spawn(app.new_branch(None, "the current commit".into())),
                    None => {
                        let current = app.ui.get_branch_name();
                        if i == 1 {
                            app.other_branches(x, y, format!("Merge into {current}"), |app, branch| {
                                spawn(app.merge(branch))
                            });
                        } else {
                            app.other_branches(x, y, format!("Rebase {current} onto"), |app, branch| {
                                spawn(app.rebase_onto(branch))
                            });
                        }
                    }
                }
            });
        });
    }

    /// Shows all other branches below a title, and runs a command for the selected one.
    fn other_branches(self: &Rc<Self>, x: f32, y: f32, title: String, run: impl Fn(Rc<App>, Branch) + 'static) {
        let mut branches = self.log.borrow().branches.clone();
        branches.retain(|branch| !branch.current);
        let (mut items, positions): (Vec<_>, Vec<_>) = menu_items(&[&title], &branches).into_iter().unzip();
        items[0].header = true;
        let star = star_of(&branches, &positions);
        self.menu_with_stars(x, y, items, star, move |app, i| {
            let Some(branch) = positions[i].map(|i| branches[i].clone()) else { return };
            run(app.clone(), branch);
        });
    }

    async fn merge(self: Rc<Self>, branch: Branch) {
        let Some(git) = self.git.borrow().clone() else { return };
        let (root, name) = (self.root(), branch.clone());
        let merged = background(move || branches::is_merged(&git, &name)).await;
        if self.root() != root {
            return;
        }
        if merged {
            let text = format!("{} already contains all commits of {}.", self.ui.get_branch_name(), branch.label());
            return self.error("Nothing to merge", &text).await;
        }
        self.write("Merge", move |git, _| branches::merge(git, &branch)).await;
    }

    async fn pull(self: Rc<Self>) {
        match self.run_write("Pull", pull).await {
            Some(Err(error)) if error.output == DIVERGED => {
                self.combine("Merge or rebase?", DIVERGED, "@{upstream}".into(), None).await;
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
            favorite: false,
            worktree: None,
        };
        let branches = [branch("dev", None, false), branch("main", None, true), branch("dev", Some("origin"), false)];
        let items = menu_items(&[NEW, MERGE, REBASE], &branches);
        let rows: Vec<_> =
            items.iter().map(|(item, i)| (item.text.as_str(), item.header, item.detail.as_str(), *i)).collect();
        assert_eq!(
            rows,
            [
                ("New Branch...", false, "", None),
                ("Merge into Current...", false, "", None),
                ("Rebase Current onto...", false, "", None),
                ("Local", true, "", None),
                ("dev", false, "", Some(0)),
                ("main", false, "✓", Some(1)),
                ("origin", true, "", None),
                ("dev", false, "", Some(2)),
            ]
        );
    }
}
