//! The menus of a branch, a tag, and a commit, and their dialogs.

use super::log_panel::Target;
use super::patches::{COPY, CREATE, Source};
use super::{App, MenuItem, Slot, item, spawn};
use crate::branches::{self, Branch};
use crate::git::{Git, GitError};
use crate::log::{Commit, LabelKind};
use crate::notes;
use crate::pick::{self, Outcome};
use crate::tags;
use std::rc::Rc;

const SWITCH: &str = "Switch";
const REBASE: &str = "Rebase Current onto This Branch";
const OPEN_WORKTREE: &str = "Open Worktree";
const NEW_BRANCH: &str = "New Branch...";
const NEW_WORKTREE: &str = "New Worktree...";
const NEW_TAG: &str = "New Tag...";
const RENAME: &str = "Rename...";
const DELETE: &str = "Delete...";
const STAR: &str = "Mark as Favorite";
const NO_STAR: &str = "Remove from Favorites";
const PUSH_TAG: &str = "Push Tag...";
const DELETE_TAG: &str = "Delete Tag...";
const CHERRY_PICK: &str = "Cherry-Pick";
const REVERT_COMMIT: &str = "Revert Commit";
const UNDO: &str = "Undo Commit";
const EDIT: &str = "Edit Commit Message...";
const DROP: &str = "Drop Commit...";
const RESET: &str = "Reset Current Branch to Here...";
const COMPARE_BRANCH: &str = "Compare with Current";
const COMPARE: &str = "Compare";
const SQUASH: &str = "Squash Commits...";
const DROP_ALL: &str = "Drop Commits...";

