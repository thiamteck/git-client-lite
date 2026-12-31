//! The list of changed files, the message, and the commit buttons.

use super::view::View;
use super::{App, Check, CommitRow, MenuItem, Slot, item, spawn};
use crate::branches;
use crate::commit;
use crate::files;
use crate::git::GitError;
use crate::merge::Take;
use crate::pick;
use crate::status::{self, Entry, Kind, Operation, Status};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

const CONFLICTS: &str = "Conflicts";
const CHANGES: &str = "Changes";
const UNVERSIONED: &str = "Unversioned Files";

fn group_of(entry: &Entry) -> &'static str {
    match entry.kind {
        Kind::Conflicted => CONFLICTS,
        Kind::Unversioned => UNVERSIONED,
        _ => CHANGES,
    }
}

pub const HISTORY: &str = "Show History";
pub const ANNOTATE: &str = "Annotate";
const STASH: &str = "Stash Changes...";

/// Returns the menu entries of a file, and tells which ones are on. A file without changes has no kind.
pub fn commands(kind: Option<&Kind>, can_solve: bool) -> Vec<(&'static str, bool)> {
    let changes: &[&str] = match kind {
        None | Some(Kind::Unversioned) => &[],
        Some(Kind::Conflicted) if can_solve => &["Mark as Resolved", "Accept Yours", "Accept Theirs"],
        Some(Kind::Conflicted) => &["Mark as Resolved"],
        Some(_) => &["Revert..."],
    };
    let committed = !matches!(kind, Some(Kind::Unversioned | Kind::Added));
    let one_text = !matches!(kind, Some(Kind::Deleted | Kind::Conflicted));
    let mut commands: Vec<_> = changes.iter().map(|text| (*text, true)).collect();
    commands.extend([(HISTORY, committed), (ANNOTATE, committed && one_text)]);
    commands
}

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

/// Returns the folder of a Git path, as Windows shows it.
pub fn folder_of(path: &str) -> String {
    path.rsplit_once('/').map_or("", |(folder, _)| folder).replace('/', "\\")
}

/// Tells if a file is in the group or folder with this key, such as `Changes` or `Changes/src/ui`.
fn in_group(key: &str, entry: &Entry) -> bool {
    format!("{}/{}", group_of(entry), entry.path).strip_prefix(key).is_some_and(|rest| rest.starts_with('/'))
}

