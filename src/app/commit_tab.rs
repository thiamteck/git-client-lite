//! The list of changed files, the message, and the commit buttons.

use super::{App, Check, CommitRow, MenuItem, Slot, item, spawn};
use crate::branches;
use crate::commit;
use crate::git::GitError;
use crate::status::{self, Entry, Kind, Operation, Status};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

const CHANGES: &str = "Changes";
const UNVERSIONED: &str = "Unversioned Files";

/// The position of the color in `Theme.kinds`.
pub fn color(kind: &Kind) -> i32 {
    match kind {
        Kind::Modified => 0,
        Kind::Added => 1,
        Kind::Deleted => 2,
        Kind::Renamed { .. } => 3,
        Kind::Conflicted => 4,
        Kind::Unversioned => 5,
    }
}

/// Splits a Git path into the file name and its folder.
pub fn split_path(path: &str) -> (&str, String) {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    (name, folder.replace('/', "\\"))
}

/// Builds the visible rows. `closed` has the names of the closed groups.
pub fn commit_rows(status: &Status, checks: &HashMap<String, bool>, closed: &HashSet<String>) -> Vec<CommitRow> {
    let checked = |entry: &Entry| checks.get(&status::key(entry)) == Some(&true);
    let (unversioned, mut changes): (Vec<&Entry>, Vec<&Entry>) =
        status.entries.iter().partition(|entry| entry.kind == Kind::Unversioned);
    changes.sort_by_key(|entry| entry.kind != Kind::Conflicted);
    let mut rows = vec![];
    for (name, entries) in [(CHANGES, changes), (UNVERSIONED, unversioned)] {
        if entries.is_empty() {
            continue;
        }
        let open = !closed.contains(name);
        rows.push(CommitRow {
            group: true,
            key: name.into(),
            name: name.into(),
            folder: "".into(),
            kind: 0,
            check: match entries.iter().filter(|entry| checked(entry)).count() {
                0 => Check::Off,
                count if count == entries.len() => Check::On,
                _ => Check::Mixed,
            },
            count: entries.len() as i32,
            open,
        });
        for entry in entries.into_iter().filter(|_| open) {
            let (name, folder) = split_path(&entry.path);
            rows.push(CommitRow {
                group: false,
                key: status::key(entry).into(),
                name: name.into(),
                folder: folder.into(),
                kind: color(&entry.kind),
                check: if checked(entry) { Check::On } else { Check::Off },
                count: 0,
                open: false,
            });
        }
    }
    rows
}

/// What the commit tab remembers between two refreshes.
#[derive(Default)]
pub struct CommitTab {
    pub status: Status,
    /// The choices of the user. A merge does not change them.
    checks: HashMap<String, bool>,
    closed: HashSet<String>,
    rows: Vec<CommitRow>,
    /// The message that the user typed before Amend replaced it.
    typed: String,
}

impl CommitTab {
    /// The checks that count now. A merge always contains all tracked changes, and nothing else.
    fn active_checks(&self) -> HashMap<String, bool> {
        if self.status.operation != Operation::Merge {
            return self.checks.clone();
        }
        self.status.entries.iter().map(|entry| (status::key(entry), entry.kind != Kind::Unversioned)).collect()
    }

    fn entry(&self, row: usize) -> Option<&Entry> {
        let row = self.rows.get(row).filter(|row| !row.group)?;
        self.status.entries.iter().find(|entry| status::key(entry) == row.key.as_str())
    }

    /// Tells if there is something to commit. A merge can keep all files as they are.
    fn has_content(&self) -> bool {
        self.status.operation == Operation::Merge || !self.checked().is_empty()
    }

    fn checked(&self) -> Vec<Entry> {
        let checks = self.active_checks();
        self.status.entries.iter().filter(|entry| checks[&status::key(entry)]).cloned().collect()
    }
}

/// Explains why a commit is limited now. The second value is true if no commit is possible.
fn banner(status: &Status) -> (&'static str, bool) {
    let conflicts = status.entries.iter().any(|entry| entry.kind == Kind::Conflicted);
    match status.operation {
        Operation::None if conflicts => ("Some files have conflicts. Edit them, and then mark them as resolved.", true),
        Operation::None => ("", false),
        Operation::Merge if conflicts => (
            "A merge is in progress. Edit the files with conflicts in another program. \
             Then right-click each file and select \"Mark as Resolved\".",
            true,
        ),
        Operation::Merge => ("A merge is in progress. The commit contains all changes.", false),
        Operation::Rebase => ("A rebase is in progress. Finish it in a terminal.", true),
        Operation::CherryPick => ("A cherry-pick is in progress. Finish it in a terminal.", true),
        Operation::Revert => ("A revert is in progress. Finish it in a terminal.", true),
    }
}