/// Returns the menu entries of a commit, and tells which ones are on. `open` is true during another operation.
fn commit_commands(commit: &Commit, open: bool) -> [(&'static str, bool); 10] {
    let single = commit.parents.len() < 2 && !open;
    let last = commit.labels.iter().any(|label| label.kind == LabelKind::Head);
    let undo = single && last && !commit.parents.is_empty();
    [
        (NEW_BRANCH, true),
        (NEW_TAG, true),
        (CHERRY_PICK, single),
        (REVERT_COMMIT, single),
        (UNDO, undo),
        (EDIT, single),
        (DROP, single && !commit.parents.is_empty()),
        (RESET, !open),
        (CREATE, commit.parents.len() < 2),
        (COPY, commit.parents.len() < 2),
    ]
}

/// The same for several commits. The history of a file does not show all commits, so nobody can see which ones are next
/// to each other.
fn commits_commands(count: usize, history: bool, open: bool) -> Vec<(&'static str, bool)> {
    let mut commands = vec![(COMPARE, count == 2)];
    if !history {
        commands.extend([(SQUASH, !open), (DROP_ALL, !open)]);
    }
    commands
}

impl App {
    /// Shows the menu of a row in the branch list. The first line names the branch or the tag.
    pub fn ref_menu(self: &Rc<Self>, target: Target, x: f32, y: f32) {
        let (name, commands) = match &target {
            Target::All => return,
            Target::Branch(branch) => {
                let other = !branch.current;
                let rebase = other && !self.commit.borrow().status.is_open();
                let switch = if branch.worktree.is_some() { OPEN_WORKTREE } else { SWITCH };
                let mut commands = vec![(switch, other), (REBASE, rebase), (COMPARE_BRANCH, other)];
                commands.extend([(NEW_BRANCH, true), (NEW_WORKTREE, true)]);
                if branch.remote.is_none() {
                    commands.extend([(RENAME, true), (DELETE, other)]);
                }
                commands.push((if branch.favorite { NO_STAR } else { STAR }, true));
                (branch.label(), commands)
            }
            Target::Tag(name) => {
                (name.clone(), vec![(COMPARE_BRANCH, true), (NEW_BRANCH, true), (PUSH_TAG, true), (DELETE_TAG, true)])
            }
        };
        let idle = self.writing.borrow().is_none();
        let mut items = vec![MenuItem { header: true, ..item(&name, "") }];
        items.extend(commands.iter().map(|(text, on)| MenuItem { enabled: *on && idle, ..item(text, "") }));
        self.menu(x, y, items, false, move |app, i| {
            let (app, name) = (app.clone(), name.clone());
            let command = commands[i - 1].0;
            match (target.clone(), command) {
                (Target::Branch(branch), SWITCH) => spawn(app.switch(branch)),
                (Target::Branch(Branch { worktree: Some(folder), .. }), OPEN_WORKTREE) => {
                    spawn(async move { app.open_worktree(&folder).await });
                }
                (Target::Branch(branch), NEW_WORKTREE) => spawn(app.new_worktree(branch)),
                (Target::Branch(branch), REBASE) => spawn(app.rebase_onto(branch)),
                (Target::Branch(branch), RENAME) => spawn(app.rename_branch(branch.name)),
                (Target::Branch(branch), STAR | NO_STAR) => spawn(app.set_star(branch.full_ref(), command == STAR)),
                (Target::Branch(branch), DELETE) => spawn(app.delete_branch(branch.name)),
                (Target::Tag(tag), PUSH_TAG) => spawn(app.push_tag(tag)),
                (Target::Tag(tag), DELETE_TAG) => spawn(app.delete_tag(tag)),
                (target, COMPARE_BRANCH) => {
                    let current = (app.ui.get_branch_name().into(), "HEAD".into());
                    spawn(app.compare(current, (name, target.start().unwrap_or_default())));
                }
                (target, _) => spawn(app.new_branch(target.start(), name)),
            }
        });
    }

    pub fn commit_menu(self: &Rc<Self>, commit: Commit, x: f32, y: f32) {
        let commands = {
            let status = &self.commit.borrow().status;
            // A new branch without a commit has nothing that could take the changes.
            commit_commands(&commit, status.is_open() || !status.has_commits)
        };
        let idle = self.writing.borrow().is_none();
        let items = commands.map(|(text, on)| MenuItem { enabled: on && idle, ..item(text, "") });
        self.menu(x, y, items.into(), false, move |app, i| {
            let (app, commit) = (app.clone(), commit.clone());
            match commands[i].0 {
                NEW_BRANCH => spawn(app.new_branch(Some(commit.hash.clone()), commit.hash[..8].into())),
                NEW_TAG => spawn(app.new_tag(commit)),
                UNDO => spawn(app.undo_commit(commit.hash)),
                EDIT => spawn(app.edit_commits(vec![commit])),
                DROP => spawn(app.drop_commits(vec![commit])),
                RESET => spawn(app.reset_to(commit)),
                command @ (CREATE | COPY) => app.make_patch(Source::Commit(commit.hash), commit.subject, command),
                command => spawn(app.pick_commit(command, commit.hash)),
            }
        });
    }

    /// Shows the menu of several selected commits, in the order of the log.
    pub fn commits_menu(self: &Rc<Self>, commits: Vec<Commit>, history: bool, x: f32, y: f32) {
        let commands = commits_commands(commits.len(), history, self.commit.borrow().status.is_open());
        let idle = self.writing.borrow().is_none();
        let items = commands.iter().map(|(text, on)| MenuItem { enabled: *on && idle, ..item(text, "") }).collect();
        self.menu(x, y, items, false, move |app, i| {
            let (app, commits) = (app.clone(), commits.clone());
            match commands[i].0 {
                SQUASH => spawn(app.edit_commits(commits)),
                DROP_ALL => spawn(app.drop_commits(commits)),
                _ => {
                    // The log has the newer commit first.
                    let state = |i: usize| (String::new(), commits[i].hash.clone());
                    spawn(app.compare(state(1), state(0)));
                }
            }
        });
    }

    /// Does "Cherry-Pick" or "Revert Commit".
    async fn pick_commit(self: Rc<Self>, command: &'static str, hash: String) {
        let picks = command == CHERRY_PICK;
        let action = if picks { pick::cherry_pick } else { pick::revert };
        match self.run_write(command, move |git, _| action(git, &hash)).await {
            Some(Ok(Outcome::Conflicts)) => self.ui.set_tab(0),
            Some(Ok(Outcome::Nothing)) => {
                let branch = self.ui.get_branch_name();
                let (heading, text) = match picks {
                    true => ("Nothing to cherry-pick", format!("{branch} already contains these changes.")),
                    false => ("Nothing to revert", format!("{branch} does not contain these changes anymore.")),
                };
                self.error(heading, &text).await;
            }
            Some(Err(error)) => {
                self.report(command, Some(Err(error))).await;
            }
            Some(Ok(Outcome::Done)) | None => {}
        }
    }

    async fn undo_commit(self: Rc<Self>, hash: String) {
        match self.run_write(UNDO, move |git, _| pick::undo(git, &hash)).await {
            Some(Ok(message)) => self.restore_message(&message),
            Some(Err(error)) => {
                self.report(UNDO, Some(Err(error))).await;
            }
            None => {}
        }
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
        let job = move |git: &Git, name: &str| {
            branches::rename(git, &branch, name)?;
            // The next refresh removes the star of a branch that is gone, so move it now.
            let mut notes = notes::load(git)?;
            let star = notes.stars.remove(&format!("refs/heads/{branch}"));
            if let Some(on) = star.or(branches::has_default_star(&branch).then_some(true)) {
                notes.stars.insert(format!("refs/heads/{name}"), on);
                notes::save(git, &notes)?;
            }
            Ok(())
        };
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
        self.write("Delete", move |git, _| branches::delete(git, &name, count)).await;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::Label;

    #[test]
    fn commands_of_a_commit() {
        let off = |parents: usize, head: bool, open: bool| {
            let labels = if head { vec![Label { name: "main".into(), kind: LabelKind::Head }] } else { vec![] };
            let (hash, author, date, subject) = Default::default();
            let commit = Commit { hash, parents: vec![String::new(); parents], author, date, subject, labels };
            let commands = commit_commands(&commit, open);
            let off = commands.into_iter().filter(|(_, on)| !on);
            off.map(|(text, _)| text).collect::<Vec<_>>()
        };
        let all = [CHERRY_PICK, REVERT_COMMIT, UNDO, EDIT, DROP];
        assert!(off(1, true, false).is_empty());
        assert_eq!(off(1, false, false), [UNDO]);
        assert_eq!(off(2, true, false), [&all[..], &[CREATE, COPY]].concat());
        assert_eq!(off(0, true, false), [UNDO, DROP]);
        assert_eq!(off(1, true, true), [&all[..], &[RESET]].concat());
    }

    #[test]
    fn commands_of_several_commits() {
        assert_eq!(commits_commands(2, false, false), [(COMPARE, true), (SQUASH, true), (DROP_ALL, true)]);
        assert_eq!(commits_commands(3, false, true), [(COMPARE, false), (SQUASH, false), (DROP_ALL, false)]);
        assert_eq!(commits_commands(2, true, false), [(COMPARE, true)]);
    }
}