/// Builds the visible rows. `closed` has the keys of the closed groups and folders.
pub fn commit_rows(
    status: &Status,
    checks: &HashMap<String, bool>,
    closed: &HashSet<String>,
    tree: bool,
) -> Vec<CommitRow> {
    let checked = |entry: &Entry| checks.get(&status::key(entry)) == Some(&true);
    let mut rows = vec![];
    for name in [CONFLICTS, CHANGES, UNVERSIONED] {
        let entries: Vec<&Entry> = status.entries.iter().filter(|entry| group_of(entry) == name).collect();
        if entries.is_empty() {
            continue;
        }
        // The number of checked files and of all files, for each folder. The empty path is the group.
        let mut counts: HashMap<&str, (usize, usize)> = HashMap::new();
        for entry in &entries {
            let folders = entry.path.match_indices('/').map(|(end, _)| &entry.path[..end]);
            for folder in folders.chain([""]) {
                let count = counts.entry(folder).or_default();
                count.0 += checked(entry) as usize;
                count.1 += 1;
            }
        }
        let group = |key: String, name: &str, path: &str, depth: usize, open: bool| CommitRow {
            group: true,
            key: key.into(),
            name: name.into(),
            folder: "".into(),
            kind: 0,
            check: match counts[path] {
                (0, _) => Check::Off,
                (checked, all) if checked == all => Check::On,
                _ => Check::Mixed,
            },
            count: counts[path].1 as i32,
            open,
            depth: depth as i32,
        };
        let open = !closed.contains(name);
        rows.push(group(name.into(), name, "", 0, open));
        if !open {
            continue;
        }
        let by_path: HashMap<&str, &Entry> = entries.iter().map(|entry| (entry.path.as_str(), *entry)).collect();
        let paths: Vec<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
        for row in files::change_rows(&paths, tree, &|folder| closed.contains(&format!("{name}/{folder}"))) {
            if row.folder {
                rows.push(group(format!("{name}/{}", row.path), &row.name, &row.path, row.depth + 1, row.open));
                continue;
            }
            let entry = by_path[row.path.as_str()];
            rows.push(CommitRow {
                group: false,
                key: status::key(entry).into(),
                name: row.name.into(),
                folder: if tree { "".into() } else { folder_of(&row.path).into() },
                kind: color(&entry.kind),
                check: if checked(entry) { Check::On } else { Check::Off },
                count: 0,
                open: false,
                depth: row.depth as i32 + 1,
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
    /// The message that Git prepared for the open operation.
    prepared: String,
}

impl CommitTab {
    /// The checks that count now. A merge always contains all tracked changes, and nothing else. A cherry-pick and a
    /// revert contain only their own files.
    fn active_checks(&self) -> HashMap<String, bool> {
        let status = &self.status;
        if !has_fixed_files(status) {
            return self.checks.clone();
        }
        let entries = status.entries.iter();
        entries.map(|entry| (status::key(entry), is_in_operation(status, entry))).collect()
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

fn can_stash(status: &Status) -> bool {
    status.has_commits && !status.entries.is_empty() && !status.is_open()
}

/// Puts the message of an undone commit below the text that the user typed.
fn joined_message(typed: &str, old: &str) -> String {
    if typed.is_empty() { old.into() } else { format!("{typed}\n\n{old}") }
}

/// Tells if an open operation decides which files the commit contains.
fn has_fixed_files(status: &Status) -> bool {
    status.operation != Operation::None && status.can_solve()
}

fn is_in_operation(status: &Status, entry: &Entry) -> bool {
    entry.kind != Kind::Unversioned
        && (status.operation == Operation::Merge || status.operation_files.contains(&entry.path))
}

/// The name of an operation that the app can finish, for the buttons.
fn operation_name(status: &Status) -> &'static str {
    match status.operation {
        _ if !has_fixed_files(status) => "",
        Operation::Merge => "Merge",
        Operation::CherryPick => "Cherry-Pick",
        _ => "Revert",
    }
}

/// Explains why a commit is limited now. The second value is true if no commit is possible.
fn banner(status: &Status) -> (String, bool) {
    let conflicts = status.has_conflicts();
    let state = match status.operation {
        Operation::None if status.sequence => "A cherry-pick or a revert of several commits is in progress",
        Operation::None if conflicts => "Some files have conflicts",
        Operation::None => return (String::new(), false),
        Operation::Merge => "A merge is in progress",
        Operation::Rebase => "A rebase is in progress",
        Operation::CherryPick => "A cherry-pick is in progress",
        Operation::Revert => "A revert is in progress",
    };
    let has_files = status.entries.iter().any(|entry| is_in_operation(status, entry));
    let (text, blocked) = match status.operation {
        _ if !status.can_solve() => (". Finish it in a terminal.", true),
        _ if conflicts => (". Select each file under Conflicts, and solve it.", true),
        Operation::Merge => (". The commit contains all changes.", false),
        _ if has_files => (". The commit contains only its files.", false),
        _ => (", but no change is left. Abort it.", true),
    };
    (format!("{state}{text}"), blocked)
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
        ui.on_abort(self.handler(|app| spawn(app.clone().abort())));
    }

    /// Takes a new status from a refresh.
    pub fn update_commit_tab(self: &Rc<Self>, status: Status) {
        let (banner, blocked) = banner(&status);
        let (merge, fixed) = (status.operation == Operation::Merge, has_fixed_files(&status));
        let conflicts = status.entries.iter().filter(|entry| entry.kind == Kind::Conflicted);
        self.drop_solved_merges(&conflicts.map(|entry| entry.path.as_str()).collect::<Vec<_>>());
        let ui = &self.ui;
        let stash = " Git stashed your other changes, and restores them after the merge.";
        ui.set_banner(format!("{banner}{}", if merge && status.stashed { stash } else { "" }).into());
        ui.set_blocked(blocked);
        ui.set_can_stash(can_stash(&status));
        ui.set_operation(operation_name(&status).into());
        ui.set_amend_enabled(status.has_commits && status.operation == Operation::None);
        let was_fixed = {
            let mut tab = self.commit.borrow_mut();
            tab.checks = status::checks(&tab.checks, &status.entries);
            has_fixed_files(&std::mem::replace(&mut tab.status, status))
        };
        if fixed && !was_fixed {
            if ui.get_amend() {
                self.set_amend(false);
            }
            let app = self.clone();
            spawn(async move {
                let message = app.read(Slot::Message, commit::merge_message).await;
                let Some(message) = message.filter(|_| has_fixed_files(&app.commit.borrow().status)) else { return };
                if app.ui.get_message().is_empty() {
                    app.ui.set_message(message.as_str().into());
                }
                app.commit.borrow_mut().prepared = message;
            });
        }
        if was_fixed && !fixed {
            let prepared = std::mem::take(&mut self.commit.borrow_mut().prepared);
            if ui.get_message() == prepared {
                ui.set_message("".into());
            }
        }
        self.update_commit_rows();
    }

    pub fn can_solve(&self) -> bool {
        self.commit.borrow().status.can_solve()
    }

    async fn abort(self: Rc<Self>) {
        let (operation, title) = {
            let status = &self.commit.borrow().status;
            (status.operation, operation_name(status))
        };
        let name = title.to_lowercase();
        let text = format!(
            "This discards the {name} and all solved conflicts. \
             Git cannot always restore changes that you did not commit before the {name}."
        );
        let (root, title) = (self.root(), format!("Abort {title}"));
        if self.ask(&format!("Abort the {name}?"), &text, &title).await && self.root() == root {
            self.write(&title, move |git, _| pick::abort(git, operation)).await;
        }
    }

    pub fn update_commit_rows(&self) {
        let mut tab = self.commit.borrow_mut();
        let rows = commit_rows(&tab.status, &tab.active_checks(), &tab.closed, self.ui.get_folder_tree());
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
            if has_fixed_files(&tab.status) {
                return;
            }
            let Some(row) = tab.rows.get(row).cloned() else { return };
            let on = row.check != Check::On;
            if row.group {
                let entries = tab.status.entries.iter();
                let keys: Vec<String> = entries.filter(|entry| in_group(&row.key, entry)).map(status::key).collect();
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

    /// Turns Amend off, and gives the message of an undone commit back to the user.
    pub fn restore_message(self: &Rc<Self>, old: &str) {
        if self.ui.get_amend() {
            self.set_amend(false);
        }
        self.ui.set_message(joined_message(&self.ui.get_message(), old).into());
    }

    /// The message that the user typed. With Amend, the message box has another text.
    pub fn typed_message(&self) -> String {
        if self.ui.get_amend() { self.commit.borrow().typed.clone() } else { self.ui.get_message().into() }
    }

    async fn commit(self: Rc<Self>, push: bool) {
        let (entries, operation) = {
            let tab = self.commit.borrow();
            (tab.checked(), tab.status.operation)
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
            match operation {
                Operation::Merge => commit::commit_merge(git, &message),
                Operation::CherryPick | Operation::Revert => {
                    let paths: Vec<_> = entries.iter().map(|entry| entry.path.as_str()).collect();
                    commit::commit_operation(git, &paths, &message)
                }
                _ => commit::commit(git, &entries, &HashMap::new(), &message, amend),
            }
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
        let mut commands = commands(Some(&entry.kind), self.can_solve());
        commands.push((STASH, can_stash(&self.commit.borrow().status)));
        let idle = self.writing.borrow().is_none();
        let items = commands.iter().map(|(text, on)| {
            // A running command blocks only the entries that change the repository.
            MenuItem { enabled: *on && (idle || [HISTORY, ANNOTATE].contains(text)), ..item(text, "") }
        });
        self.menu(x, y, items.collect(), false, move |app, i| {
            let (app, entry, command) = (app.clone(), entry.clone(), commands[i].0);
            spawn(async move {
                match command {
                    HISTORY => app.show_history(None, entry.committed_path()),
                    ANNOTATE => app.annotate(View::Worktree { path: entry.path, unversioned: false }),
                    STASH => app.stash().await,
                    "Accept Yours" => app.accept(entry.path, Take::Yours).await,
                    "Accept Theirs" => app.accept(entry.path, Take::Theirs).await,
                    "Mark as Resolved" => app.mark_resolved(entry.path).await,
                    _ => app.revert(entry).await,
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
        if !self.can_discard_result(&path).await {
            return;
        }
        let markers = self.read(Slot::Message, move |git| {
            std::fs::read(git.root().join(file)).is_ok_and(|content| commit::has_conflict_markers(&content))
        });
        let Some(markers) = markers.await else { return };
        if markers && !self.ask_about_markers(&path).await {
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
        commit_rows(&status, &checks, &closed.iter().map(|name| name.to_string()).collect(), false)
    }

    fn tree(entries: Vec<Entry>, off: &[&str], closed: &[&str]) -> Vec<CommitRow> {
        let checks = entries.iter().map(|e| (status::key(e), !off.contains(&e.path.as_str()))).collect();
        let status = Status { entries, ..Status::default() };
        commit_rows(&status, &checks, &closed.iter().map(|name| name.to_string()).collect(), true)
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
    fn conflicted_files_have_their_own_group() {
        let entries = vec![entry("a", Kind::Modified), entry("z", Kind::Conflicted)];
        for rows in [rows(entries.clone(), &[], &[]), tree(entries.clone(), &[], &[])] {
            assert_eq!(names(&rows), ["Conflicts", "z", "Changes", "a"]);
        }
    }

    #[test]
    fn a_folder_has_the_checks_and_the_count_of_its_files() {
        let entries = vec![
            entry("src/a", Kind::Modified),
            entry("src/ui/b", Kind::Modified),
            entry("docs/c", Kind::Modified),
            entry("src/new", Kind::Unversioned),
        ];
        let rows = tree(entries.clone(), &["src/ui/b", "src/new"], &[]);
        assert_eq!(names(&rows), [CHANGES, "docs", "c", "src", "ui", "b", "a", UNVERSIONED, "src", "new"]);
        assert_eq!(rows.iter().map(|row| row.depth).collect::<Vec<_>>(), [0, 1, 2, 1, 2, 3, 2, 0, 1, 2]);
        assert_eq!([rows[1].check, rows[3].check, rows[4].check], [Check::On, Check::Mixed, Check::Off]);
        assert_eq!([rows[3].count, rows[8].count], [2, 1]);
        assert_eq!(rows[6].folder, "");

        // The same folder in the other group stays open.
        let rows = tree(entries, &[], &["Changes/src"]);
        assert_eq!(names(&rows), [CHANGES, "docs", "c", "src", UNVERSIONED, "src", "new"]);
    }

    #[test]
    fn a_group_key_contains_only_its_own_files() {
        let changed = entry("src/ui/a", Kind::Modified);
        assert!(["Changes", "Changes/src", "Changes/src/ui"].iter().all(|key| in_group(key, &changed)));
        assert!(["Changes/sr", "Changes/src/u", "Unversioned Files/src"].iter().all(|key| !in_group(key, &changed)));
        assert!(in_group("Unversioned Files/src", &entry("src/new", Kind::Unversioned)));
    }

    #[test]
    fn an_undone_message_goes_below_the_typed_one() {
        assert_eq!(joined_message("", "old"), "old");
        assert_eq!(joined_message("typed", "old"), "typed\n\nold");
    }

    #[test]
    fn a_stash_needs_a_change_and_a_commit() {
        let status = |kinds: &[Kind], has_commits| {
            let entries = kinds.iter().map(|kind| entry("a", kind.clone())).collect();
            Status { entries, has_commits, ..Status::default() }
        };
        assert!(can_stash(&status(&[Kind::Unversioned], true)));
        assert!(!can_stash(&status(&[], true)));
        assert!(!can_stash(&status(&[Kind::Conflicted], true)));
        // Git fails without a reason here.
        assert!(!can_stash(&status(&[Kind::Unversioned], false)));
    }

    #[test]
    fn banner_of_each_operation() {
        let text = |operation, kinds: &[Kind], sequence| {
            let entries: Vec<_> = kinds.iter().map(|kind| entry("a", kind.clone())).collect();
            let operation_files = ["a".to_string()].into();
            banner(&Status { operation, entries, sequence, operation_files, ..Status::default() })
        };
        let (changed, conflict) = ([Kind::Modified], [Kind::Conflicted]);
        let solve = "Select each file under Conflicts, and solve it.";
        let all = [
            (text(Operation::None, &changed, false), "".into(), false),
            (text(Operation::None, &conflict, false), format!("Some files have conflicts. {solve}"), true),
            (text(Operation::Merge, &conflict, false), format!("A merge is in progress. {solve}"), true),
            (
                text(Operation::Merge, &[], false),
                "A merge is in progress. The commit contains all changes.".into(),
                false,
            ),
            (text(Operation::CherryPick, &conflict, false), format!("A cherry-pick is in progress. {solve}"), true),
            (
                text(Operation::Revert, &changed, false),
                "A revert is in progress. The commit contains only its files.".into(),
                false,
            ),
            (
                text(Operation::CherryPick, &[], false),
                "A cherry-pick is in progress, but no change is left. Abort it.".into(),
                true,
            ),
            (
                text(Operation::CherryPick, &conflict, true),
                "A cherry-pick is in progress. Finish it in a terminal.".into(),
                true,
            ),
            (
                text(Operation::Rebase, &changed, false),
                "A rebase is in progress. Finish it in a terminal.".into(),
                true,
            ),
        ];
        let several = "A cherry-pick or a revert of several commits is in progress. Finish it in a terminal.";
        assert_eq!(text(Operation::None, &changed, true), (several.into(), true));
        for (found, text, blocked) in all {
            assert_eq!(found, (text, blocked));
        }
    }

    #[test]
    fn menu_of_each_kind() {
        let menu = |kind: Option<Kind>, merge| commands(kind.as_ref(), merge);
        let both = |on| [(HISTORY, on), (ANNOTATE, on)];
        assert_eq!(menu(None, false), both(true));
        assert_eq!(menu(Some(Kind::Unversioned), false), both(false));
        assert_eq!(menu(Some(Kind::Modified), false), [&[("Revert...", true)][..], &both(true)].concat());
        assert_eq!(menu(Some(Kind::Added), false), [&[("Revert...", true)][..], &both(false)].concat());
        let off = [(HISTORY, true), (ANNOTATE, false)];
        assert_eq!(menu(Some(Kind::Deleted), false), [&[("Revert...", true)][..], &off].concat());
        let solve = [("Mark as Resolved", true), ("Accept Yours", true), ("Accept Theirs", true)];
        assert_eq!(menu(Some(Kind::Conflicted), true), [&solve[..], &off].concat());
        assert_eq!(menu(Some(Kind::Conflicted), false), [&solve[..1], &off].concat());
    }
}