impl App {
    pub fn connect_commit_tab(self: &Rc<Self>) {
        let ui = &self.ui;
        let app = self.clone();
        ui.on_toggle(move |row| app.toggle(row as usize));
        let app = self.clone();
        ui.on_fold(move |row| {
            {
                let mut tab = app.commit.borrow_mut();
                let Some(name) = tab.rows.get(row as usize).map(|row| row.key.to_string()) else { return };
                if !tab.closed.remove(&name) {
                    tab.closed.insert(name);
                }
            }
            app.update_commit_rows();
        });
        let app = self.clone();
        ui.on_select_change(move |row| {
            let entry = app.commit.borrow().entry(row as usize).cloned();
            if let Some(entry) = entry {
                app.view_worktree(&entry.path, entry.kind == Kind::Unversioned);
            }
        });
        let app = self.clone();
        ui.on_change_menu(move |row, x, y| app.change_menu(row as usize, x, y));
        let app = self.clone();
        ui.on_commit(move |push| spawn(app.clone().commit(push)));
        let app = self.clone();
        ui.on_set_amend(move |on| app.set_amend(on));
    }

    /// Takes a new status from a refresh.
    pub fn update_commit_tab(self: &Rc<Self>, status: Status) {
        let (banner, blocked) = banner(&status);
        let merge = status.operation == Operation::Merge;
        let ui = &self.ui;
        ui.set_banner(banner.into());
        ui.set_blocked(blocked);
        ui.set_locked(merge);
        ui.set_amend_enabled(status.has_commits && status.operation == Operation::None);
        let was_merge = {
            let mut tab = self.commit.borrow_mut();
            tab.checks = status::checks(&tab.checks, &status.entries);
            std::mem::replace(&mut tab.status, status).operation == Operation::Merge
        };
        if merge && !was_merge {
            if ui.get_amend() {
                self.set_amend(false);
            }
            let app = self.clone();
            spawn(async move {
                let message = app.read(Slot::Message, commit::merge_message).await;
                if app.ui.get_message().is_empty() {
                    app.ui.set_message(message.unwrap_or_default().into());
                }
            });
        }
        self.update_commit_rows();
    }

    fn update_commit_rows(&self) {
        let mut tab = self.commit.borrow_mut();
        let rows = commit_rows(&tab.status, &tab.active_checks(), &tab.closed);
        self.ui.set_has_checked(tab.has_content());
        if rows == tab.rows {
            return;
        }
        // Keep the selection on the same file.
        let current = tab.rows.get(self.ui.get_current_change() as usize);
        let current =
            current.and_then(|old| rows.iter().position(|row| (row.group, &row.key) == (old.group, &old.key)));
        self.ui.set_current_change(current.map_or(-1, |row| row as i32));
        super::set_rows(&self.ui.get_changes(), rows.clone());
        tab.rows = rows;
    }

    fn toggle(&self, row: usize) {
        {
            let mut tab = self.commit.borrow_mut();
            if tab.status.operation == Operation::Merge {
                return;
            }
            let Some(row) = tab.rows.get(row).cloned() else { return };
            let on = row.check != Check::On;
            if row.group {
                let keys: Vec<String> = tab
                    .status
                    .entries
                    .iter()
                    .filter(|entry| (entry.kind == Kind::Unversioned) == (row.key == UNVERSIONED))
                    .map(status::key)
                    .collect();
                tab.checks.extend(keys.into_iter().map(|key| (key, on)));
            } else {
                tab.checks.insert(row.key.to_string(), on);
            }
        }
        self.update_commit_rows();
    }

    fn set_amend(self: &Rc<Self>, on: bool) {
        self.ui.set_amend(on);
        if !on {
            let typed = std::mem::take(&mut self.commit.borrow_mut().typed);
            self.ui.set_message(typed.into());
            return;
        }
        self.commit.borrow_mut().typed = self.ui.get_message().into();
        let app = self.clone();
        spawn(async move {
            let message = app.read(Slot::Message, commit::last_message).await;
            if let Some(message) = message.filter(|_| app.ui.get_amend()) {
                app.ui.set_message(message.into());
            }
        });
    }

    /// The message that the user typed. With Amend, the message box has another text.
    pub fn typed_message(&self) -> String {
        if self.ui.get_amend() { self.commit.borrow().typed.clone() } else { self.ui.get_message().into() }
    }

    async fn commit(self: Rc<Self>, push: bool) {
        let (entries, merge) = {
            let tab = self.commit.borrow();
            (tab.checked(), tab.status.operation == Operation::Merge)
        };
        let (message, amend) = (self.ui.get_message().to_string(), self.ui.get_amend());
        let root = self.root();
        if amend {
            // Without an answer, do not amend.
            let Some(pushed) = self.read(Slot::Message, commit::head_is_pushed).await else { return };
            let text = "The last commit is already on the remote branch. If you amend it, a normal push fails.";
            if pushed && !self.ask("Amend a pushed commit?", text, "Amend Anyway").await {
                return;
            }
        }
        if self.root() != root {
            return;
        }
        let sent = message.clone();
        let job = move |git: &_, _: &_| -> Result<(), GitError> {
            if merge { commit::commit_merge(git, &message) } else { commit::commit(git, &entries, &message, amend) }
        };
        if !self.write("Commit", job).await {
            return;
        }
        self.ui.set_amend(false);
        // The user can type the next message during a slow commit.
        if self.ui.get_message() == sent {
            self.ui.set_message("".into());
        }
        self.commit.borrow_mut().typed.clear();
        if push {
            self.write("Push", branches::push).await;
        }
    }

