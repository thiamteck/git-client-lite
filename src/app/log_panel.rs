//! The branch list, the commit graph, and the details of one commit.

use super::commit_tab::{ANNOTATE, HISTORY, folder_of};
use super::view::View;
use super::{App, BranchRow, FileRow, GraphLine, LogLabel, LogRow, MenuItem, Slot, item, model, set_rows, spawn};
use crate::branches::{self, Branch};
use crate::files::{self, Row};
use crate::git::{Git, GitError};
use crate::log::{self, Change, Commit, Details, Filter, GraphRow, LabelKind, Lanes, PAGE, Scope};
use crate::tags;
use slint::{Model, ModelNotify, ModelRc, ModelTracker, Timer, TimerMode};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

/// The rows of the log. It builds a row only when the list shows it, because a log can have many thousands.
#[derive(Default)]
pub struct LogModel {
    rows: RefCell<Vec<(Commit, Option<GraphRow>)>>,
    /// A list with gaps has no graph.
    lanes: RefCell<Option<Lanes>>,
    notify: ModelNotify,
}

impl LogModel {
    fn append(&self, commits: Vec<Commit>) {
        let start = self.rows.borrow().len();
        let count = commits.len();
        let mut lanes = self.lanes.borrow_mut();
        let graph = commits.into_iter().map(|commit| {
            let row = lanes.as_mut().map(|lanes| lanes.push(&commit.hash, &commit.parents));
            (commit, row)
        });
        self.rows.borrow_mut().extend(graph);
        self.notify.row_added(start, count);
    }

    fn replace(&self, commits: Vec<Commit>, graph: bool) {
        self.rows.borrow_mut().clear();
        *self.lanes.borrow_mut() = graph.then(Lanes::default);
        self.notify.reset();
        self.append(commits);
    }

    /// Tells if the log starts with these commits, with the same labels.
    fn starts_with(&self, commits: &[Commit]) -> bool {
        let rows = self.rows.borrow();
        let same = rows.iter().zip(commits).all(|((old, _), new)| old == new);
        same && rows.len() >= commits.len() && (commits.len() == PAGE || rows.len() == commits.len())
    }

    fn hash(&self, row: usize) -> Option<String> {
        self.rows.borrow().get(row).map(|(commit, _)| commit.hash.clone())
    }

    fn commit(&self, row: usize) -> Option<Commit> {
        self.rows.borrow().get(row).map(|(commit, _)| commit.clone())
    }
}

impl Model for LogModel {
    type Data = LogRow;

    fn row_count(&self) -> usize {
        self.rows.borrow().len()
    }

