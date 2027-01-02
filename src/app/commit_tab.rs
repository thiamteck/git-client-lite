//! The list of changed files, the message, and the commit buttons.

use super::lists::{MOVE, Moved};
use super::patches::{self, Source};
use super::view::View;
use super::{App, Check, CommitRow, DropRange, MenuItem, Slot, item, spawn};
use crate::commit;
use crate::diff::{Block, FileBlocks, Hunk};
use crate::editor::Editor;
use crate::files;
use crate::git::GitError;
use crate::ignore;
use crate::lists::{CONFLICTS, Lists, UNVERSIONED};
use crate::merge::Take;
use crate::part::{self, Choice, Unit, has_parts};
use crate::pick;
use crate::rebase;
use crate::status::{self, Entry, Kind, Operation, Status};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

/// Returns the groups of a file. Only a file with blocks in several changelists has more than one.
fn groups_of<'a>(entry: &Entry, lists: &'a Lists) -> Vec<&'a str> {
    match entry.kind {
        Kind::Conflicted => vec![CONFLICTS],
        Kind::Unversioned => vec![UNVERSIONED],
        _ => lists.lists_of(&entry.path),
    }
}

/// Returns the path of a row, and its list if the file has blocks in several lists.
fn split_key(key: &str) -> (&str, Option<&str>) {
    key.split_once('\n').map_or((key, None), |(path, list)| (path, Some(list)))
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

/// Tells if a path is in the folder of this key, such as `Changes` or `Changes`, a line end, and `src/ui`. The name of a
/// changelist can have a slash, but no line end.
fn in_folder(key: &str, path: &str) -> bool {
    split_key(key).1.is_none_or(|folder| path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/')))
}

fn check_of(state: Option<bool>) -> Check {
    match state {
        Some(true) => Check::On,
        Some(false) => Check::Off,
        None => Check::Mixed,
    }
}

/// A file in a group, with its blocks that are in this group if the file has blocks in several lists.
struct InGroup<'a> {
    entry: &'a Entry,
    check: Check,
    blocks: Option<(usize, usize)>,
}

/// Puts the files into their groups.
fn grouped<'a>(
    status: &'a Status,
    checks: &HashMap<String, bool>,
    parts: &HashMap<String, Choice>,
    lists: &'a Lists,
) -> HashMap<&'a str, Vec<InGroup<'a>>> {
    let mut groups: HashMap<&str, Vec<InGroup>> = HashMap::new();
    for entry in &status.entries {
        let key = status::key(entry);
        let (names, choice) = (groups_of(entry, lists), parts.get(&key));
        let split = choice.filter(|_| names.len() > 1).map(|choice| {
            let of_blocks = lists.block_lists(&entry.path, &choice.blocks());
            (choice, of_blocks)
        });
        for name in names {
            let (check, blocks) = match &split {
                Some((choice, of_blocks)) => {
                    let count = of_blocks.iter().filter(|list| **list == name).count();
                    (check_of(choice.state_of(|i| of_blocks[i] == name)), Some((count, of_blocks.len())))
                }
                _ if checks.get(&key) != Some(&true) => (Check::Off, None),
                None => (check_of(choice.map_or(Some(true), Choice::state)), None),
            };
            groups.entry(name).or_default().push(InGroup { entry, check, blocks });
        }
    }
    groups
}

