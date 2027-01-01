//! The list of changed files, the message, and the commit buttons.

use super::view::View;
use super::{App, Check, CommitRow, MenuItem, Slot, item, spawn};
use crate::commit;
use crate::diff::Block;
use crate::editor::Editor;
use crate::files;
use crate::git::GitError;
use crate::ignore;
use crate::merge::Take;
use crate::part::{self, Choice, Unit};
use crate::pick;
use crate::rebase;
use crate::status::{self, Entry, Kind, Operation, Status};
use std::collections::{BTreeMap, HashMap, HashSet};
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
const IGNORE: &str = "Add to .gitignore";
const EXCLUDE: &str = "Add to .git/info/exclude";

/// Returns the menu entries of a file, and tells which ones are on. A file without changes has no kind.
pub fn commands(kind: Option<&Kind>, can_solve: bool) -> Vec<(&'static str, bool)> {
    let changes: &[&str] = match kind {
        None => &[],
        Some(Kind::Unversioned) => &[IGNORE, EXCLUDE],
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

/// Builds the visible rows. `parts` has the files with some checked blocks, and `closed` has the keys of the closed
/// groups and folders.
pub fn commit_rows(
    status: &Status,
    checks: &HashMap<String, bool>,
    parts: &HashMap<String, Choice>,
    closed: &HashSet<String>,
    tree: bool,
) -> Vec<CommitRow> {
    let check = |entry: &Entry| match status::key(entry) {
        key if checks.get(&key) != Some(&true) => Check::Off,
        key if parts.contains_key(&key) => Check::Mixed,
        _ => Check::On,
    };
    let mut rows = vec![];
    for name in [CONFLICTS, CHANGES, UNVERSIONED] {
        let entries: Vec<&Entry> = status.entries.iter().filter(|entry| group_of(entry) == name).collect();
        if entries.is_empty() {
            continue;
        }
        // The number of files that are not off, of files that are on, and of all files, for each folder.
        // The empty path is the group.
        let mut counts: HashMap<&str, [usize; 3]> = HashMap::new();
        for entry in &entries {
            let folders = entry.path.match_indices('/').map(|(end, _)| &entry.path[..end]);
            for folder in folders.chain([""]) {
                let count = counts.entry(folder).or_default();
                count[0] += (check(entry) != Check::Off) as usize;
                count[1] += (check(entry) == Check::On) as usize;
                count[2] += 1;
            }
        }
        let group = |key: String, name: &str, path: &str, depth: usize, open: bool| CommitRow {
            group: true,
            key: key.into(),
            name: name.into(),
            folder: "".into(),
            kind: 0,
            check: match counts[path] {
                [0, ..] => Check::Off,
                [_, on, all] if on == all => Check::On,
                _ => Check::Mixed,
            },
            count: counts[path][2] as i32,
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
                check: check(entry),
                count: 0,
                open: false,
                depth: row.depth as i32 + 1,
            });
        }
    }
    rows
}

/// The file in the editor. If an edit takes it out of the list, this has its checks until it comes back.
struct Kept {
    path: String,
    checked: Option<bool>,
    choice: Option<Choice>,
}

/// What the commit tab remembers between two refreshes.
#[derive(Default)]
pub struct CommitTab {
    pub status: Status,
    /// The choices of the user. A merge does not change them.
    checks: HashMap<String, bool>,
    /// The files of which only some blocks are checked, with the value true in `checks`, and files with split blocks.
    parts: HashMap<String, Choice>,
    kept: Option<Kept>,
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

    /// The choices of blocks that count now. An open operation commits complete files.
    fn active_parts(&self) -> HashMap<String, Choice> {
        if self.status.is_open() {
            return HashMap::new();
        }
        let parts = self.parts.iter().filter(|(_, choice)| choice.state().is_none());
        parts.map(|(path, choice)| (path.clone(), choice.clone())).collect()
    }

    fn new_rows(&self, tree: bool) -> Vec<CommitRow> {
        commit_rows(&self.status, &self.active_checks(), &self.active_parts(), &self.closed, tree)
    }

    /// Remembers the checks of this file, also while it is not in the list.
    fn keep_checks(&mut self, path: Option<&str>) {
        if self.kept.as_ref().map(|kept| kept.path.as_str()) != path {
            self.kept = path.map(|path| Kept { path: path.into(), checked: None, choice: None });
        }
    }

