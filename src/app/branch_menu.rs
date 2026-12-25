//! The branch menu, and the Fetch, Pull, and Push buttons.

use super::{App, MenuItem, item, spawn};
use crate::branches::{self, Branch};
use crate::git::{Cancel, Git, GitError};
use crate::status;
use std::rc::Rc;

const DIVERGED: &str = "Your branch and the remote branch both have new commits. This version cannot merge them. \
                        Merge in a terminal, and then refresh.";

/// Pulls. If the branches diverged, the error says what to do.
fn pull(git: &Git, cancel: &Cancel) -> Result<(), GitError> {
    branches::pull(git, cancel).map_err(|error| match status::load(git) {
        Ok(status) if status.ahead > 0 && status.behind > 0 => GitError { output: DIVERGED.into(), ..error },
        _ => error,
    })
}

/// Builds the branch menu. Each branch has its position in `branches`.
fn menu_items(branches: &[Branch]) -> Vec<(MenuItem, Option<usize>)> {
    let mut items = vec![(item("New Branch...", ""), None)];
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
        ui.on_pull(self.handler(|app| app.run_remote("Pull", pull)));
        ui.on_push(self.handler(|app| app.run_remote("Push", branches::push)));
        let app = self.clone();
        ui.on_branch_menu(move |x, y| {
            let branches = app.log.borrow().branches.clone();
            let (items, positions): (Vec<_>, Vec<_>) = menu_items(&branches).into_iter().unzip();
            app.menu(x, y, items, true, move |app, i| {
                let app = app.clone();
                match positions[i].map(|i| branches[i].clone()) {
                    Some(branch) if branch.current => {}
                    Some(branch) => spawn(async move {
                        app.write("Switch", move |git, _| branches::switch(git, &branch)).await;
                    }),
                    None => spawn(app.new_branch()),
                }
            });
        });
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
            match self.run_write("New Branch", move |git, _| branches::create(git, &branch)).await {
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
        let items =
            menu_items(&[branch("dev", None, false), branch("main", None, true), branch("dev", Some("origin"), false)]);
        let rows: Vec<_> =
            items.iter().map(|(item, i)| (item.text.as_str(), item.header, item.detail.as_str(), *i)).collect();
        assert_eq!(
            rows,
            [
                ("New Branch...", false, "", None),
                ("Local", true, "", None),
                ("dev", false, "", Some(0)),
                ("main", false, "✓", Some(1)),
                ("origin", true, "", None),
                ("dev", false, "", Some(2)),
            ]
        );
    }
}