/// Builds the visible rows. `parts` has the choices of blocks, and `closed` has the keys of the closed groups and
/// folders.
pub fn commit_rows(
    status: &Status,
    checks: &HashMap<String, bool>,
    parts: &HashMap<String, Choice>,
    lists: &Lists,
    closed: &HashSet<String>,
    tree: bool,
) -> Vec<CommitRow> {
    let mut groups = grouped(status, checks, parts, lists);
    let mut rows = vec![];
    for name in [vec![CONFLICTS], lists.names(), vec![UNVERSIONED]].concat() {
        let entries = groups.remove(name).unwrap_or_default();
        let is_list = name != CONFLICTS && name != UNVERSIONED;
        // The user can activate or delete an empty list.
        if entries.is_empty() && (!is_list || lists.is_single()) {
            continue;
        }
        // The number of files that are not off, of files that are on, and of all files, for each folder.
        // The empty path is the group.
        let mut counts: HashMap<&str, [usize; 3]> = HashMap::from([("", [0; 3])]);
        for InGroup { entry, check, .. } in &entries {
            let folders = entry.path.match_indices('/').map(|(end, _)| &entry.path[..end]);
            for folder in folders.chain([""]) {
                let count = counts.entry(folder).or_default();
                count[0] += (*check != Check::Off) as usize;
                count[1] += (*check == Check::On) as usize;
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
        let title = if is_list && !lists.is_single() && lists.active() == name { " (active)" } else { "" };
        rows.push(group(name.into(), &format!("{name}{title}"), "", 0, open));
        if !open {
            continue;
        }
        let by_path: HashMap<&str, &InGroup> = entries.iter().map(|file| (file.entry.path.as_str(), file)).collect();
        let paths: Vec<&str> = entries.iter().map(|file| file.entry.path.as_str()).collect();
        for row in files::change_rows(&paths, tree, &|folder| closed.contains(&format!("{name}\n{folder}"))) {
            if row.folder {
                rows.push(group(format!("{name}\n{}", row.path), &row.name, &row.path, row.depth + 1, row.open));
                continue;
            }
            let InGroup { entry, check, blocks } = by_path[row.path.as_str()];
            let key = status::key(entry);
            let detail = blocks.map(|(count, all)| format!("{count} of {all} blocks"));
            let folder = Some(folder_of(&row.path)).filter(|folder| !tree && !folder.is_empty());
            rows.push(CommitRow {
                group: false,
                key: if blocks.is_some() { format!("{key}\n{name}") } else { key }.into(),
                name: row.name.into(),
                folder: [folder, detail].into_iter().flatten().collect::<Vec<_>>().join("   ").into(),
                kind: color(&entry.kind),
                check: *check,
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
    /// The files of which only some blocks are checked, with the value true in `checks`, files with split blocks, and
    /// files with blocks in several changelists.
    parts: HashMap<String, Choice>,
    pub lists: Lists,
    /// The groups during an open operation. Git then decides what the commit contains.
    no_lists: Lists,
    /// The lists at the start of a commit that the tab did not see yet.
    pub committing: Option<Lists>,
    kept: Option<Kept>,
    closed: HashSet<String>,
    rows: Vec<CommitRow>,
    /// The files that the user drags, each with its list. A refresh can change the rows in the meantime.
    dragged: Vec<(String, String)>,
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

    /// The choices of blocks for a commit. A block that appears in a split file now has no list yet, so the commit
    /// never takes the complete file.
    fn commit_parts(&self) -> HashMap<String, Choice> {
        let mut parts = self.active_parts();
        let split = self
            .parts
            .iter()
            .filter(|(path, choice)| self.shown_lists().is_split(path) && choice.state() == Some(true));
        parts.extend(split.map(|(path, choice)| (path.clone(), choice.clone())));
        parts
    }

    /// Returns the blocks of this row, or nothing for the complete file.
    fn blocks_of_row(&self, path: &str, list: Option<&str>) -> Result<Option<Vec<Block>>, String> {
        let Some(list) = list.filter(|_| self.shown_lists().is_split(path)) else { return Ok(None) };
        let Some(choice) = self.parts.get(path) else {
            return Err(format!(
                "{path}\n\nThe app does not know the blocks of this file yet. Press F5, and try again."
            ));
        };
        let blocks = choice.blocks();
        Ok(Some(self.blocks_in(path, &blocks, list).into_iter().map(|i| blocks[i].clone()).collect()))
    }

    /// Returns what a commit takes now.
    pub fn for_commit(&self) -> (Vec<Entry>, HashMap<String, Choice>) {
        (self.checked(), self.commit_parts())
    }

    /// Returns the files of some rows, and for a file with blocks in several lists, its blocks in the list of the row.
    pub fn of_rows(&self, files: &[(String, String)]) -> Result<(Vec<Entry>, HashMap<String, Choice>), String> {
        let (mut entries, mut parts) = (vec![], HashMap::new());
        for entry in &self.status.entries {
            let key = status::key(entry);
            let Some((_, list)) = files.iter().find(|(file, _)| *file == key) else { continue };
            entries.push(entry.clone());
            if self.blocks_of_row(&key, Some(list))?.is_some() {
                let mut choice = self.parts[&key].clone();
                choice.set_all(false);
                choice.set_blocks(&self.blocks_in(&key, &choice.blocks(), list), true);
                parts.insert(key, choice);
            }
        }
        Ok((entries, parts))
    }

    /// The lists that the user sees now.
    pub fn shown_lists(&self) -> &Lists {
        if self.status.is_open() { &self.no_lists } else { &self.lists }
    }

    fn new_rows(&self, tree: bool) -> Vec<CommitRow> {
        let none = HashMap::new();
        let parts = if self.status.is_open() { &none } else { &self.parts };
        commit_rows(&self.status, &self.active_checks(), parts, self.shown_lists(), &self.closed, tree)
    }

    /// Returns the files that can be in a list. A file in the editor keeps its list while it has no change.
    pub fn changed_paths(&self) -> Vec<String> {
        let kept = self.kept.iter().map(|kept| &kept.path).filter(|path| self.lists.knows(path));
        let entries = self.status.entries.iter().filter(|entry| entry.kind != Kind::Unversioned);
        entries.map(|entry| &entry.path).chain(kept).cloned().collect()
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
        let old = std::mem::take(&mut self.checks);
        self.checks = status::checks(&old, &status.entries);
        let has_blocks =
            |path: &str| status.entries.iter().any(|entry| entry.path == path && entry.kind.has_both_sides());
        for (path, choice) in self.parts.extract_if(|path, _| !has_blocks(path)) {
            // The user did not check the complete file.
            if choice.state().is_none() {
                self.checks.entry(path).and_modify(|checked| *checked = false);
            }
        }
        let old_status = std::mem::replace(&mut self.status, status);
        if self.status.is_open() {
            // The app can start during an operation. Only the active list is checked after it.
            for path in self.status.entries.iter().map(|entry| &entry.path).filter(|path| !old.contains_key(*path)) {
                if self.lists.knows(path) && !self.lists.lists_of(path).contains(&self.lists.active()) {
                    self.checks.insert(path.clone(), false);
                }
            }
            return old_status;
        }
        let changed = self.changed_paths();
        self.lists.update(changed.iter().map(String::as_str));
        for entry in self.status.entries.iter().filter(|entry| entry.kind != Kind::Unversioned) {
            let path = &entry.path;
            let is_split = self.lists.is_split(path);
            if is_split && !entry.kind.has_both_sides() {
                self.lists.join(path);
                self.checks.insert(path.clone(), false);
            } else if is_split && !self.parts.contains_key(path)
                || !old.contains_key(path) && !self.lists.lists_of(path).contains(&self.lists.active())
            {
                // The blocks of a split file come later, and only the active list is checked at the start.
                self.checks.insert(path.clone(), false);
            }
        }
        old_status
    }

    /// Removes the lists that a commit emptied.
    fn finish_commit(&mut self) {
        if let Some(before) = self.committing.take().filter(|_| !self.status.is_open()) {
            // The file in the editor is in the commit too.
            let changed = self.status.entries.iter().filter(|entry| entry.kind != Kind::Unversioned);
            self.lists.update(changed.map(|entry| entry.path.as_str()));
            self.lists.drop_emptied(&before);
        }
    }

    /// Returns the files with a choice of blocks.
    pub fn part_paths(&self) -> Vec<String> {
        let kept = self.kept.iter().filter(|kept| kept.choice.is_some()).map(|kept| &kept.path);
        self.parts.keys().chain(kept).cloned().collect()
    }

    /// Returns the blocks of a split file that are in this list.
    fn blocks_in(&self, path: &str, blocks: &[Block], list: &str) -> Vec<usize> {
        let lists = self.lists.block_lists(path, blocks);
        (0..blocks.len()).filter(|i| lists[*i] == list).collect()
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

    /// Returns the blocks and rows with a checkbox in the view of this list, and the blocks of the other lists.
    pub fn units_in(&self, path: &str, blocks: &[Block], list: Option<&str>) -> (Vec<Unit>, Vec<Hunk>) {
        let units = self.units(path, blocks);
        let Some(list) = list else { return (units, vec![]) };
        let mine = self.blocks_in(path, blocks, list);
        let others = (0..blocks.len()).filter(|i| !mine.contains(i)).map(|i| blocks[i].hunk).collect();
        (units.into_iter().filter(|unit| mine.contains(&unit.block)).collect(), others)
    }

    /// Changes the choice of blocks and rows of a file.
    pub fn choose<T>(&mut self, path: &str, blocks: &[Block], change: impl FnOnce(&mut Choice) -> T) -> T {
        let mut choice = self.choice(path, blocks);
        let result = change(&mut choice);
        self.keep(path, choice);
        result
    }

    /// Updates a choice after a change of the file. `edited` tells that the user made the change in the app.
    /// Returns true if blocks of several changelists are one block now.
    pub fn carry(&mut self, file: &FileBlocks, edited: bool) -> bool {
        let FileBlocks { path, base, blocks } = file;
        let old = self.parts.remove(path);
        if self.status.is_open() || !self.lists.is_split(path) {
            if let Some(choice) = old {
                self.keep(path, carried(&choice, blocks, edited));
            }
            return false;
        }
        if !has_parts(&Kind::Modified, blocks) {
            self.lists.join(path);
            self.checks.insert(path.clone(), false);
            return false;
        }
        let joined = self.lists.update_blocks(path, base, blocks);
        let mut choice = match old {
            Some(choice) => choice.carry(blocks, edited),
            None => {
                let mut choice = Choice::new(blocks, false);
                choice.set_blocks(&self.blocks_in(path, blocks, self.lists.active()), true);
                choice
            }
        };
        choice.set_blocks(&joined, false);
        self.keep(path, choice);
        !joined.is_empty()
    }

    fn keep(&mut self, path: &str, choice: Choice) {
        self.checks.insert(path.into(), choice.state() != Some(false));
        self.parts.remove(path);
        if choice.state().is_none() || choice.is_split() || self.lists.is_split(path) {
            self.parts.insert(path.into(), choice);
        }
    }

    fn toggle(&mut self, row: usize) {
        if has_fixed_files(&self.status) {
            return;
        }
        let Some(row) = self.rows.get(row) else { return };
        let on = row.check != Check::On;
        for (key, list) in match row.group {
            true => self.files_in(&row.key),
            false => {
                let (key, list) = split_key(&row.key);
                vec![(key.to_string(), list.unwrap_or_default().to_string())]
            }
        } {
            self.set_check(&key, &list, on);
        }
    }

    /// Returns the keys of all files in a group or folder, each with the name of the group.
    pub fn files_in(&self, key: &str) -> Vec<(String, String)> {
        let group = split_key(key).0;
        let entries = self.status.entries.iter().filter(|entry| in_folder(key, &entry.path));
        let entries = entries.filter(|entry| groups_of(entry, self.shown_lists()).contains(&group));
        entries.map(|entry| (status::key(entry), group.to_string())).collect()
    }

    /// Checks or unchecks a file. Of a file with blocks in several lists, it changes only the blocks in this one.
    fn set_check(&mut self, key: &str, list: &str, on: bool) {
        match self.parts.remove(key) {
            Some(mut choice) => {
                if self.shown_lists().is_split(key) {
                    choice.set_blocks(&self.blocks_in(key, &choice.blocks(), list), on);
                } else {
                    choice.set_all(on);
                }
                self.keep(key, choice);
            }
            // The blocks of a split file are not known yet.
            None if self.shown_lists().is_split(key) => {}
            None => drop(self.checks.insert(key.into(), on)),
        }
    }

    /// Checks the active list, and unchecks everything else.
    pub fn check_active(&mut self) {
        let defaults = status::checks(&HashMap::new(), &self.status.entries);
        for (key, on) in defaults {
            for list in self.lists.lists_of(&key).into_iter().map(String::from).collect::<Vec<_>>() {
                self.set_check(&key, &list, on && list == self.lists.active());
            }
        }
    }

    /// Moves files to another list, or their blocks that are in the list `from`. Only the active list is checked.
    pub fn move_files(&mut self, files: &[(String, String)], to: &str) {
        let on = self.lists.active() == to;
        for (path, from) in files {
            self.set_check(path, from, on);
            self.lists.move_file(path, from, to);
            if let Some(choice) = self.parts.remove(path) {
                self.keep(path, choice);
            }
        }
    }

    /// Moves some blocks of a file to another list.
    pub fn move_blocks(&mut self, file: &FileBlocks, chosen: &[usize], to: &str) {
        let FileBlocks { path, base, blocks } = file;
        let mut choice = self.choice(path, blocks);
        choice.set_blocks(chosen, self.lists.active() == to);
        self.lists.move_blocks(path, base, blocks, chosen, to);
        self.keep(path, choice);
    }

    fn entry(&self, row: usize) -> Option<&Entry> {
        let row = self.rows.get(row).filter(|row| !row.group)?;
        self.status.entries.iter().find(|entry| status::key(entry) == split_key(&row.key).0)
    }

    /// Remembers what the user drags. Returns false if this row cannot move.
    pub fn start_drag(&mut self, row: usize) -> bool {
        let mut files: Vec<_> = match self.rows.get(row) {
            Some(row) if row.group => match split_key(&row.key) {
                (CONFLICTS | UNVERSIONED, _) | (_, None) => vec![],
                _ => self.files_in(&row.key),
            },
            _ => self.entry(row).map(status::key).zip(self.list_of_row(row)).into_iter().collect(),
        };
        self.keep_movable(&mut files);
        self.dragged = files;
        !self.dragged.is_empty()
    }

    /// Keeps the files that are still in their list.
    fn keep_movable(&self, files: &mut Vec<(String, String)>) {
        let entries = self.status.entries.iter().filter(|entry| can_move(entry, &self.status));
        let paths: HashSet<&str> = entries.map(|entry| entry.path.as_str()).collect();
        files.retain(|(path, list)| paths.contains(path.as_str()) && self.lists.lists_of(path).contains(&&**list));
    }

    /// Returns the first and the last row of the list at this row, if the dragged files can go there.
    pub fn drop_range(&self, row: usize) -> Option<(usize, usize)> {
        let heading = self.rows.get(..=row)?.iter().rposition(|row| row.depth == 0)?;
        let name = &self.rows[heading].key;
        let can_drop = self.lists.names().contains(&name.as_str()) && self.dragged.iter().any(|(_, list)| name != list);
        let next = self.rows[row + 1..].iter().position(|row| row.depth == 0);
        can_drop.then(|| (heading, next.map_or(self.rows.len(), |next| row + 1 + next) - 1))
    }

    /// Ends the drag. Returns the files that can still move, and the target list.
    pub fn end_drag(&mut self, row: usize) -> Option<(Vec<(String, String)>, String)> {
        let target = self.drop_range(row).map(|(heading, _)| self.rows[heading].key.to_string());
        let mut files = std::mem::take(&mut self.dragged);
        self.keep_movable(&mut files);
        target.filter(|_| !files.is_empty()).map(|target| (files, target))
    }

    pub fn cancel_drag(&mut self) {
        self.dragged.clear();
    }

    /// Returns the list of a file row.
    fn list_of_row(&self, row: usize) -> Option<String> {
        let list = split_key(&self.rows.get(row)?.key).1;
        Some(list.map_or_else(|| self.lists.lists_of(&self.rows[row].key)[0].into(), String::from))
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

    pub fn checked(&self) -> Vec<Entry> {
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

/// Git decides during an open operation what the commit contains.
fn can_move(entry: &Entry, status: &Status) -> bool {
    !status.is_open() && !matches!(entry.kind, Kind::Unversioned | Kind::Conflicted)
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
            let (entry, list) = {
                let tab = app.commit.borrow();
                (tab.entry(row as usize).cloned(), tab.list_of_row(row as usize))
            };
            if let Some(Entry { path, kind, .. }) = entry {
                app.open_view(View::Worktree { path, unversioned: kind == Kind::Unversioned, list }, false);
            }
        });
        let app = self.clone();
        ui.on_change_menu(move |row, x, y| app.change_menu(row as usize, x, y));
        let app = self.clone();
        ui.on_start_drag(move |row| app.writing.borrow().is_none() && app.commit.borrow_mut().start_drag(row as usize));
        let app = self.clone();
        ui.on_drop_range(move |row| {
            let range = app.commit.borrow().drop_range(row as usize);
            range.map_or(DropRange { first: -1, last: -1 }, |(first, last)| DropRange {
                first: first as i32,
                last: last as i32,
            })
        });
        let app = self.clone();
        ui.on_end_drag(move |row| {
            let idle = app.writing.borrow().is_none();
            let moved = app.commit.borrow_mut().end_drag(row as usize).filter(|_| idle);
            if let Some((files, list)) = moved {
                let app = app.clone();
                spawn(async move { app.move_changes(&Moved::Files(files), &list).await });
            }
        });
        ui.on_cancel_drag(self.handler(|app| app.commit.borrow_mut().cancel_drag()));
        let app = self.clone();
        ui.on_commit(move |push| spawn(app.clone().commit(push)));
        let app = self.clone();
        ui.on_set_amend(move |on| app.set_amend(on));
        let app = self.clone();
        ui.on_message_history(move |x, y| spawn(app.clone().message_history(x, y)));
        ui.on_generate(self.handler(|app| spawn(app.clone().generate())));
        ui.on_stop_generate(self.handler(|app| app.stop_generate()));
        ui.on_commit_options(self.handler(|app| spawn(app.clone().commit_options())));
        ui.on_abort(self.handler(|app| spawn(app.clone().abort())));
    }

    /// Takes a new status from a refresh, and the blocks of the files with a choice of blocks.
    pub fn update_commit_tab(self: &Rc<Self>, status: Status, blocks: Vec<FileBlocks>, lists: Lists) {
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
            tab.lists = lists.clone();
            let old = tab.set_status(status);
            for file in &blocks {
                if tab.carry(file, edited.as_ref() == Some(&file.path)) {
                    self.note_joined(tab.lists.active());
                }
            }
            tab.finish_commit();
            has_fixed_files(&old)
        };
        self.save_lists(&lists);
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
        let current = current.and_then(|old| {
            let same = rows.iter().position(|row| (row.group, &row.key) == (old.group, &old.key));
            // The file can be in one more list now, or in one less.
            let path = |row: &CommitRow| split_key(&row.key).0.to_string();
            same.or_else(|| rows.iter().position(|row| !row.group && !old.group && path(row) == path(old)))
        });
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
        if let Some(FileBlocks { path, blocks, .. }) = &*self.shown_blocks.borrow() {
            let list = self.view_list(path);
            let mut tab = self.commit.borrow_mut();
            let unit = tab.units_in(path, blocks, list.as_deref()).0.swap_remove(i);
            tab.choose(path, blocks, |choice| choice.flip(unit.block, unit.row));
        }
        self.update_commit_rows();
    }

    /// Selects the file in the editor again, after a click on another one.
    pub fn select_edited_file(&self) {
        let (edit, tab) = (self.edit.borrow(), self.commit.borrow());
        let row = edit.as_ref().and_then(|edit| {
            let list = self.view_list(&edit.path);
            let is_row = |row: &CommitRow| !row.group && split_key(&row.key) == (edit.path.as_str(), list.as_deref());
            tab.rows.iter().position(is_row)
        });
        self.ui.set_current_change(row.map_or(-1, |row| row as i32));
    }

    /// Shows the check of each block, if the user can choose blocks in the view.
    pub fn show_blocks(&self) {
        // The lines of the blocks do not fit an edited text. The next load brings new ones.
        if self.is_stale() {
            return;
        }
        let shown = self.shown_blocks.borrow();
        let (path, blocks) = shown.as_ref().map_or(("", &[][..]), |file| (&file.path, &file.blocks));
        if let Some(editor) = &mut *self.editor.borrow_mut() {
            let (units, others) = self.commit.borrow().units_in(path, blocks, self.view_list(path).as_deref());
            editor.set_blocks(&units, &others);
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
            let (entries, parts) = tab.for_commit();
            (entries, parts, tab.status.operation)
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
        {
            let mut tab = self.commit.borrow_mut();
            tab.committing = Some(tab.lists.clone());
        }
        // Its answer describes changes that the next commit does not have.
        self.stop_generate();
        if !self.write("Commit", job).await {
            self.commit.borrow_mut().committing = None;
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
        let list = self.commit.borrow().list_of_row(row).filter(|_| can_move(&entry, &self.commit.borrow().status));
        commands.extend(list.iter().map(|_| (MOVE, true)));
        let can_patch = patches::can_create(&self.commit.borrow().status) && entry.kind != Kind::Conflicted;
        commands.extend([(patches::CREATE, can_patch), (patches::COPY, can_patch)]);
        let files = vec![(status::key(&entry), self.commit.borrow().list_of_row(row).unwrap_or_default())];
        let idle = self.writing.borrow().is_none();
        let items = commands.iter().map(|(text, on)| {
            // A running command blocks only the entries that change the repository.
            MenuItem { enabled: *on && (idle || [HISTORY, ANNOTATE].contains(text)), ..item(text, "") }
        });
        self.menu(x, y, items.collect(), false, move |app, i| {
            let (app, entry, command, list) = (app.clone(), entry.clone(), commands[i].0, list.clone());
            let files = files.clone();
            spawn(async move {
                match command {
                    patches::CREATE | patches::COPY => {
                        let name = entry.path.rsplit('/').next().unwrap_or_default().into();
                        app.make_patch(Source::Files(files), name, command);
                    }
                    MOVE => app.move_menu(x, y, Moved::Files(vec![(entry.path, list.unwrap_or_default())])),
                    HISTORY => app.show_history(None, entry.committed_path()),
                    ANNOTATE => app.annotate(View::Worktree { path: entry.path, unversioned: false, list }),
                    STASH => app.stash().await,
                    IGNORE | EXCLUDE => app.ignore(entry.path, command).await,
                    "Accept Yours" => app.accept(entry.path, Take::Yours).await,
                    "Accept Theirs" => app.accept(entry.path, Take::Theirs).await,
                    "Mark as Resolved" => app.mark_resolved(entry.path).await,
                    _ => app.revert(entry, list).await,
                }
            });
        });
    }

    /// The menu of a group or a folder.
    fn folder_menu(self: &Rc<Self>, row: usize, x: f32, y: f32) {
        let key = self.commit.borrow().rows.get(row).map(|row| row.key.to_string()).unwrap_or_default();
        let folder = match split_key(&key) {
            (UNVERSIONED, Some(folder)) => format!("{folder}/"),
            (CONFLICTS | UNVERSIONED, _) => return,
            (list, None) => return self.list_menu(list, x, y),
            _ => String::new(),
        };
        let files = self.commit.borrow().files_in(&key);
        let name = key.rsplit(['/', '\n']).next().unwrap_or_default().to_string();
        let (idle, status) = (self.writing.borrow().is_none(), &self.commit.borrow().status);
        let can_patch = patches::can_create(status);
        let mut commands = match folder.is_empty() {
            true => vec![(MOVE, !status.is_open())],
            false => vec![(IGNORE, true), (EXCLUDE, true)],
        };
        commands.extend([(patches::CREATE, can_patch), (patches::COPY, can_patch)]);
        let items = commands.iter().map(|(text, on)| MenuItem { enabled: *on && idle, ..item(text, "") }).collect();
        self.menu(x, y, items, false, move |app, i| match commands[i].0 {
            MOVE => app.move_menu(x, y, Moved::Files(files.clone())),
            command @ (patches::CREATE | patches::COPY) => {
                app.make_patch(Source::Files(files.clone()), name.clone(), command);
            }
            command => spawn(app.clone().ignore(folder.clone(), command)),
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

    /// Of a file with blocks in several lists, this takes back only the blocks in one list.
    async fn revert(self: Rc<Self>, entry: Entry, list: Option<String>) {
        let blocks = self.commit.borrow().blocks_of_row(&entry.path, list.as_deref());
        let blocks = match blocks {
            Ok(blocks) => blocks,
            Err(text) => return self.error("Revert failed", &text).await,
        };
        let text = match entry.kind {
            _ if blocks.is_some() => format!(
                "{}\n\nThis discards only the changes in the changelist {}. You cannot undo it.",
                entry.path,
                list.unwrap_or_default()
            ),
            Kind::Added => format!("{} becomes unversioned. The file stays on disk.", entry.path),
            _ => format!("{}\n\nThis discards all changes in the file. You cannot undo it.", entry.path),
        };
        let root = self.root();
        if self.ask("Revert the changes?", &text, "Revert").await && self.root() == root {
            let job = move |git: &_, _: &_| match &blocks {
                Some(blocks) => part::revert(git, &entry, blocks)
                    .map_err(|error| GitError { output: format!("{}: {}", entry.path, error.output), ..error }),
                None => commit::revert(git, &entry),
            };
            self.write("Revert", job).await;
        }
    }

    /// Reverts the block with its symbols at this line.
    pub async fn revert_block(self: Rc<Self>, line: usize) {
        if !self.settle_blocks().await {
            return;
        }
        let Some(i) = self.editor.borrow().as_ref().and_then(|editor| editor.arrow_at(line)) else { return };
        let shown = self.shown_blocks.borrow().as_ref().map(|file| (file.path.clone(), file.blocks[i].clone()));
        let Some((path, block)) = shown else { return };
        let entry = self.commit.borrow().status.entries.iter().find(|entry| entry.path == path).cloned();
        let Some(entry) = entry else { return };
        let (text, root) = (format!("{path}\n\nThis discards the change. You cannot undo it."), self.root());
        if self.ask("Revert this block?", &text, "Revert").await && self.root() == root {
            self.write("Revert", move |git, _| part::revert(git, &entry, &[block])).await;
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
    const CHANGES: &str = crate::lists::DEFAULT;

    fn entry(path: &str, kind: Kind) -> Entry {
        Entry { path: path.into(), kind, on_disk: true }
    }

    fn rows(entries: Vec<Entry>, off: &[&str], closed: &[&str]) -> Vec<CommitRow> {
        let checks = entries.iter().map(|e| (status::key(e), !off.contains(&e.path.as_str()))).collect();
        let status = Status { entries, ..Status::default() };
        commit_rows(
            &status,
            &checks,
            &HashMap::new(),
            &Lists::default(),
            &closed.iter().map(|name| name.to_string()).collect(),
            false,
        )
    }

    fn tree(entries: Vec<Entry>, off: &[&str], closed: &[&str]) -> Vec<CommitRow> {
        let checks = entries.iter().map(|e| (status::key(e), !off.contains(&e.path.as_str()))).collect();
        let status = Status { entries, ..Status::default() };
        commit_rows(
            &status,
            &checks,
            &HashMap::new(),
            &Lists::default(),
            &closed.iter().map(|name| name.to_string()).collect(),
            true,
        )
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

    fn file(blocks: &[Block]) -> FileBlocks {
        FileBlocks { path: "src/a".into(), base: "b".into(), blocks: blocks.to_vec() }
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
        tab.carry(&file(&now), false);
        assert_eq!(checks(&tab, &now), [false, true, false]);
        tab.carry(&file(&blocks(&["new", "one"])), false);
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
            tab.carry(&file(&now), edited);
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
        tab.carry(&file(&blocks), false);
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
        let rows = tree(entries, &[], &["Changes\nsrc"]);
        assert_eq!(names(&rows), [CHANGES, "docs", "c", "src", UNVERSIONED, "src", "new"]);
    }

    #[test]
    fn a_group_key_contains_only_its_own_files() {
        assert!(["Changes", "Changes\nsrc", "Changes\nsrc/ui"].iter().all(|key| in_folder(key, "src/ui/a")));
        assert!(["Changes\nsr", "Changes\nsrc/u"].iter().all(|key| !in_folder(key, "src/ui/a")));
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

    /// Three files in the lists "Changes", "Fix", and "Idea". The active one is "Changes".
    fn tab_with_lists() -> CommitTab {
        let mut tab = CommitTab::default();
        ["Fix", "Idea"].iter().for_each(|name| tab.lists.add(name));
        let paths = ["a", "b", "dir/c"];
        let mut entries: Vec<Entry> = paths.iter().map(|path| entry(path, Kind::Modified)).collect();
        entries.push(entry("new", Kind::Unversioned));
        tab.set_status(Status { entries, ..Status::default() });
        tab
    }

    /// The name, the check, and the number or the folder of each row.
    fn shown(tab: &mut CommitTab) -> Vec<String> {
        tab.rows = tab.new_rows(true);
        let text = |row: &CommitRow| {
            let detail = if row.group { row.count.to_string() } else { row.folder.to_string() };
            let check = match row.check {
                Check::On => "+",
                Check::Off => "-",
                Check::Mixed => "~",
            };
            format!("{check}{} {detail}", row.name).trim_end().into()
        };
        tab.rows.iter().map(text).collect()
    }

    fn files(paths: &[&str], from: &str) -> Vec<(String, String)> {
        paths.iter().map(|path| (path.to_string(), from.to_string())).collect()
    }

    #[test]
    fn shows_the_active_list_first() {
        let mut tab = tab_with_lists();
        tab.move_files(&files(&["a"], "Changes"), "Idea");
        let expected =
            ["+Changes (active) 2", "+dir 1", "+c", "+b", "-Fix 0", "-Idea 1", "-a", "-Unversioned Files 1", "-new"];
        assert_eq!(shown(&mut tab), expected);

        // Only the files of the active list are checked.
        tab.lists.activate("Idea");
        tab.check_active();
        let expected =
            ["+Idea (active) 1", "+a", "-Changes 2", "-dir 1", "-c", "-b", "-Fix 0", "-Unversioned Files 1", "-new"];
        assert_eq!(shown(&mut tab), expected);
        assert_eq!(tab.checked().len(), 1);

        // A folder moves with its files.
        let folder = tab.files_in("Changes\ndir");
        assert_eq!(folder, files(&["dir/c"], "Changes"));
        tab.move_files(&folder, "Idea");
        assert_eq!(shown(&mut tab)[..4], ["+Idea (active) 2", "+dir 1", "+c", "+a"]);
        tab.toggle(4);
        assert_eq!(tab.checked().len(), 3);
    }

    #[test]
    fn a_new_change_in_another_list_is_not_checked() {
        // At the start of the app, the lists come from the file.
        let mut tab = tab_with_lists();
        tab.move_files(&files(&["a"], "Changes"), "Fix");
        let mut next = CommitTab { lists: tab.lists.clone(), ..CommitTab::default() };
        next.set_status(tab.status.clone());
        assert!(!next.checks["a"]);
        assert!(next.checks["b"]);
    }

    #[test]
    fn a_merge_has_no_lists_and_keeps_them() {
        let mut tab = tab_with_lists();
        tab.move_files(&files(&["a"], "Changes"), "Fix");
        let (status, lists) = (tab.status.clone(), tab.lists.clone());
        let merge = Status { operation: Operation::Merge, entries: vec![entry("m", Kind::Modified)], ..status.clone() };
        tab.set_status(merge);
        assert_eq!(shown(&mut tab), ["+Changes 1", "+m"]);
        assert_eq!(tab.lists, lists);
        tab.set_status(status);
        assert_eq!(tab.lists, lists);
        assert!(!tab.checks["a"]);
    }

    #[test]
    fn a_start_during_a_merge_does_not_check_other_lists() {
        let mut tab = tab_with_lists();
        tab.move_files(&files(&["a"], "Changes"), "Fix");
        let mut next = CommitTab { lists: tab.lists.clone(), ..CommitTab::default() };
        next.set_status(Status { operation: Operation::Merge, ..tab.status.clone() });
        assert_eq!(shown(&mut next)[0], "+Changes 3");
        next.set_status(tab.status.clone());
        assert_eq!((next.checks["a"], next.checks["b"]), (false, true));
    }

    #[test]
    fn a_commit_removes_a_list_while_its_file_is_open() {
        let mut tab = tab_with_lists();
        tab.move_files(&files(&["a"], "Changes"), "Fix");
        tab.keep_checks(Some("a"));
        tab.committing = Some(tab.lists.clone());
        let entries = vec![entry("b", Kind::Modified)];
        tab.set_status(Status { entries, ..Status::default() });
        tab.finish_commit();
        assert_eq!(tab.lists.names(), ["Changes", "Idea"]);
    }

    #[test]
    fn a_commit_during_a_rebase_keeps_the_lists() {
        let mut tab = tab_with_lists();
        tab.move_files(&files(&["a"], "Changes"), "Fix");
        let lists = tab.lists.clone();
        tab.committing = Some(lists.clone());
        // Git stashed the other files, and restores them after the rebase.
        tab.set_status(Status { operation: Operation::Rebase, ..Status::default() });
        tab.finish_commit();
        assert_eq!(tab.lists, lists);
    }

    #[test]
    fn a_revert_needs_the_blocks_of_a_file_in_two_lists() {
        let (mut tab, file) = tab_with_split();
        assert_eq!(tab.blocks_of_row("a", Some("Fix")), Ok(Some(vec![file.blocks[1].clone()])));
        assert_eq!(tab.blocks_of_row("b", Some("Changes")), Ok(None));
        tab.parts.clear();
        assert!(tab.blocks_of_row("a", Some("Fix")).is_err());
    }

    #[test]
    fn a_patch_of_a_row_ignores_the_checks() {
        let (mut tab, file) = tab_with_split();
        for list in ["Changes", "Fix"] {
            tab.set_check("a", list, list == "Changes");
        }
        let (entries, parts) = tab.of_rows(&files(&["a"], "Fix")).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(parts["a"].select(&file.blocks), Some(vec![file.blocks[1].clone()]));
        let (_, parts) = tab.of_rows(&files(&["b"], "Changes")).unwrap();
        assert!(parts.is_empty());
        tab.parts.clear();
        assert!(tab.of_rows(&files(&["a"], "Fix")).is_err());
    }

    #[test]
    fn drags_a_file_and_a_folder() {
        let mut tab = tab_with_lists();
        tab.move_files(&files(&["b"], "Changes"), "Fix");
        tab.status.entries.push(entry("dir/d", Kind::Added));
        tab.status.entries.push(entry("dir/e", Kind::Modified));
        tab.lists.move_file("dir/e", "Changes", "Fix");
        let rows = ["-Changes (active) 3", "-dir 2", "-c", "-d", "+a"];
        let names = |tab: &mut CommitTab| shown(tab).iter().map(|row| row[1..].to_string()).collect::<Vec<_>>();
        assert_eq!(names(&mut tab)[..5], rows.map(|row| row[1..].to_string()));
        assert!(tab.start_drag(1));
        assert_eq!(tab.end_drag(5), Some((files(&["dir/c", "dir/d"], "Changes"), "Fix".into())));
        assert!(tab.start_drag(4));
        assert_eq!(tab.end_drag(5), Some((files(&["a"], "Changes"), "Fix".into())));
        // The end of a drag forgets its files.
        assert_eq!(tab.end_drag(5), None);
        assert!(tab.start_drag(4));
        tab.cancel_drag();
        assert_eq!((tab.drop_range(5), tab.end_drag(5)), (None, None));
    }

    #[test]
    fn a_large_folder_moves_without_a_pause() {
        let mut tab = tab_with_lists();
        tab.status.entries.extend((0..20_000).map(|i| entry(&format!("dir/{i}"), Kind::Modified)));
        shown(&mut tab);
        let start = std::time::Instant::now();
        assert!(tab.start_drag(1));
        // This takes 1 to 2 seconds. A comparison of each file with each other file takes more than 10.
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
        assert_eq!(tab.dragged.len(), 20_001);
    }

    #[test]
    fn some_rows_do_not_move() {
        let mut tab = tab_with_lists();
        tab.status.entries.push(entry("more/new", Kind::Unversioned));
        let rows = shown(&mut tab);
        let can_start = |tab: &mut CommitTab| -> Vec<String> {
            let can = (0..rows.len() + 1).filter(|row| tab.start_drag(*row)).collect::<Vec<_>>();
            can.into_iter().map(|row| tab.rows[row].name.to_string()).collect()
        };
        assert_eq!(rows.len(), 11, "{rows:?}");
        assert_eq!(can_start(&mut tab), ["dir", "c", "a", "b"]);
        tab.status.operation = Operation::Merge;
        tab.rows = tab.new_rows(true);
        assert_eq!(can_start(&mut tab), [""; 0]);
        // A stash can leave a conflict without an operation.
        tab.status.operation = Operation::None;
        tab.status.entries.push(entry("bad", Kind::Conflicted));
        tab.rows = tab.new_rows(true);
        assert_eq!(can_start(&mut tab), [""; 0]);
    }

    #[test]
    fn a_drop_needs_another_list() {
        let mut tab = tab_with_lists();
        tab.move_files(&files(&["b"], "Changes"), "Fix");
        let rows = shown(&mut tab);
        let names = ["Changes (active)", "dir", "c", "a", "Fix", "b", "Idea", "Unversioned Files", "new"];
        assert!(rows.iter().zip(names).all(|(row, name)| row[1..].starts_with(name)), "{rows:?}");
        assert!(tab.start_drag(3));
        let ranges = (0..10).map(|row| tab.drop_range(row)).collect::<Vec<_>>();
        let (none, fix, idea) = (None, Some((4, 5)), Some((6, 6)));
        assert_eq!(ranges, [none, none, none, none, fix, fix, idea, none, none, none]);
        // A drop without a target moves nothing.
        assert_eq!(tab.end_drag(0), None);
        tab.closed.insert("Fix".into());
        shown(&mut tab);
        assert!(tab.start_drag(3));
        assert_eq!(tab.drop_range(4), Some((4, 4)));
        assert_eq!(tab.end_drag(4).unwrap().1, "Fix");
    }

    #[test]
    fn a_refresh_during_a_drag() {
        let mut tab = tab_with_lists();
        shown(&mut tab);
        // The heading of "Changes" has no folder, so take the files of the list.
        tab.dragged = tab.files_in("Changes");
        assert_eq!(tab.dragged.len(), 3);
        tab.lists.move_file("b", "Changes", "Idea");
        tab.status.entries.retain(|entry| entry.path != "dir/c");
        let rows = shown(&mut tab);
        assert!(rows[2].contains("Fix"), "{rows:?}");
        assert_eq!(tab.end_drag(2), Some((files(&["a"], "Changes"), "Fix".into())));
        assert!(tab.start_drag(1));
        tab.status.entries.clear();
        shown(&mut tab);
        assert_eq!(tab.end_drag(1), None);
        // An operation started in a terminal.
        let mut tab = tab_with_lists();
        shown(&mut tab);
        assert!(tab.start_drag(1));
        tab.status.operation = Operation::Rebase;
        assert_eq!(tab.end_drag(5), None);
    }

    #[test]
    fn a_drag_moves_only_the_blocks_of_its_row() {
        let (mut tab, _) = tab_with_split();
        shown(&mut tab);
        // The second block goes back to the others.
        assert!(tab.start_drag(6));
        let (moved, to) = tab.end_drag(0).unwrap();
        assert_eq!((&moved, to.as_str()), (&files(&["a"], "Fix"), "Changes"));
        tab.move_files(&moved, &to);
        assert!(!tab.lists.is_split("a"));
        let (mut tab, _) = tab_with_split();
        shown(&mut tab);
        assert!(tab.start_drag(3));
        let (moved, to) = tab.end_drag(7).unwrap();
        assert_eq!((&moved, to.as_str()), (&files(&["a"], "Changes"), "Idea"));
        tab.move_files(&moved, &to);
        assert_eq!(tab.lists.lists_of("a"), ["Fix", "Idea"]);
    }

    /// The file "a" with three blocks. The second one is in the list "Fix".
    fn tab_with_split() -> (CommitTab, FileBlocks) {
        let mut tab = tab_with_lists();
        let blocks = blocks_at(&[(5, 1, 1), (10, 1, 1), (15, 1, 1)], "x");
        let file = FileBlocks { path: "a".into(), base: "b".into(), blocks };
        tab.move_blocks(&file, &[1], "Fix");
        (tab, file)
    }

    #[test]
    fn a_file_in_two_lists_has_two_rows() {
        let (mut tab, file) = tab_with_split();
        let rows = shown(&mut tab);
        assert_eq!(rows[3..7], ["+a 2 of 3 blocks", "+b", "-Fix 1", "-a 1 of 3 blocks"]);
        assert_eq!((tab.entry(3).unwrap().path.as_str(), tab.list_of_row(6).unwrap().as_str()), ("a", "Fix"));
        assert!(tab.active_parts().contains_key("a"));

        // A click changes only the blocks of its row.
        tab.toggle(6);
        assert_eq!(shown(&mut tab)[3..7], ["+a 2 of 3 blocks", "+b", "+Fix 1", "+a 1 of 3 blocks"]);
        // The commit takes all of these blocks, but no block that comes later.
        assert!(tab.active_parts().is_empty() && tab.checks["a"]);
        assert_eq!(tab.commit_parts()["a"].state(), Some(true));
        tab.toggle(3);
        assert_eq!(shown(&mut tab)[3..7], ["-a 2 of 3 blocks", "+b", "+Fix 1", "+a 1 of 3 blocks"]);

        // In the view of one list, the other blocks have no checkbox.
        let (units, others) = tab.units_in("a", &file.blocks, Some("Changes"));
        assert_eq!((units.len(), others), (2, vec![file.blocks[1].hunk]));
        tab.choose("a", &file.blocks, |choice| choice.flip(units[1].block, None));
        assert_eq!(shown(&mut tab)[3], "~a 2 of 3 blocks");

        // The last block goes back.
        tab.move_files(&files(&["a"], "Fix"), "Changes");
        assert_eq!(shown(&mut tab)[3..6], ["~a", "+b", "-Fix 0"]);
    }

    #[test]
    fn a_refresh_keeps_the_lists_of_the_blocks() {
        let (mut tab, mut file) = tab_with_split();
        // The start of the app knows only the lists.
        let mut next = CommitTab { lists: tab.lists.clone(), ..CommitTab::default() };
        next.set_status(tab.status.clone());
        assert!(!next.checks["a"]);
        next.carry(&file, false);
        assert_eq!(shown(&mut next)[3..7], ["+a 2 of 3 blocks", "+b", "-Fix 1", "-a 1 of 3 blocks"]);

        // The second and the third block became one. Nobody checked it.
        file.blocks = [&file.blocks[..1], &blocks_at(&[(10, 6, 6)], "y")].concat();
        assert!(tab.carry(&file, true));
        assert_eq!(shown(&mut tab)[3..6], ["~a", "+b", "-Fix 0"]);
        assert_eq!(tab.units("a", &file.blocks).iter().map(|unit| unit.checked).collect::<Vec<_>>(), [true, false]);

        // Another program deletes the file.
        let (mut tab, _) = tab_with_split();
        let mut status = tab.status.clone();
        status.entries[0].kind = Kind::Deleted;
        tab.set_status(status);
        assert_eq!(shown(&mut tab)[3..6], ["-a", "+b", "-Fix 0"]);
    }
}