    /// Takes a new status, and returns the old one.
    fn set_status(&mut self, status: Status) -> Status {
        if let Some(kept) = &mut self.kept {
            let in_list = |status: &Status| status.entries.iter().any(|entry| entry.path == kept.path);
            match (in_list(&self.status), in_list(&status)) {
                (true, false) => {
                    (kept.checked, kept.choice) = (self.checks.remove(&kept.path), self.parts.remove(&kept.path));
                }
                (false, true) => {
                    self.checks.extend(kept.checked.take().map(|checked| (kept.path.clone(), checked)));
                    self.parts.extend(kept.choice.take().map(|choice| (kept.path.clone(), choice)));
                }
                _ => {}
            }
        }
        self.checks = status::checks(&self.checks, &status.entries);
        let has_blocks =
            |path: &str| status.entries.iter().any(|entry| entry.path == path && entry.kind.has_both_sides());
        for (path, choice) in self.parts.extract_if(|path, _| !has_blocks(path)) {
            // The user did not check the complete file.
            if choice.state().is_none() {
                self.checks.entry(path).and_modify(|checked| *checked = false);
            }
        }
        std::mem::replace(&mut self.status, status)
    }

    /// Returns the files with a choice of blocks.
    pub fn part_paths(&self) -> Vec<String> {
        let kept = self.kept.iter().filter(|kept| kept.choice.is_some()).map(|kept| &kept.path);
        self.parts.keys().chain(kept).cloned().collect()
    }

    fn choice(&self, path: &str, blocks: &[Block]) -> Choice {
        match self.parts.get(path) {
            Some(choice) => carried(choice, blocks, false),
            None => Choice::new(blocks, self.checks.get(path) == Some(&true)),
        }
    }

    /// Returns each block or row of a file that has a checkbox.
    pub fn units(&self, path: &str, blocks: &[Block]) -> Vec<Unit> {
        self.choice(path, blocks).units(blocks)
    }

    /// Changes the choice of blocks and rows of a file.
    pub fn choose<T>(&mut self, path: &str, blocks: &[Block], change: impl FnOnce(&mut Choice) -> T) -> T {
        let mut choice = self.choice(path, blocks);
        let result = change(&mut choice);
        self.keep(path, choice);
        result
    }

    /// Updates a choice after a change of the file. `edited` tells that the user made the change in the app.
    pub fn carry(&mut self, path: &str, blocks: &[Block], edited: bool) {
        if let Some(choice) = self.parts.remove(path) {
            self.keep(path, carried(&choice, blocks, edited));
        }
    }

    fn keep(&mut self, path: &str, choice: Choice) {
        self.checks.insert(path.into(), choice.state() != Some(false));
        self.parts.remove(path);
        if choice.state().is_none() || choice.is_split() {
            self.parts.insert(path.into(), choice);
        }
    }

    fn toggle(&mut self, row: usize) {
        if has_fixed_files(&self.status) {
            return;
        }
        let Some(row) = self.rows.get(row) else { return };
        let on = row.check != Check::On;
        let entries = self.status.entries.iter();
        let keys: Vec<String> = match row.group {
            true => entries.filter(|entry| in_group(&row.key, entry)).map(status::key).collect(),
            false => vec![row.key.to_string()],
        };
        for key in keys {
            if let Some(mut choice) = self.parts.remove(&key) {
                choice.set_all(on);
                self.keep(&key, choice);
            }
            self.checks.insert(key, on);
        }
    }

    fn entry(&self, row: usize) -> Option<&Entry> {
        let row = self.rows.get(row).filter(|row| !row.group)?;
        self.status.entries.iter().find(|entry| status::key(entry) == row.key.as_str())
    }

    /// Tells if there is something to commit. A merge can keep all files as they are.
    fn has_content(&self) -> bool {
        self.status.operation == Operation::Merge || !self.checked().is_empty()
    }

    fn selection(&self) -> Selected {
        let mut parts = self.active_parts();
        let files = self.checked().into_iter().map(|entry| (entry.path.clone(), parts.remove(&entry.path)));
        Selected {
            files: files.collect(),
            operation: self.status.operation,
            conflicts: self.status.entries.iter().any(|entry| entry.kind == Kind::Conflicted),
        }
    }

    /// Returns the choice of a file if only some of its blocks are checked.
    pub fn choice_of(&self, path: &str) -> Option<Choice> {
        self.active_parts().remove(path)
    }

