//! The branch list, the commit graph, and the details of one commit.

use super::commit_tab::folder_of;
use super::view::View;
use super::{App, BranchRow, FileRow, GraphLine, LogLabel, LogRow, MenuItem, Slot, item, model, set_rows, spawn};
use crate::branches::{self, Branch};
use crate::files::{self, Row};
use crate::git::{Git, GitError};
use crate::log::{self, Change, Commit, Details, Filter, GraphRow, LabelKind, Lanes, PAGE, Scope};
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
}

impl Source {
    fn load(&self, git: &Git, skip: usize) -> Result<Vec<Commit>, GitError> {
        match self {
            Source::Log(scope, filter) => log::load(git, scope, filter, skip),
        }
    }
}

pub struct LogPanel {
    pub branches: Vec<Branch>,
    /// The scope of each row in the branch list. A header has none.
    scopes: Vec<Option<Scope>>,
    scope: Scope,
    rows: Rc<LogModel>,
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
            scopes: vec![],
            scope: Scope::All,
            rows,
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
            let scope = app.log.borrow().scopes.get(row as usize).cloned().flatten();
            if let Some(scope) = scope {
                app.set_scope(scope);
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
        ui.on_log_near_end(self.handler(|app| spawn(app.clone().load_more())));
        let app = self.clone();
        ui.on_select_commit_file(move |row| app.view_commit_file(row as usize, false));
        let app = self.clone();
        ui.on_commit_file_menu(move |row, x, y| {
            let row = row as usize;
            let status = app.log.borrow().change(row).map(|(_, _, change)| change.status);
            let Some(status) = status else { return };
            let show = MenuItem { enabled: status != 'D', ..item("Show File at This Commit", "") };
            app.menu(x, y, vec![show], false, move |app, _| app.view_commit_file(row, true));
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
        self.ui.invoke_clear_filter();
        self.ui.set_log_notice("".into());
        self.show_details(None);
    }

    fn set_scope(self: &Rc<Self>, scope: Scope) {
        {
            let mut log = self.log.borrow_mut();
            let row = log.scopes.iter().position(|other| other.as_ref() == Some(&scope));
            self.ui.set_current_branch(row.map_or(-1, |row| row as i32));
            log.scope = scope;
        }
        spawn(self.clone().refresh_log());
    }

    pub async fn refresh_branches(self: Rc<Self>) {
        let Some(Ok(branches)) = self.read(Slot::Branches, branches::list).await else { return };
        let header = |text: &str| (BranchRow { text: text.into(), header: true, current: false }, None);
        let mut rows = vec![(BranchRow { text: "All".into(), header: false, current: false }, Some(Scope::All))];
        let mut group = None;
        for branch in &branches {
            if group != Some(&branch.remote) {
                rows.push(header(branch.remote.as_deref().unwrap_or("Local")));
                group = Some(&branch.remote);
            }
            let row = BranchRow { text: branch.name.as_str().into(), header: false, current: branch.current };
            rows.push((row, Some(Scope::Ref(branch.full_ref()))));
        }
        let (rows, scopes): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
        set_rows(&self.ui.get_branches(), rows);
        let scope = {
            let mut log = self.log.borrow_mut();
            (log.branches, log.scopes) = (branches, scopes);
            // The branch of the log can be gone now.
            if log.scopes.contains(&Some(log.scope.clone())) { log.scope.clone() } else { Scope::All }
        };
        self.set_scope(scope);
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
            (Source::Log(log.scope.clone(), filter), log.loaded.clone())
        };
        let old = loaded.as_ref().map(|(source, _)| source.clone());
        let job = move |git: &Git| -> Result<_, GitError> {
            let new = (source, log::refs(git)?);
            if loaded.as_ref() == Some(&new) {
                return Ok(None);
            }
            let commits = new.0.load(git, 0)?;
            Ok(Some((new, commits)))
        };
        let Some(result) = self.read(Slot::Log, job).await else { return };
        self.log.borrow_mut().loading = false;
        let (source, commits) = match result {
            Ok(None) => return,
            Ok(Some((loaded, commits))) => {
                let source = loaded.0.clone();
                self.log.borrow_mut().loaded = Some(loaded);
                (source, commits)
            }
            Err(error) => {
                self.log.borrow_mut().loaded = None;
                return self.ui.set_log_error(error.to_string().into());
            }
        };
        ui.set_log_error("".into());
        let Source::Log(_, filter) = &source;
        let filtered = !filter.is_empty();
        ui.set_log_notice(if filtered && commits.is_empty() { "No commits match." } else { "" }.into());
        let rows = self.log.borrow().rows.clone();
        let same_source = old.as_ref() == Some(&source);
        if same_source && rows.starts_with(&commits) {
            return;
        }
        // Keep the selection on the same commit.
        let current = rows.hash(ui.get_current_commit() as usize);
        let current = current.and_then(|hash| commits.iter().position(|commit| commit.hash == hash));
        ui.set_current_commit(current.map_or(-1, |row| row as i32));
        rows.replace(commits, !filtered);
        if !same_source {
            ui.invoke_reveal_commit(0);
            ui.invoke_reveal_commit(current.unwrap_or(0) as i32);
        }
        if current.is_none() {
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
            Ok(commits) => rows.append(commits),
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
        let kinds: HashMap<&str, i32> = changes
            .iter()
            .map(|change| {
                let kind = match change.status {
                    'A' => 1,
                    'D' => 2,
                    _ => 0,
                };
                (change.path.as_str(), kind)
            })
            .collect();
        let paths: Vec<&str> = changes.iter().map(|change| change.path.as_str()).collect();
        let tree = self.ui.get_folder_tree();
        let rows = files::change_rows(&paths, tree, &|folder| log.closed.contains(folder));
        let shown = rows.iter().map(|row| FileRow {
            depth: row.depth as i32,
            name: row.name.as_str().into(),
            detail: if tree { "".into() } else { folder_of(&row.path).into() },
            folder: row.folder,
            open: row.open,
            kind: kinds.get(row.path.as_str()).copied().unwrap_or(0),
        });
        // Keep the selection on the same file.
        let current = log.files.get(self.ui.get_current_commit_file() as usize);
        let current = current.and_then(|old| rows.iter().position(|row| row.path == old.path));
        self.ui.set_current_commit_file(current.map_or(-1, |row| row as i32));
        set_rows(&self.ui.get_commit_files(), shown.collect());
        log.files = rows;
    }

    fn view_commit_file(self: &Rc<Self>, row: usize, as_file: bool) {
        let view = self.log.borrow().change(row).map(|(hash, details, change)| View::Commit {
            hash: hash.clone(),
            parent: details.parent.clone(),
            change: change.clone(),
        });
        if let Some(view) = view {
            self.open_view(view, as_file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
