//! The menus of a branch, a tag, and a commit, and their dialogs.

use super::log_panel::Target;
use super::{App, MenuItem, Slot, item, spawn};
use crate::branches;
use crate::git::{Git, GitError};
use crate::log::Commit;
use crate::tags;
use std::rc::Rc;

const SWITCH: &str = "Switch";
const NEW_BRANCH: &str = "New Branch...";
const NEW_TAG: &str = "New Tag...";
const RENAME: &str = "Rename...";
const DELETE: &str = "Delete...";
const PUSH_TAG: &str = "Push Tag...";
const DELETE_TAG: &str = "Delete Tag...";

impl App {
    /// Shows the menu of a row in the branch list. The first line names the branch or the tag.
    pub fn ref_menu(self: &Rc<Self>, target: Target, x: f32, y: f32) {
        let (name, commands) = match &target {
            Target::All => return,
            Target::Branch(branch) => {
                let other = !branch.current;
                let mut commands = vec![(SWITCH, other), (NEW_BRANCH, true)];
                if branch.remote.is_none() {
                    commands.extend([(RENAME, true), (DELETE, other)]);
                }
                (branch.label(), commands)
            }
            Target::Tag(name) => (name.clone(), vec![(NEW_BRANCH, true), (PUSH_TAG, true), (DELETE_TAG, true)]),
        };
        let idle = self.writing.borrow().is_none();
        let mut items = vec![MenuItem { header: true, ..item(&name, "") }];
        items.extend(commands.iter().map(|(text, on)| MenuItem { enabled: *on && idle, ..item(text, "") }));
        self.menu(x, y, items, false, move |app, i| {
            let (app, name) = (app.clone(), name.clone());
            let command = commands[i - 1].0;
            match (target.clone(), command) {
                (Target::Branch(branch), SWITCH) => spawn(async move {
                    app.write("Switch", move |git, _| branches::switch(git, &branch)).await;
                }),
                (Target::Branch(branch), RENAME) => spawn(app.rename_branch(branch.name)),
                (Target::Branch(branch), DELETE) => spawn(app.delete_branch(branch.name)),
                (Target::Tag(tag), PUSH_TAG) => spawn(app.push_tag(tag)),
                (Target::Tag(tag), DELETE_TAG) => spawn(app.delete_tag(tag)),
                (target, _) => spawn(app.new_branch(target.start(), name)),
            }
        });
    }

    pub fn commit_menu(self: &Rc<Self>, commit: Commit, x: f32, y: f32) {
        let commands = [NEW_BRANCH, NEW_TAG];
        let idle = self.writing.borrow().is_none();
        let items = commands.map(|text| MenuItem { enabled: idle, ..item(text, "") });
        self.menu(x, y, items.into(), false, move |app, i| {
            let (app, commit) = (app.clone(), commit.clone());
            match commands[i] {
                NEW_BRANCH => spawn(app.new_branch(Some(commit.hash.clone()), commit.hash[..8].into())),
                _ => spawn(app.new_tag(commit)),
            }
        });
    }

    /// Asks for a name until the command succeeds. Returns the name, or nothing if the user cancels.
    async fn ask_name(
        self: &Rc<Self>,
        (heading, text, action): (&str, &str, &str),
        mut name: String,
        job: impl Fn(&Git, &str) -> Result<(), GitError> + Clone + Send + 'static,
    ) -> Option<String> {
        let (root, mut error) = (self.root(), String::new());
        while let Some(input) = self.dialog(heading, text, action, Some((&name, &error))).await {
            if self.root() != root {
                return None;
            }
            name = input.trim().to_string();
            let (job, sent) = (job.clone(), name.clone());
            match self.run_write(heading, move |git, _| job(git, &sent)).await? {
                Err(failure) => error = failure.output,
                Ok(()) => return Some(name),
            }
        }
        None
    }

    /// Creates a branch and switches to it. Without a start, it starts at the current commit.
    pub async fn new_branch(self: Rc<Self>, start: Option<String>, start_name: String) {
        let text = format!("The branch starts at {start_name}.");
        let job = move |git: &Git, name: &str| branches::create(git, name, start.as_deref());
        self.ask_name(("New Branch", &text, "Create"), String::new(), job).await;
    }

    async fn new_tag(self: Rc<Self>, commit: Commit) {
        let text = format!("The tag marks {} {}.", &commit.hash[..8], commit.subject);
        let job = move |git: &Git, name: &str| tags::create(git, name, &commit.hash);
        self.ask_name(("New Tag", &text, "Create"), String::new(), job).await;
    }

    async fn rename_branch(self: Rc<Self>, old: String) {
        let (root, branch) = (self.root(), old.clone());
        let Some(remote) = self.read(Slot::Message, move |git| branches::remote_of(git, &branch)).await else { return };
        if self.root() != root {
            return;
        }
        let mut text = "This changes only your local branch.".to_string();
        if let Some(remote) = remote {
            text += &format!(" The next push creates the new name on {remote}.");
        }
        let branch = old.clone();
        let job = move |git: &Git, name: &str| branches::rename(git, &branch, name);
        if let Some(new) = self.ask_name(("Rename Branch", &text, "Rename"), old.clone(), job).await {
            self.follow_rename(&old, &new);
        }
    }

    async fn delete_branch(self: Rc<Self>, name: String) {
        let (root, branch) = (self.root(), name.clone());
        let count = match self.read(Slot::Message, move |git| branches::unmerged(git, &branch)).await {
            Some(Ok(count)) => count,
            Some(Err(error)) => return self.error("Delete failed", &error.to_string()).await,
            None => return,
        };
        let commits = if count == 1 { "1 commit is".into() } else { format!("{count} commits are") };
        let text = format!(
            "{commits} not in {}. If no other branch or tag has them, you lose them.",
            self.ui.get_branch_name()
        );
        if count > 0 && !self.ask(&format!("Delete {name}?"), &text, "Delete Anyway").await || self.root() != root {
            return;
        }
        self.write("Delete", move |git, _| branches::delete(git, &name)).await;
    }

    async fn push_tag(self: Rc<Self>, name: String) {
        let root = self.root();
        let remote = match self.read(Slot::Message, branches::push_remote).await {
            Some(Ok(remote)) => remote,
            Some(Err(error)) => return self.error("Push Tag failed", &error.output).await,
            None => return,
        };
        let text = format!("This sends the tag to {remote}. Other people can see it, and it can start a release.");
        if self.ask(&format!("Push the tag {name}?"), &text, "Push").await && self.root() == root {
            self.write("Push Tag", move |git, cancel| tags::push(git, &name, &remote, cancel)).await;
        }
    }

    async fn delete_tag(self: Rc<Self>, name: String) {
        let root = self.root();
        let text = "This deletes only your local tag. If the tag is on the remote, the next fetch brings it back.";
        if self.ask(&format!("Delete the tag {name}?"), text, "Delete").await && self.root() == root {
            self.write("Delete Tag", move |git, _| tags::delete(git, &name)).await;
        }
    }
}