    fn checked(&self) -> Vec<Entry> {
        let checks = self.active_checks();
        self.status.entries.iter().filter(|entry| checks[&status::key(entry)]).cloned().collect()
    }
}

/// What a commit takes.
struct Selected {
    /// The checked files, with the choice if only some blocks are checked.
    files: BTreeMap<String, Option<Choice>>,
    operation: Operation,
    conflicts: bool,
}

impl Selected {
    /// Tells what is different now, and not only because of the edit of one file.
    fn surprise(&self, now: &Selected, edited: &str) -> Option<String> {
        if (self.operation, self.conflicts) != (now.operation, now.conflicts) {
            return Some("The state of the repository changed. Look at the Commit tab again.".into());
        }
        let is_new = |path: &&String| match (self.files.get(*path), now.files.get(*path)) {
            // An edit can make the only change of its file, or remove it.
            (old, new) if *path == edited => old.cloned().flatten() != new.cloned().flatten(),
            (old, new) => old != new,
        };
        let path = self.files.keys().chain(now.files.keys()).find(is_new)?;
        Some(format!("The changes of {path} are different now. Look at the checkboxes again."))
    }
}

/// In a completely checked file, new blocks are checked too.
fn carried(choice: &Choice, blocks: &[Block], edited: bool) -> Choice {
    let mut now = choice.carry(blocks, edited);
    if choice.state() == Some(true) {
        now.set_all(true);
    }
    now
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
        && (matches!(status.operation, Operation::Merge | Operation::Rebase)
            || status.operation_files.contains(&entry.path))
}

/// The name of an operation that the app can finish, for the buttons.
fn operation_name(status: &Status) -> &'static str {
    match status.operation {
        _ if !has_fixed_files(status) => "",
        Operation::Merge => "Merge",
        Operation::Rebase => "Rebase",
        Operation::CherryPick => "Cherry-Pick",
        _ => "Revert",
    }
}