    fn change_menu(self: &Rc<Self>, row: usize, x: f32, y: f32) {
        let Some(entry) = self.commit.borrow().entry(row).cloned() else { return };
        let text = match entry.kind {
            Kind::Unversioned => return,
            Kind::Conflicted => "Mark as Resolved",
            _ => "Revert...",
        };
        let enabled = self.writing.borrow().is_none();
        self.menu(x, y, vec![MenuItem { enabled, ..item(text, "") }], false, move |app, _| {
            let (app, entry) = (app.clone(), entry.clone());
            spawn(async move {
                if entry.kind == Kind::Conflicted {
                    app.mark_resolved(entry.path).await;
                } else {
                    app.revert(entry).await;
                }
            });
        });
    }

    async fn revert(self: Rc<Self>, entry: Entry) {
        let text = match entry.kind {
            Kind::Added => format!("{} becomes unversioned. The file stays on disk.", entry.path),
            _ => format!("{}\n\nThis discards all changes in the file. You cannot undo it.", entry.path),
        };
        let root = self.root();
        if self.ask("Revert the changes?", &text, "Revert").await && self.root() == root {
            self.write("Revert", move |git, _| commit::revert(git, &entry)).await;
        }
    }

    async fn mark_resolved(self: Rc<Self>, path: String) {
        let (file, root) = (path.clone(), self.root());
        let markers = self.read(Slot::Message, move |git| {
            std::fs::read(git.root().join(file)).is_ok_and(|content| commit::has_conflict_markers(&content))
        });
        let text = format!("{path}\n\nThe file still has conflict markers.");
        let Some(markers) = markers.await else { return };
        if markers && !self.ask("Mark as resolved?", &text, "Mark as Resolved").await {
            return;
        }
        if self.root() != root {
            return;
        }
        self.write("Mark as Resolved", move |git, _| commit::mark_resolved(git, &path)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, kind: Kind) -> Entry {
        Entry { path: path.into(), kind, on_disk: true }
    }

    fn rows(entries: Vec<Entry>, off: &[&str], closed: &[&str]) -> Vec<CommitRow> {
        let checks = entries.iter().map(|e| (status::key(e), !off.contains(&e.path.as_str()))).collect();
        let status = Status { entries, ..Status::default() };
        commit_rows(&status, &checks, &closed.iter().map(|name| name.to_string()).collect())
    }

    fn names(rows: &[CommitRow]) -> Vec<&str> {
        rows.iter().map(|row| row.name.as_str()).collect()
    }

    #[test]
    fn a_resolved_merge_needs_no_changed_file() {
        let mut tab = CommitTab::default();
        assert!(!tab.has_content());
        tab.status.operation = Operation::Merge;
        assert!(tab.has_content());
    }

    #[test]
    fn a_partly_checked_group_is_mixed() {
        let entries = vec![entry("a", Kind::Modified), entry("b", Kind::Modified), entry("c", Kind::Deleted)];
        let mixed = rows(entries.clone(), &["b"], &[]);
        assert_eq!(names(&mixed), [CHANGES, "a", "b", "c"]);
        assert_eq!((mixed[0].group, mixed[0].check, mixed[0].count), (true, Check::Mixed, 3));
        assert_eq!([mixed[1].check, mixed[2].check], [Check::On, Check::Off]);
        assert_eq!(rows(entries.clone(), &[], &[])[0].check, Check::On);
        assert_eq!(rows(entries, &["a", "b", "c"], &[])[0].check, Check::Off);
    }

    #[test]
    fn a_closed_group_has_only_its_own_row() {
        let entries = vec![entry("a", Kind::Modified), entry("new", Kind::Unversioned)];
        let rows = rows(entries, &[], &[CHANGES]);
        assert_eq!(names(&rows), [CHANGES, UNVERSIONED, "new"]);
        assert_eq!([rows[0].open, rows[1].open], [false, true]);
    }

    #[test]
    fn an_empty_group_has_no_row() {
        assert_eq!(rows(vec![], &[], &[]), []);
        assert_eq!(names(&rows(vec![entry("new", Kind::Unversioned)], &[], &[])), [UNVERSIONED, "new"]);
    }

    #[test]
    fn splits_the_name_and_the_folder() {
        let rows = rows(vec![entry("src/ui/a.rs", Kind::Modified)], &[], &[]);
        assert_eq!((rows[1].name.as_str(), rows[1].folder.as_str()), ("a.rs", "src\\ui"));
    }

    #[test]
    fn conflicted_files_come_first() {
        let rows = rows(vec![entry("a", Kind::Modified), entry("z", Kind::Conflicted)], &[], &[]);
        assert_eq!(names(&rows), [CHANGES, "z", "a"]);
    }
}