    fn row_data(&self, row: usize) -> Option<LogRow> {
        let rows = self.rows.borrow();
        let (commit, graph) = rows.get(row)?;
        let color = |color: usize| (color % 8) as i32;
        let halves = graph.iter().flat_map(|graph| [(0, &graph.top), (1, &graph.bottom)]);
        let lines = halves.flat_map(|(half, lines)| {
            lines.iter().map(move |line| GraphLine {
                from: line.from as i32,
                to: line.to as i32,
                half,
                color: color(line.color),
            })
        });
        let label = |label: &log::Label| LogLabel {
            text: label.name.as_str().into(),
            kind: match label.kind {
                LabelKind::Head => 0,
                LabelKind::Local => 1,
                LabelKind::Remote => 2,
                LabelKind::Tag => 3,
            },
        };
        Some(LogRow {
            subject: commit.subject.as_str().into(),
            author: commit.author.as_str().into(),
            date: commit.date.as_str().into(),
            labels: model(commit.labels.iter().map(label).collect()),
            lane: graph.as_ref().map_or(0, |graph| graph.lane as i32),
            color: graph.as_ref().map_or(0, |graph| color(graph.color)),
            width: graph.as_ref().map_or(0, |graph| graph.width as i32),
            lines: model(lines.collect()),
        })
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

/// What the list shows.
#[derive(Clone, PartialEq)]
enum Source {
    Log(Scope, Filter),
    /// The commits that changed one file, from a start commit back.
    History {
        start: String,
        path: String,
    },
}

impl Source {
    /// Returns the commits, and for a history also the changed file of each commit.
    fn load(&self, git: &Git, skip: usize) -> Result<(Vec<Commit>, Vec<Change>), GitError> {
        match self {
            Source::Log(scope, filter) => Ok((log::load(git, scope, filter, skip)?, vec![])),
            // This has all commits, so there is no next page.
            Source::History { .. } if skip > 0 => Ok((vec![], vec![])),
            Source::History { start, path } => Ok(log::history(git, start, path)?.into_iter().unzip()),
        }
    }

    fn has_graph(&self) -> bool {
        matches!(self, Source::Log(_, filter) if filter.is_empty())
    }
}

/// What a row of the branch list stands for.
#[derive(Clone)]
pub enum Target {
    All,
    Branch(Branch),
    Tag(String),
}

impl Target {
    pub fn scope(&self) -> Scope {
        match self {
            Target::All => Scope::All,
            Target::Branch(branch) => Scope::Ref(branch.full_ref()),
            Target::Tag(name) => Scope::Ref(format!("refs/tags/{name}")),
        }
    }

    /// The full name, as the start of a new branch.
    pub fn start(&self) -> Option<String> {
        match self.scope() {
            Scope::Ref(name) => Some(name),
            _ => None,
        }
    }
}

/// Builds the rows of the branch list. A header has no target.
fn ref_rows(branches: &[Branch], tags: &[String]) -> Vec<(BranchRow, Option<Target>)> {
    let row = |text: &str, current| BranchRow { text: text.into(), header: false, current };
    let header = |text: &str| (BranchRow { header: true, ..row(text, false) }, None);
    let mut rows = vec![(row("All", false), Some(Target::All))];
    let mut group = None;
    for branch in branches {
        if group != Some(&branch.remote) {
            rows.push(header(branch.remote.as_deref().unwrap_or("Local")));
            group = Some(&branch.remote);
        }
        rows.push((row(&branch.name, branch.current), Some(Target::Branch(branch.clone()))));
    }
    if !tags.is_empty() {
        rows.push(header("Tags"));
    }
    rows.extend(tags.iter().map(|tag| (row(tag, false), Some(Target::Tag(tag.clone())))));
    rows
}

pub struct LogPanel {
    pub branches: Vec<Branch>,
    /// The target of each row in the branch list.
    targets: Vec<Option<Target>>,
    scope: Scope,
    /// The start and the path of an open file history. It hides the log with its scope and filters.
    history: Option<(String, String)>,
    rows: Rc<LogModel>,
    /// The changed file of each row of a history.
    changes: Vec<Change>,
    /// The source and the refs that the rows belong to.
    loaded: Option<(Source, String)>,
    loading: bool,
    /// The commit that the user selected, and its details.
    details: Option<(String, Details)>,
    /// The visible rows of the changed files, and the closed folders.
    files: Vec<Row>,
    closed: HashSet<String>,
    settle: Timer,
    /// Runs after a pause in the typing.
    typing: Timer,
}

impl Default for LogPanel {
    fn default() -> Self {
        let rows = Rc::default();
        LogPanel {
            branches: vec![],
            targets: vec![],
            scope: Scope::All,
            history: None,
            rows,
            changes: vec![],
            loaded: None,
            loading: false,
            details: None,
            files: vec![],
            closed: HashSet::new(),
            settle: Timer::default(),
            typing: Timer::default(),
        }
    }
}

/// The position in `Theme.kinds` for the status letter of a changed file in a commit.
pub fn status_color(status: char) -> i32 {
    match status {
        'A' => 1,
        'D' => 2,
        _ => 0,
    }
}

/// Builds the visible rows of the changed files of a commit, for the code and for the window.
pub fn file_rows(changes: &[Change], tree: bool, closed: &HashSet<String>) -> (Vec<Row>, Vec<FileRow>) {
    let kinds: HashMap<&str, i32> =
        changes.iter().map(|change| (change.path.as_str(), status_color(change.status))).collect();
    let paths: Vec<&str> = changes.iter().map(|change| change.path.as_str()).collect();
    let rows = files::change_rows(&paths, tree, &|folder| closed.contains(folder));
    let shown = rows.iter().map(|row| FileRow {
        depth: row.depth as i32,
        name: row.name.as_str().into(),
        detail: if tree { "".into() } else { folder_of(&row.path).into() },
        folder: row.folder,
        open: row.open,
        kind: kinds.get(row.path.as_str()).copied().unwrap_or(0),
    });
    let shown = shown.collect();
    (rows, shown)
}

impl LogPanel {
    /// Returns the commit and the changed file of a row. A folder has none.
    fn change(&self, row: usize) -> Option<(&String, &Details, &Change)> {
        let row = self.files.get(row).filter(|row| !row.folder)?;
        let (hash, details) = self.details.as_ref()?;
        Some((hash, details, details.changes.iter().find(|change| change.path == row.path)?))
    }
}

impl App {
    pub fn connect_log(self: &Rc<Self>) {
        let ui = &self.ui;
        ui.set_log_rows(ModelRc::from(self.log.borrow().rows.clone()));
        let app = self.clone();
        ui.on_select_branch(move |row| {
            let target = app.log.borrow().targets.get(row as usize).cloned().flatten();
            if let Some(target) = target {
                app.set_history(None);
                app.set_scope(target.scope());
            }
        });
        let app = self.clone();
        ui.on_ref_menu(move |row, x, y| {
            let target = app.log.borrow().targets.get(row as usize).cloned().flatten();
            if let Some(target) = target {
                app.ref_menu(target, x, y);
            }
        });
        let app = self.clone();
        ui.on_commit_menu(move |row, x, y| {
            let commit = app.log.borrow().rows.commit(row as usize);
            if let Some(commit) = commit {
                app.commit_menu(commit, x, y);
            }
        });
        let app = self.clone();
        ui.on_select_commit(move |row| {
            let hash = app.log.borrow().rows.hash(row as usize);
            if let Some(hash) = hash {
                // With a held arrow key, load only the commit where the selection stops.
                let this = app.clone();
                app.log.borrow().settle.start(TimerMode::SingleShot, Duration::from_millis(100), move || {
                    spawn(this.clone().load_details(hash.clone()));
                    this.view_history_file(&hash);
                });
            }
        });
        let app = self.clone();
        ui.on_filter_changed(move |now| {
            let this = app.clone();
            let refresh = move || spawn(this.clone().refresh_log());
            let log = app.log.borrow();
            if now {
                log.typing.stop();
                refresh();
            } else {
                log.typing.start(TimerMode::SingleShot, Duration::from_millis(300), refresh);
            }
        });
        let app = self.clone();
        ui.on_date_menu(move |x, y| {
            let days = [0, 7, 30, 365];
            let name = |days| if days == 0 { "Any date".into() } else { format!("Last {days} days") };
            let items = days.iter().map(|days| item(&name(*days), "")).collect();
            app.menu(x, y, items, false, move |app, i| {
                app.ui.set_filter_days(days[i]);
                app.ui.invoke_filter_changed(true);
            });
        });
        ui.on_close_history(self.handler(|app| {
            app.set_history(None);
            spawn(app.clone().refresh_log());
        }));
        ui.on_log_near_end(self.handler(|app| spawn(app.clone().load_more())));
        let app = self.clone();
        ui.on_select_commit_file(move |row| {
            if let Some(view) = app.commit_view(row as usize) {
                app.open_view(view, false);
            }
        });
        let app = self.clone();
        ui.on_commit_file_menu(move |row, x, y| {
            // Another commit can load while the menu is open, so the menu keeps its file.
            let Some(view) = app.commit_view(row as usize) else { return };
            let View::Commit { hash, change, .. } = view.clone() else { return };
            let on = change.status != 'D';
            let commands = [("Show File at This Commit", on), (HISTORY, true), (ANNOTATE, on)];
            let items = commands.map(|(text, enabled)| MenuItem { enabled, ..item(text, "") });
            app.menu(x, y, items.into(), false, move |app, i| match i {
                0 => app.open_view(view.clone(), true),
                1 => app.show_history(Some(&hash), &change.path),
                _ => app.annotate(view.clone()),
            });
        });
        let app = self.clone();
        ui.on_fold_commit_file(move |row, open| {
            {
                let mut log = app.log.borrow_mut();
                let Some(row) = log.files.get(row as usize).filter(|row| row.folder).cloned() else { return };
                if open {
                    log.closed.remove(&row.path)
                } else {
                    log.closed.insert(row.path)
                };
            }
            app.update_commit_files();
        });
    }

    /// Empties the panel for a new repository.
    pub fn clear_log(&self) {
        {
            let mut log = self.log.borrow_mut();
            log.rows.replace(vec![], true);
            *log = LogPanel { rows: log.rows.clone(), ..LogPanel::default() };
        }
        self.set_history(None);
        self.ui.invoke_clear_filter();
        self.ui.set_log_notice("".into());
        self.show_details(None);
    }

    /// Shows the details of a commit, and selects it if it is in the list.
    pub fn show_commit(self: &Rc<Self>, hash: String) {
        let row = self.log.borrow().rows.rows.borrow().iter().position(|(commit, _)| commit.hash == hash);
        self.ui.set_log_open(true);
        self.ui.set_current_commit(row.map_or(-1, |row| row as i32));
        if let Some(row) = row {
            self.ui.invoke_reveal_commit(row as i32);
        }
        spawn(self.clone().load_details(hash));
    }

    /// Shows the commits that changed a file. Without a start commit, it starts at `HEAD`.
    pub fn show_history(self: &Rc<Self>, start: Option<&str>, path: &str) {
        self.set_history(Some((start.unwrap_or("HEAD").into(), path.into())));
        self.ui.set_log_open(true);
        spawn(self.clone().refresh_log());
    }

    fn set_history(&self, history: Option<(String, String)>) {
        let title = match &history {
            None => String::new(),
            Some((start, path)) if start == "HEAD" => format!("History of {path}"),
            Some((start, path)) => format!("History of {path} at {}", &start[..8]),
        };
        self.ui.set_history_title(title.into());
        self.log.borrow_mut().history = history;
    }

    /// In a history, a selected commit also shows its change of the file.
    fn view_history_file(self: &Rc<Self>, hash: &str) {
        let view = {
            let log = self.log.borrow();
            let rows = log.rows.rows.borrow();
            let row = rows.iter().zip(&log.changes).find(|((commit, _), _)| commit.hash == hash);
            row.map(|((commit, _), change)| View::Commit {
                hash: commit.hash.clone(),
                parent: commit.parents.first().cloned(),
                change: change.clone(),
            })
        };
        if let Some(view) = view {
            self.open_view(view, false);
        }
    }

    fn set_scope(self: &Rc<Self>, scope: Scope) {
        {
            let mut log = self.log.borrow_mut();
            let row = log.targets.iter().position(|other| other.as_ref().is_some_and(|other| other.scope() == scope));
            self.ui.set_current_branch(row.map_or(-1, |row| row as i32));
            log.scope = scope;
        }
        spawn(self.clone().refresh_log());
    }

    pub async fn refresh_branches(self: Rc<Self>) {
        // The log waits for this, so both lists load at the same time.
        let refs = self.read(Slot::Branches, |git| {
            std::thread::scope(|scope| {
                let tags = scope.spawn(|| tags::list(git));
                Ok::<_, GitError>((branches::list(git)?, tags.join().unwrap()?))
            })
        });
        let Some(Ok((branches, tags))) = refs.await else { return };
        let (rows, targets): (Vec<_>, Vec<_>) = ref_rows(&branches, &tags).into_iter().unzip();
        set_rows(&self.ui.get_branches(), rows);
        let scope = {
            let mut log = self.log.borrow_mut();
            (log.branches, log.targets) = (branches, targets);
            // The branch of the log can be gone now.
            let found = log.targets.iter().flatten().any(|target| target.scope() == log.scope);
            if found { log.scope.clone() } else { Scope::All }
        };
        self.set_scope(scope);
    }

    /// The log keeps showing a branch after a rename.
    pub fn follow_rename(&self, old: &str, new: &str) {
        let mut log = self.log.borrow_mut();
        if log.scope == Scope::Ref(format!("refs/heads/{old}")) {
            log.scope = Scope::Ref(format!("refs/heads/{new}"));
        }
    }

    async fn refresh_log(self: Rc<Self>) {
        let ui = &self.ui;
        let filter = Filter {
            text: ui.get_filter_text().into(),
            author: ui.get_filter_author().into(),
            path: ui.get_filter_path().into(),
            days: ui.get_filter_days() as u32,
        };
        let (source, loaded) = {
            let mut log = self.log.borrow_mut();
            // The next page belongs to the old list, and must not replace this read.
            log.loading = true;
            let source = match log.history.clone() {
                Some((start, path)) => Source::History { start, path },
                None => Source::Log(log.scope.clone(), filter),
            };
            (source, log.loaded.clone())
        };
        let same_source = loaded.as_ref().is_some_and(|(old, _)| *old == source);
        let graph = source.has_graph();
        let job = move |git: &Git| -> Result<_, GitError> {
            let new = (source, log::refs(git)?);
            if loaded.as_ref() == Some(&new) {
                return Ok(None);
            }
            let rows = new.0.load(git, 0)?;
            Ok(Some((new, rows)))
        };
        let Some(result) = self.read(Slot::Log, job).await else { return };
        self.log.borrow_mut().loading = false;
        let (commits, changes) = match result {
            Ok(None) => return,
            Ok(Some((loaded, rows))) => {
                self.log.borrow_mut().loaded = Some(loaded);
                rows
            }
            Err(error) => {
                self.log.borrow_mut().loaded = None;
                if !same_source {
                    self.log.borrow().rows.replace(vec![], graph);
                }
                ui.set_log_notice("".into());
                return ui.set_log_error(error.to_string().into());
            }
        };
        ui.set_log_error("".into());
        ui.set_log_notice(if !graph && commits.is_empty() { "No commits match." } else { "" }.into());
        let rows = {
            let mut log = self.log.borrow_mut();
            log.changes = changes;
            log.rows.clone()
        };
        if same_source && rows.starts_with(&commits) {
            return;
        }
        // Keep the selection on the same commit. The details can also belong to a commit that was not in the list.
        let selected = rows.hash(ui.get_current_commit() as usize);
        let was_in_list = selected.is_some();
        let shown = self.log.borrow().details.as_ref().map(|(hash, _)| hash.clone());
        let current = selected.or(shown).and_then(|hash| commits.iter().position(|commit| commit.hash == hash));
        ui.set_current_commit(current.map_or(-1, |row| row as i32));
        rows.replace(commits, graph);
        if !same_source {
            ui.invoke_reveal_commit(0);
            ui.invoke_reveal_commit(current.unwrap_or(0) as i32);
        }
        if was_in_list && current.is_none() {
            self.show_details(None);
        }
    }

    async fn load_more(self: Rc<Self>) {
        let (source, count) = {
            let mut log = self.log.borrow_mut();
            let count = log.rows.row_count();
            // An incomplete page is the last page.
            if log.loading || count == 0 || !count.is_multiple_of(PAGE) {
                return;
            }
            let Some((source, _)) = log.loaded.clone() else { return };
            log.loading = true;
            (source, count)
        };
        let page = self.read(Slot::Log, move |git| source.load(git, count)).await;
        // Without a result, a newer read owns `loading`.
        let Some(page) = page else { return };
        let rows = {
            let mut log = self.log.borrow_mut();
            log.loading = false;
            log.rows.clone()
        };
        match page {
            Ok((commits, _)) => rows.append(commits),
            Err(error) => self.error("The log did not load", &error.to_string()).await,
        }
    }

    async fn load_details(self: Rc<Self>, hash: String) {
        let commit = hash.clone();
        match self.read(Slot::Details, move |git| log::details(git, &commit)).await {
            Some(Ok(details)) => self.show_details(Some((hash, details))),
            Some(Err(error)) => self.error("The commit did not load", &error.to_string()).await,
            None => {}
        }
    }

    fn show_details(&self, details: Option<(String, Details)>) {
        let message = details
            .as_ref()
            .map(|(hash, details)| format!("{}\n\n{hash}\n{}\n{}", details.message, details.author, details.date));
        self.ui.set_commit_message(message.unwrap_or_default().into());
        {
            let mut log = self.log.borrow_mut();
            log.details = details;
            log.closed.clear();
            log.files.clear();
        }
        self.update_commit_files();
    }

    pub fn update_commit_files(&self) {
        let mut log = self.log.borrow_mut();
        let changes = log.details.as_ref().map_or(&[][..], |(_, details)| &details.changes);
        let (rows, shown) = file_rows(changes, self.ui.get_folder_tree(), &log.closed);
        // Keep the selection on the same file.
        let current = log.files.get(self.ui.get_current_commit_file() as usize);
        let current = current.and_then(|old| rows.iter().position(|row| row.path == old.path));
        self.ui.set_current_commit_file(current.map_or(-1, |row| row as i32));
        set_rows(&self.ui.get_commit_files(), shown);
        log.files = rows;
    }

    /// Returns the view of a changed file in the selected commit.
    fn commit_view(&self, row: usize) -> Option<View> {
        self.log.borrow().change(row).map(|(hash, details, change)| View::Commit {
            hash: hash.clone(),
            parent: details.parent.clone(),
            change: change.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_the_last_group() {
        let main = [Branch { name: "main".into(), remote: None, current: true }];
        let rows = ref_rows(&main, &["v2".into(), "v1".into()]);
        let texts: Vec<_> =
            rows.iter().map(|(row, target)| (row.text.as_str(), row.header, target.is_some())).collect();
        assert_eq!(
            texts,
            [
                ("All", false, true),
                ("Local", true, false),
                ("main", false, true),
                ("Tags", true, false),
                ("v2", false, true),
                ("v1", false, true),
            ]
        );
        assert_eq!(rows[4].1.as_ref().unwrap().scope(), Scope::Ref("refs/tags/v2".into()));
        assert_eq!(ref_rows(&main, &[]).len(), 3);
    }

    #[test]
    fn a_filtered_list_has_no_graph() {
        let commit = |hash: &str| Commit {
            hash: hash.into(),
            parents: vec!["base".into()],
            author: "Ann".into(),
            date: "2026-12-30 10:00".into(),
            subject: hash.into(),
            labels: vec![],
        };
        let rows = LogModel::default();
        let graph = |row| rows.row_data(row).map(|row| (row.width, row.lines.row_count())).unwrap();
        rows.replace(vec![commit("a")], false);
        rows.append(vec![commit("b")]);
        assert_eq!([graph(0), graph(1)], [(0, 0), (0, 0)]);
        rows.replace(vec![commit("a"), commit("b")], true);
        assert_eq!([graph(0), graph(1)], [(1, 1), (2, 3)]);
    }
}