/// Explains why a commit is limited now. The second value is true if no commit is possible.
fn banner(status: &Status) -> (String, bool) {
    let conflicts = status.has_conflicts();
    if let Some(rebase) = status.rebase.as_ref().filter(|_| status.can_solve()) {
        let next = if conflicts { "Select each file under Conflicts, and solve it." } else { "Select Continue." };
        // At some steps of a terminal, there is no commit.
        let subject = if rebase.subject.is_empty() { String::new() } else { format!(", {}", rebase.subject) };
        let text = format!("Rebase: commit {} of {}{subject}\n{next}", rebase.step, rebase.total);
        return (text, true);
    }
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
        ui.on_toggle(move |row| {
            app.commit.borrow_mut().toggle(row as usize);
            app.update_commit_rows();
        });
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
        let app = self.clone();
        ui.on_message_history(move |x, y| spawn(app.clone().message_history(x, y)));
        ui.on_commit_options(self.handler(|app| spawn(app.clone().commit_options())));
        ui.on_abort(self.handler(|app| spawn(app.clone().abort())));
    }

    /// Takes a new status from a refresh, and the blocks of the files with a choice of blocks.
    pub fn update_commit_tab(self: &Rc<Self>, status: Status, blocks: Vec<(String, Vec<Block>)>) {
        let (banner, blocked) = banner(&status);
        let (rebase, fixed) = (status.operation == Operation::Rebase, has_fixed_files(&status));
        let conflicts = status.entries.iter().filter(|entry| entry.kind == Kind::Conflicted);
        self.drop_solved_merges(&conflicts.map(|entry| entry.path.as_str()).collect::<Vec<_>>());
        let ui = &self.ui;
        let name = operation_name(&status).to_lowercase();
        let stash = format!(" Git stashed your other changes, and restores them after the {name}.");
        ui.set_banner(format!("{banner}{}", if fixed && status.stashed { &stash } else { "" }).into());
        ui.set_can_continue(rebase && !status.has_conflicts());
        ui.set_can_skip(status.rebase.as_ref().is_some_and(|rebase| rebase.can_skip));
        ui.set_blocked(blocked);
        ui.set_can_stash(can_stash(&status));
        ui.set_operation(operation_name(&status).into());
        ui.set_amend_enabled(status.has_commits && status.operation == Operation::None);
        let edited = self.unseen_edit();
        let was_fixed = {
            let mut tab = self.commit.borrow_mut();
            tab.keep_checks(self.edit.borrow().as_ref().map(|edit| edit.path.as_str()));
            let old = tab.set_status(status);
            blocks.iter().for_each(|(path, blocks)| tab.carry(path, blocks, edited.as_ref() == Some(path)));
            has_fixed_files(&old)
        };
        if fixed && !was_fixed && ui.get_amend() {
            self.set_amend(false);
        }
        // A commit keeps its message during a rebase.
        if fixed && !was_fixed && !rebase {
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
        if !self.ask(&format!("Abort the {name}?"), &text, &title).await || self.root() != root {
            return;
        }
        if operation == Operation::Rebase {
            self.run_rebase(&title, rebase::abort).await;
        } else {
            self.write(&title, move |git, _| pick::abort(git, operation)).await;
        }
    }

    pub fn update_commit_rows(&self) {
        self.show_blocks();
        let mut tab = self.commit.borrow_mut();
        let rows = tab.new_rows(self.ui.get_folder_tree());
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

    /// Changes the check of the block or row that `find` returns.
    pub fn choose_block(self: &Rc<Self>, find: impl Fn(&Editor) -> Option<usize> + 'static) {
        if !self.is_stale() {
            return self.flip_block(find);
        }
        let app = self.clone();
        spawn(async move {
            if app.settle_blocks().await {
                app.flip_block(find);
            }
        });
    }

    fn flip_block(&self, find: impl Fn(&Editor) -> Option<usize>) {
        let Some(i) = self.editor.borrow().as_ref().and_then(find) else { return };
        if let Some((path, blocks)) = &*self.shown_blocks.borrow() {
            let mut tab = self.commit.borrow_mut();
            let unit = tab.units(path, blocks).swap_remove(i);
            tab.choose(path, blocks, |choice| choice.flip(unit.block, unit.row));
        }
        self.update_commit_rows();
    }

    /// Selects the file in the editor again, after a click on another one.
    pub fn select_edited_file(&self) {
        let (edit, tab) = (self.edit.borrow(), self.commit.borrow());
        let row =
            edit.as_ref().and_then(|edit| tab.rows.iter().position(|row| !row.group && row.key == edit.path.as_str()));
        self.ui.set_current_change(row.map_or(-1, |row| row as i32));
    }

    /// Shows the check of each block, if the user can choose blocks in the view.
    pub fn show_blocks(&self) {
        // The lines of the blocks do not fit an edited text. The next load brings new ones.
        if self.is_stale() {
            return;
        }
        let shown = self.shown_blocks.borrow();
        let (path, blocks) = shown.as_ref().map_or(("", &[][..]), |(path, blocks)| (path, blocks));
        if let Some(editor) = &mut *self.editor.borrow_mut() {
            editor.set_blocks(&self.commit.borrow().units(path, blocks));
        }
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

    /// Shows the last messages. The one that the user selects replaces the text in the message box.
    async fn message_history(self: Rc<Self>, x: f32, y: f32) {
        let Some(messages) = self.read(Slot::MessageHistory, commit::recent_messages).await else { return };
        if messages.is_empty() {
            let none = MenuItem { enabled: false, ..item("No messages yet", "") };
            return self.menu(x, y, vec![none], false, |_, _| {});
        }
        let items = messages.iter().map(|message| item(message.lines().next().unwrap_or_default(), "")).collect();
        self.menu(x, y, items, true, move |app, i| app.ui.set_message(messages[i].as_str().into()));
    }

    /// Turns Amend off, because the last commit is another one now.
    pub fn stop_amend(self: &Rc<Self>) {
        if self.ui.get_amend() {
            self.set_amend(false);
        }
    }

    /// Turns Amend off, and gives the message of an undone commit back to the user.
    pub fn restore_message(self: &Rc<Self>, old: &str) {
        self.stop_amend();
        self.ui.set_message(joined_message(&self.ui.get_message(), old).into());
    }

    /// The message that the user typed. With Amend, the message box has another text.
    pub fn typed_message(&self) -> String {
        if self.ui.get_amend() { self.commit.borrow().typed.clone() } else { self.ui.get_message().into() }
    }

    async fn commit(self: Rc<Self>, push: bool) {
        // The commit needs the list and the blocks after the edit, but only with the changes that the user saw.
        if self.is_stale() && self.writing.borrow().is_none() {
            let edit = self.edit.borrow().as_ref().map(|edit| (edit.path.clone(), edit.choice.clone()));
            let Some((path, choice)) = edit else { return };
            let mut before = self.commit.borrow().selection();
            if choice.is_some() {
                before.files.insert(path.clone(), choice);
            }
            while self.is_stale() && self.writing.borrow().is_none() {
                // Without an edit, the user took the text on disk, and did not see it yet.
                if !self.settle_edit().await || self.edit.borrow().is_none() {
                    return;
                }
                self.clone().load_status().await;
            }
            let surprise = before.surprise(&self.commit.borrow().selection(), &path);
            if let Some(text) = surprise {
                return self.error("The commit did not start", &text).await;
            }
        }
        let (entries, parts, operation) = {
            let tab = self.commit.borrow();
            (tab.checked(), tab.active_parts(), tab.status.operation)
        };
        let (message, amend) = (self.ui.get_message().to_string(), self.ui.get_amend());
        let author = Some(self.ui.get_author().to_string()).filter(|author| !author.is_empty());
        let options = commit::Options { amend, author, sign_off: self.ui.get_sign_off() };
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
                Operation::Merge => commit::commit_merge(git, &message, options.sign_off),
                Operation::CherryPick | Operation::Revert => {
                    let paths: Vec<_> = entries.iter().map(|entry| entry.path.as_str()).collect();
                    commit::commit_operation(git, &paths, &message, options.sign_off)
                }
                _ => commit::commit(git, &entries, &parts, &message, &options),
            }
        };
        if !self.write("Commit", job).await {
            return;
        }
        self.ui.set_amend(false);
        // An operation does not use the author.
        if operation == Operation::None {
            self.ui.set_author("".into());
        }
        // The user can type the next message during a slow commit.
        if self.ui.get_message() == sent {
            self.ui.set_message("".into());
        }
        self.commit.borrow_mut().typed.clear();
        if push {
            self.push().await;
        }
    }

    fn change_menu(self: &Rc<Self>, row: usize, x: f32, y: f32) {
        let Some(entry) = self.commit.borrow().entry(row).cloned() else { return self.folder_menu(row, x, y) };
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
                    IGNORE | EXCLUDE => app.ignore(entry.path, command).await,
                    "Accept Yours" => app.accept(entry.path, Take::Yours).await,
                    "Accept Theirs" => app.accept(entry.path, Take::Theirs).await,
                    "Mark as Resolved" => app.mark_resolved(entry.path).await,
                    _ => app.revert(entry).await,
                }
            });
        });
    }

    /// The menu of a folder with unversioned files.
    fn folder_menu(self: &Rc<Self>, row: usize, x: f32, y: f32) {
        let key = self.commit.borrow().rows.get(row).map(|row| row.key.to_string()).unwrap_or_default();
        let Some(folder) = key.strip_prefix(&format!("{UNVERSIONED}/")).map(|folder| format!("{folder}/")) else {
            return;
        };
        let enabled = self.writing.borrow().is_none();
        let items = [IGNORE, EXCLUDE].map(|text| MenuItem { enabled, ..item(text, "") });
        self.menu(x, y, items.into(), false, move |app, i| {
            spawn(app.clone().ignore(folder.clone(), [IGNORE, EXCLUDE][i]));
        });
    }

    async fn ignore(self: Rc<Self>, path: String, command: &'static str) {
        let file = if command == IGNORE { ignore::File::Shared } else { ignore::File::Local };
        let name = path.clone();
        let result = self.run_write(command, move |git, _| ignore::add(git, &path, file)).await;
        if let Some(Ok(false)) = result {
            let text = format!("{name}\n\nThe new line is in the file, but a rule in another ignore file cancels it.");
            return self.error("Git does not ignore all of these files", &text).await;
        }
        self.report(command, result.map(|result| result.map(drop))).await;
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

    /// Reverts the block with its symbols at this line.
    pub async fn revert_block(self: Rc<Self>, line: usize) {
        if !self.settle_blocks().await {
            return;
        }
        let Some(i) = self.editor.borrow().as_ref().and_then(|editor| editor.arrow_at(line)) else { return };
        let shown = self.shown_blocks.borrow().as_ref().map(|(path, blocks)| (path.clone(), blocks[i].clone()));
        let Some((path, block)) = shown else { return };
        let entry = self.commit.borrow().status.entries.iter().find(|entry| entry.path == path).cloned();
        let Some(entry) = entry else { return };
        let (text, root) = (format!("{path}\n\nThis discards the change. You cannot undo it."), self.root());
        if self.ask("Revert this block?", &text, "Revert").await && self.root() == root {
            self.write("Revert", move |git, _| part::revert(git, &entry, &block)).await;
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
    use crate::diff::Hunk;

    fn entry(path: &str, kind: Kind) -> Entry {
        Entry { path: path.into(), kind, on_disk: true }
    }

    fn rows(entries: Vec<Entry>, off: &[&str], closed: &[&str]) -> Vec<CommitRow> {
        let checks = entries.iter().map(|e| (status::key(e), !off.contains(&e.path.as_str()))).collect();
        let status = Status { entries, ..Status::default() };
        commit_rows(&status, &checks, &HashMap::new(), &closed.iter().map(|name| name.to_string()).collect(), false)
    }

    fn tree(entries: Vec<Entry>, off: &[&str], closed: &[&str]) -> Vec<CommitRow> {
        let checks = entries.iter().map(|e| (status::key(e), !off.contains(&e.path.as_str()))).collect();
        let status = Status { entries, ..Status::default() };
        commit_rows(&status, &checks, &HashMap::new(), &closed.iter().map(|name| name.to_string()).collect(), true)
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

    /// Two changed files, and the blocks of the first one.
    fn tab_with_blocks() -> (CommitTab, Vec<Block>) {
        let mut tab = CommitTab::default();
        tab.status.entries = vec![entry("src/a", Kind::Modified), entry("src/b", Kind::Modified)];
        tab.checks = status::checks(&tab.checks, &tab.status.entries);
        tab.rows = tab.new_rows(true);
        (tab, blocks(&["one", "two"]))
    }

    fn checks(tab: &CommitTab, blocks: &[Block]) -> Vec<bool> {
        tab.units("src/a", blocks).iter().map(|unit| unit.checked).collect()
    }

    fn flip(tab: &mut CommitTab, blocks: &[Block], i: usize) {
        tab.choose("src/a", blocks, |choice| choice.flip(i, None));
    }

    fn blocks(texts: &[&str]) -> Vec<Block> {
        let hunk = Hunk { old_start: 1, old_lines: 0, new_start: 2, new_lines: 1 };
        texts.iter().map(|text| Block { hunk, lines: text.as_bytes().to_vec() }).collect()
    }

    fn check_of(tab: &CommitTab, name: &str) -> Check {
        tab.new_rows(true).iter().find(|row| row.name == name).unwrap().check
    }

    #[test]
    fn a_file_with_some_blocks_has_a_dash() {
        let (mut tab, blocks) = tab_with_blocks();
        flip(&mut tab, &blocks, 0);
        assert_eq!(checks(&tab, &blocks), [false, true]);
        assert_eq!([CHANGES, "src", "a", "b"].map(|name| check_of(&tab, name)), {
            [Check::Mixed, Check::Mixed, Check::Mixed, Check::On]
        });
        assert_eq!(tab.new_rows(true)[0].count, 2);
        assert_eq!(tab.checked().len(), 2);
        // The other block completes the file again.
        flip(&mut tab, &blocks, 0);
        assert_eq!((check_of(&tab, "a"), check_of(&tab, CHANGES)), (Check::On, Check::On));
        assert!(tab.parts.is_empty());
    }

    #[test]
    fn a_click_on_a_dash_checks_all_blocks() {
        // A click on the file, and a click on its group.
        for row in [2, 0] {
            let (mut tab, blocks) = tab_with_blocks();
            flip(&mut tab, &blocks, 1);
            for (check, all) in [(Check::On, true), (Check::Off, false)] {
                tab.rows = tab.new_rows(true);
                tab.toggle(row);
                assert_eq!((check_of(&tab, "a"), checks(&tab, &blocks)), (check, vec![all; 2]));
            }
        }
    }

    #[test]
    fn a_choice_without_a_checked_block_clears_the_file() {
        let (mut tab, blocks) = tab_with_blocks();
        flip(&mut tab, &blocks, 0);
        flip(&mut tab, &blocks, 1);
        assert_eq!((check_of(&tab, "a"), tab.parts.len()), (Check::Off, 0));
        // From a file without a check, one click checks one block.
        flip(&mut tab, &blocks, 1);
        assert_eq!((check_of(&tab, "a"), checks(&tab, &blocks)), (Check::Mixed, vec![false, true]));
    }

    #[test]
    fn a_refresh_keeps_the_choice_only_for_blocks_that_are_left() {
        let (mut tab, old) = tab_with_blocks();
        flip(&mut tab, &old, 0);
        let now = blocks(&["new", "two", "one"]);
        tab.carry("src/a", &now, false);
        assert_eq!(checks(&tab, &now), [false, true, false]);
        tab.carry("src/a", &blocks(&["new", "one"]), false);
        assert_eq!((check_of(&tab, "a"), tab.parts.len()), (Check::Off, 0));

        // Another program deletes the file. The commit must not contain more than the user saw.
        flip(&mut tab, &old, 0);
        let mut status = tab.status.clone();
        status.entries[0].kind = Kind::Deleted;
        tab.set_status(status);
        assert_eq!((check_of(&tab, "a"), tab.parts.len()), (Check::Off, 0));
    }

    /// One block for each place: the first committed line, and the number of old and new lines.
    fn blocks_at(places: &[(usize, usize, usize)], text: &str) -> Vec<Block> {
        let block = |(old_start, old_lines, new_lines): &(usize, usize, usize)| Block {
            hunk: Hunk { old_start: *old_start, old_lines: *old_lines, new_start: 1, new_lines: *new_lines },
            lines: format!(
                "{}{}",
                format!("-{old_start}\n").repeat(*old_lines),
                format!("+{text}\n").repeat(*new_lines)
            )
            .into_bytes(),
        };
        places.iter().map(block).collect()
    }

    #[test]
    fn an_edit_in_the_app_keeps_the_check_of_its_block() {
        // The block at line 5 is checked, the one at line 8 is not, and the new lines below line 20 are checked.
        let old = blocks_at(&[(5, 2, 2), (8, 1, 1), (20, 0, 1)], "old");
        let after = |places: &[_], edited| {
            let (mut tab, _) = tab_with_blocks();
            flip(&mut tab, &old, 1);
            let now = blocks_at(places, "new");
            tab.carry("src/a", &now, edited);
            checks(&tab, &now)
        };
        let same = [(5, 2, 2), (8, 1, 1), (20, 0, 1)];
        assert_eq!(after(&same, true), [true, false, true]);
        assert_eq!(after(&same, false), [false; 3]);
        // One block became two, one grew, and one is new.
        assert_eq!(
            after(&[(5, 1, 1), (6, 0, 1), (8, 2, 1), (14, 1, 1), (20, 1, 4)], true),
            [true, true, false, false, true]
        );
        // A checked and an unchecked block became one.
        assert_eq!(after(&[(5, 4, 4), (20, 0, 2)], true), [false, true]);
    }

    /// Takes the first file out of the list, and puts it back.
    fn leave_and_return(tab: &mut CommitTab) {
        let (with, mut without) = (tab.status.clone(), tab.status.clone());
        without.entries.remove(0);
        tab.set_status(without);
        tab.set_status(with);
    }

    #[test]
    fn a_file_in_the_editor_keeps_its_checks() {
        let (mut tab, blocks) = tab_with_blocks();
        tab.keep_checks(Some("src/a"));
        flip(&mut tab, &blocks, 0);
        leave_and_return(&mut tab);
        assert_eq!((check_of(&tab, "a"), checks(&tab, &blocks)), (Check::Mixed, vec![false, true]));
        flip(&mut tab, &blocks, 1);
        leave_and_return(&mut tab);
        assert_eq!(check_of(&tab, "a"), Check::Off);
        // Another file is in the editor now.
        tab.keep_checks(None);
        leave_and_return(&mut tab);
        assert_eq!(check_of(&tab, "a"), Check::On);
    }

    #[test]
    fn a_refresh_loads_the_blocks_of_a_file_that_can_come_back() {
        let (mut tab, blocks) = tab_with_blocks();
        tab.keep_checks(Some("src/a"));
        flip(&mut tab, &blocks, 0);
        let mut without = tab.status.clone();
        without.entries.remove(0);
        tab.set_status(without);
        assert_eq!(tab.part_paths(), ["src/a"]);
    }

    #[test]
    fn a_commit_after_an_edit_has_no_surprise() {
        let (mut tab, blocks) = tab_with_blocks();
        let all = tab.selection();
        let others: Vec<_> = all.files.keys().filter(|path| *path != "src/a").cloned().collect();
        flip(&mut tab, &blocks, 0);
        let some = tab.selection();
        assert_eq!(some.surprise(&tab.selection(), "src/a"), None);
        // The blocks of the edited file changed.
        flip(&mut tab, &blocks, 1);
        assert!(some.surprise(&tab.selection(), "src/a").unwrap().contains("src/a"));
        // The edit removed the only change of a checked file, or made one.
        assert_eq!(all.surprise(&tab.selection(), "src/a"), None);
        assert_eq!(tab.selection().surprise(&all, "src/a"), None);
        // The same in another file
        assert!(all.surprise(&tab.selection(), &others[0]).is_some());
        assert!(tab.selection().surprise(&all, &others[0]).is_some());
        tab.status.operation = Operation::Merge;
        assert!(some.surprise(&tab.selection(), "src/a").unwrap().contains("repository"));
    }

    #[test]
    fn a_click_on_the_file_keeps_the_split() {
        let (mut tab, _) = tab_with_blocks();
        let hunk = Hunk { old_start: 1, old_lines: 0, new_start: 2, new_lines: 2 };
        let blocks = vec![Block { hunk, lines: b"+one\n+two\n".to_vec() }];
        assert!(tab.choose("src/a", &blocks, |choice| choice.include(&blocks, &[(0, 1)])));
        assert_eq!((check_of(&tab, "a"), checks(&tab, &blocks)), (Check::Mixed, vec![false, true]));
        for (check, on) in [(Check::On, true), (Check::Off, false)] {
            tab.rows = tab.new_rows(true);
            tab.toggle(2);
            assert_eq!((check_of(&tab, "a"), checks(&tab, &blocks)), (check, vec![on; 2]));
            assert!(tab.active_parts().is_empty());
        }
    }

    #[test]
    fn a_new_block_in_a_checked_file_is_checked() {
        let (mut tab, _) = tab_with_blocks();
        let hunk = Hunk { old_start: 1, old_lines: 0, new_start: 2, new_lines: 2 };
        let mut blocks = vec![Block { hunk, lines: b"+one\n+two\n".to_vec() }];
        tab.choose("src/a", &blocks, |choice| choice.include(&blocks, &[(0, 0), (0, 1)]));
        blocks.push(Block { hunk, lines: b"+new\n".to_vec() });
        tab.carry("src/a", &blocks, false);
        assert_eq!((check_of(&tab, "a"), checks(&tab, &blocks)), (Check::On, vec![true; 3]));
    }

    #[test]
    fn an_open_operation_does_not_use_the_choice_of_blocks() {
        let (mut tab, blocks) = tab_with_blocks();
        flip(&mut tab, &blocks, 0);
        for operation in [Operation::Merge, Operation::Rebase] {
            tab.status.operation = operation;
            assert_eq!(check_of(&tab, "a"), Check::On);
        }
        tab.status.operation = Operation::None;
        assert_eq!(check_of(&tab, "a"), Check::Mixed);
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
        let rebase = |kinds: &[Kind]| {
            let entries = kinds.iter().map(|kind| entry("a", kind.clone())).collect();
            let rebase = Some(status::Rebase { step: 1, total: 3, subject: "Add discounts".into(), can_skip: true });
            banner(&Status { operation: Operation::Rebase, rebase, entries, ..Status::default() })
        };
        let step = "Rebase: commit 1 of 3, Add discounts\n";
        assert_eq!(rebase(&conflict), (format!("{step}{solve}"), true));
        assert_eq!(rebase(&changed), (format!("{step}Select Continue."), true));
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
        let ignore = [(IGNORE, true), (EXCLUDE, true)];
        assert_eq!(menu(Some(Kind::Unversioned), false), [&ignore[..], &both(false)].concat());
        assert_eq!(menu(Some(Kind::Modified), false), [&[("Revert...", true)][..], &both(true)].concat());
        assert_eq!(menu(Some(Kind::Added), false), [&[("Revert...", true)][..], &both(false)].concat());
        let off = [(HISTORY, true), (ANNOTATE, false)];
        assert_eq!(menu(Some(Kind::Deleted), false), [&[("Revert...", true)][..], &off].concat());
        let solve = [("Mark as Resolved", true), ("Accept Yours", true), ("Accept Theirs", true)];
        assert_eq!(menu(Some(Kind::Conflicted), true), [&solve[..], &off].concat());
        assert_eq!(menu(Some(Kind::Conflicted), false), [&solve[..1], &off].concat());
    }
}
