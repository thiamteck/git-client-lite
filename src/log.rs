use crate::diff::parse_hunks;
use crate::git::{Git, GitError};
use std::ops::RangeInclusive;
use std::thread;

/// Which commits the log shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Scope {
    All,
    /// A full name, such as `refs/remotes/origin/main`.
    Ref(String),
    /// The commits of `HEAD` that no branch of this remote has.
    Unpushed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum LabelKind {
    Head,
    Local,
    Remote,
    Tag,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub name: String,
    pub kind: LabelKind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub date: String,
    pub subject: String,
    pub labels: Vec<Label>,
}

/// The number of commits that one call of `load` returns at most.
pub const PAGE: usize = 5000;
pub(crate) const DATE: &str = "--date=format:%Y-%m-%d %H:%M";
const FORMAT: &str = "--format=%H%x1f%P%x1f%aN%x1f%ad%x1f%D%x1f%s";

/// A commit must match all parts. An empty part matches each commit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    /// A part of the message, or a hash.
    pub text: String,
    pub author: String,
    /// A part of the path of a changed file.
    pub path: String,
    /// The age of the oldest commit. Zero means any age.
    pub days: u32,
}

impl Filter {
    pub fn is_empty(&self) -> bool {
        [&self.text, &self.author, &self.path].iter().all(|text| text.trim().is_empty()) && self.days == 0
    }

    fn options(&self) -> Vec<String> {
        let mut options = vec!["--regexp-ignore-case".to_string(), "--fixed-strings".into()];
        for (option, text) in [("--grep", &self.text), ("--author", &self.author)] {
            if !text.trim().is_empty() {
                options.push(format!("{option}={}", text.trim()));
            }
        }
        if self.days > 0 {
            options.push(format!("--since={}.days", self.days));
        }
        options
    }
}

pub fn load(git: &Git, scope: &Scope, filter: &Filter, skip: usize) -> Result<Vec<Commit>, GitError> {
    if let Some(hash) = full_hash(git, filter.text.trim()) {
        let out = git.run(&["log", "-z", "-n1", "--decorate=full", DATE, FORMAT, &hash, "--"])?;
        return Ok(String::from_utf8_lossy(&out).split('\0').filter_map(parse).collect());
    }
    let mut args = vec!["log", "-z", "--topo-order", "--decorate=full", DATE];
    let options = filter.options();
    args.extend(options.iter().map(String::as_str));
    let remotes;
    match scope {
        Scope::Ref(name) => args.push(name),
        Scope::Unpushed(remote) => {
            remotes = format!("--remotes={remote}");
            args.extend(["HEAD", "--not", &remotes]);
        }
        Scope::All => {
            args.extend(["--branches", "--remotes"]);
            if git.has_commits() {
                args.push("HEAD");
            } else if git.run(&["for-each-ref", "--count=1", "refs/heads", "refs/remotes"])?.is_empty() {
                return Ok(vec![]);
            }
        }
    }
    if !filter.path.trim().is_empty() {
        // This reads the complete history at once, so there is no next page.
        return if skip == 0 { load_path(git, &args, filter.path.trim()) } else { Ok(vec![]) };
    }
    let (count, skip) = (format!("-n{PAGE}"), format!("--skip={skip}"));
    let out = git.run(&[&args, &[FORMAT, &count, &skip, "--"][..]].concat())?;
    Ok(String::from_utf8_lossy(&out).split('\0').filter_map(parse).collect())
}

/// Finds the commits that changed a path with this text. A path pattern of Git takes 5 seconds for 60,000 commits.
/// This takes less than 2, because several processes list the changed paths, and each reads a part of the history.
fn load_path(git: &Git, args: &[&str], text: &str) -> Result<Vec<Commit>, GitError> {
    const PARTS: usize = 8;
    const PART: usize = 7500;
    let text = text.replace('\\', "/").to_lowercase();
    let load = |part: usize| -> Result<Vec<Commit>, GitError> {
        let (format, skip) = (record_format(), format!("--skip={}", part * PART));
        // The last part has all older commits.
        let count = if part < PARTS - 1 { format!("-n{PART}") } else { "-n-1".into() };
        let options = ["--no-renames", "-c", "--name-only", &format, &skip, &count, "--"];
        let out = git.run(&[args, &options].concat())?;
        let matches = |record: &str| {
            let (commit, paths) = record.split_once('\0')?;
            paths.split('\0').any(|path| path.to_lowercase().contains(&text)).then(|| parse(commit))?
        };
        Ok(String::from_utf8_lossy(&out).split('\x1e').filter_map(matches).collect())
    };
    let parts: Result<Vec<_>, _> = thread::scope(|scope| {
        let parts: Vec<_> = (0..PARTS).map(|part| scope.spawn(move || load(part))).collect();
        parts.into_iter().map(|part| part.join().unwrap()).collect()
    });
    Ok(parts?.concat())
}

/// The format for a log with paths. A mark starts each commit, because the number of paths is not fixed.
fn record_format() -> String {
    FORMAT.replacen('=', "=%x1e", 1)
}

/// Returns the hash of a commit if the text is the start of it.
fn full_hash(git: &Git, text: &str) -> Option<String> {
    if !(7..=64).contains(&text.len()) || !text.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let hash = git.text(&["rev-parse", "--verify", "--quiet", &format!("{text}^{{commit}}")]).ok()?;
    // A branch can have a name that looks like a hash.
    hash.starts_with(&text.to_lowercase()).then_some(hash)
}

/// Returns the position of `HEAD` and of each branch and tag. If this text is the same, the log is the same too.
pub fn refs(git: &Git) -> Result<String, GitError> {
    let refs = git.text(&["for-each-ref", "--format=%(HEAD) %(objectname) %(refname)"])?;
    let head = git.text(&["rev-parse", "--verify", "--quiet", "HEAD"]).unwrap_or_default();
    Ok(format!("{head}\n{refs}"))
}

/// Returns the commits that changed a file, across its renames. Each change has the names of the file at that time.
/// The list has a merge only if the file is different from all parents.
pub fn history(git: &Git, start: &str, path: &str) -> Result<Vec<(Commit, Change)>, GitError> {
    let format = record_format();
    let names = ["--topo-order", "--follow", "--name-status", "-c", "--combined-all-paths"];
    let out =
        git.run(&[&["log", "-z", "--decorate=full", DATE, &format], &names[..], &[start, "--", path]].concat())?;
    let out = String::from_utf8_lossy(&out);
    Ok(out.split('\x1e').filter_map(changed_file).collect())
}

fn changed_file(record: &str) -> Option<(Commit, Change)> {
    let mut fields = record.split('\0');
    let commit = parse(fields.next()?)?;
    // Before the status, Git writes a line end, or an empty field for a merge.
    let mut fields = fields.map(|field| field.trim_start_matches('\n')).filter(|field| !field.is_empty());
    let status = fields.next()?.chars().next()?;
    let old_path = fields.next()?.to_string();
    let path = fields.next_back().map_or_else(|| old_path.clone(), String::from);
    Some((commit, Change { status, old_path, path }))
}

/// Returns the commits that changed some lines of a file, across its renames. The last value is the first of these lines
/// in the new file. Git shows no change for a merge, so a merge has no line.
pub fn line_history(
    git: &Git,
    start: &str,
    path: &str,
    lines: RangeInclusive<usize>,
) -> Result<Vec<(Commit, Change, Option<usize>)>, GitError> {
    let (format, range) = (record_format(), format!("-L{},{}:{path}", lines.start(), lines.end()));
    let options = ["--topo-order", "--decorate=full", DATE, &format, &range, "-M", "--no-color", "--no-show-signature"];
    let diff = ["--no-ext-diff", "--no-textconv", "--src-prefix=a/", "--dst-prefix=b/", start];
    let out = git.run(&[&["-c", "core.quotePath=false", "log"], &options[..], &diff].concat())?;
    let out = String::from_utf8_lossy(&out);
    let mut path = path.to_string();
    let mut history = vec![];
    // Each line of a diff has a sign before its text, so only the mark of a commit is at the start of a line.
    for record in out.trim_start_matches('\x1e').split("\n\x1e") {
        let mut lines = record.lines();
        let Some(commit) = lines.next().and_then(parse) else { continue };
        let (mut change, mut line) = (Change { status: 'M', old_path: path.clone(), path: path.clone() }, None);
        for text in lines {
            // Git puts a tab after a name with a space.
            if let Some(name) = text.strip_prefix("--- a/") {
                change.old_path = name.trim_end_matches('\t').into();
            } else if let Some(name) = text.strip_prefix("+++ b/") {
                change.path = name.trim_end_matches('\t').into();
            } else if text == "--- /dev/null" {
                change.status = 'A';
            } else if let Some(hunk) = parse_hunks(text.as_bytes()).first() {
                line = Some(hunk.new_start);
                break;
            }
        }
        if change.status == 'A' {
            change.old_path = change.path.clone();
        } else if change.old_path != change.path {
            change.status = 'R';
        }
        path = change.old_path.clone();
        history.push((commit, change, line));
    }
    Ok(history)
}

fn parse(record: &str) -> Option<Commit> {
    let mut fields = record.splitn(6, '\x1f').map(String::from);
    Some(Commit {
        hash: fields.next().filter(|hash| !hash.is_empty())?,
        parents: fields.next()?.split_whitespace().map(String::from).collect(),
        author: fields.next()?,
        date: fields.next()?,
        labels: fields.next()?.split(", ").filter_map(label).collect(),
        subject: fields.next()?,
    })
}

fn label(text: &str) -> Option<Label> {
    let (name, kind) = if let Some(name) = text.strip_prefix("HEAD -> ") {
        (name.strip_prefix("refs/heads/").unwrap_or(name), LabelKind::Head)
    } else if let Some(name) = text.strip_prefix("tag: refs/tags/") {
        (name, LabelKind::Tag)
    } else if let Some(name) = text.strip_prefix("refs/heads/") {
        (name, LabelKind::Local)
    } else if let Some(name) = text.strip_prefix("refs/remotes/") {
        (name, LabelKind::Remote)
    } else {
        (text, LabelKind::Head)
    };
    let hidden = name.is_empty() || (kind == LabelKind::Remote && name.ends_with("/HEAD"));
    (!hidden).then(|| Label { name: name.to_string(), kind })
}

/// A piece of the graph between two lanes, in the upper or lower half of a row.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub from: usize,
    pub to: usize,
    pub color: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GraphRow {
    pub lane: usize,
    pub color: usize,
    pub top: Vec<Line>,
    pub bottom: Vec<Line>,
    pub width: usize,
}

/// Computes the graph from top to bottom. Each busy lane waits for one commit.
#[derive(Default)]
pub struct Lanes {
    lanes: Vec<Option<(String, usize)>>,
    next_color: usize,
}

impl Lanes {
    pub fn push(&mut self, hash: &str, parents: &[String]) -> GraphRow {
        let waiting = self.find(hash);
        let lane = waiting.unwrap_or_else(|| self.add(hash));
        let color = self.lanes[lane].as_ref().unwrap().1;
        let mut top = self.straight();
        for line in &mut top {
            if self.waits_for(line.from, hash) {
                line.to = lane;
            }
        }
        if waiting.is_none() {
            top.retain(|line| line.from != lane);
        }

        for i in 0..self.lanes.len() {
            if self.waits_for(i, hash) {
                self.lanes[i] = None;
            }
        }
        if let Some(first) = parents.first() {
            self.lanes[lane] = Some((first.clone(), color));
        }
        let mut bottom = self.straight();
        for parent in parents.iter().skip(1) {
            let to = self.find(parent).unwrap_or_else(|| self.add(parent));
            let color = self.lanes[to].as_ref().unwrap().1;
            bottom.push(Line { from: lane, to, color });
        }
        while self.lanes.last().is_some_and(Option::is_none) {
            self.lanes.pop();
        }
        let width = top.iter().chain(&bottom).map(|line| line.from.max(line.to)).fold(lane, usize::max) + 1;
        GraphRow { lane, color, top, bottom, width }
    }

    fn waits_for(&self, lane: usize, hash: &str) -> bool {
        self.lanes[lane].as_ref().is_some_and(|(waiting, _)| waiting == hash)
    }

    fn find(&self, hash: &str) -> Option<usize> {
        (0..self.lanes.len()).find(|lane| self.waits_for(*lane, hash))
    }

    /// Puts a commit in the first free lane, with a new color.
    fn add(&mut self, hash: &str) -> usize {
        let lane = self.lanes.iter().position(Option::is_none).unwrap_or_else(|| {
            self.lanes.push(None);
            self.lanes.len() - 1
        });
        self.lanes[lane] = Some((hash.to_string(), self.next_color));
        self.next_color += 1;
        lane
    }

    fn straight(&self) -> Vec<Line> {
        let busy = self.lanes.iter().enumerate().filter_map(|(i, lane)| Some((i, lane.as_ref()?.1)));
        busy.map(|(i, color)| Line { from: i, to: i, color }).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub status: char,
    pub old_path: String,
    pub path: String,
}

#[derive(Clone, Debug)]
pub struct Details {
    pub message: String,
    pub author: String,
    pub date: String,
    pub parent: Option<String>,
    pub changes: Vec<Change>,
}

impl Details {
    /// Tells if this is a comparison of two states, and not one commit.
    pub fn is_comparison(&self) -> bool {
        self.author.is_empty()
    }
}

/// Returns the message and the changed files. A merge is compared with its first parent.
pub fn details(git: &Git, hash: &str) -> Result<Details, GitError> {
    let text = git.text(&["show", "-s", DATE, "--format=%P%x1f%aN <%aE>%x1f%ad%x1f%B", hash, "--"])?;
    let mut fields = text.splitn(4, '\x1f').map(String::from);
    let mut next = || fields.next().unwrap_or_default();
    let parent = next().split_whitespace().next().map(String::from);
    let changes = changes(git, parent.as_deref(), hash)?;
    Ok(Details { parent, author: next(), date: next(), message: next(), changes })
}

/// Compares two states, each with its name and its revision. Returns the hash of the right one. The parent in the details
/// is the left one.
pub fn compare(git: &Git, left: (&str, &str), right: (&str, &str)) -> Result<(String, Details), GitError> {
    let read = |(name, rev): (&str, &str)| -> Result<_, GitError> {
        let text =
            git.text(&["show", "-s", DATE, "--format=%H%x1f%h  %ad  %aN%n%s", &format!("{rev}^{{commit}}"), "--"])?;
        let (hash, text) = text.split_once('\x1f').unwrap_or_default();
        let text = if name.is_empty() { text.into() } else { format!("{name}\n{text}") };
        Ok((hash.to_string(), text))
    };
    let ((old, left), (new, right)) = (read(left)?, read(right)?);
    let changes = changes(git, Some(&old), &new)?;
    let message = format!("Left: {left}\n\nRight: {right}");
    Ok((new, Details { message, author: String::new(), date: String::new(), parent: Some(old), changes }))
}

/// Returns the changed files between two commits. Without a parent, all files are new.
pub fn changes(git: &Git, parent: Option<&str>, hash: &str) -> Result<Vec<Change>, GitError> {
    let mut args = vec!["diff-tree", "-r", "-M", "-z", "--name-status", "--no-commit-id"];
    match parent {
        Some(parent) => args.extend([parent, hash]),
        None => args.extend(["--root", hash]),
    }
    let out = git.run(&args)?;
    let out = String::from_utf8_lossy(&out);
    let mut parts = out.split('\0').filter(|part| !part.is_empty()).map(String::from);
    let mut changes = vec![];
    while let (Some(status), Some(old_path)) = (parts.next(), parts.next()) {
        let status = status.chars().next().unwrap_or('M');
        let path = if matches!(status, 'R' | 'C') { parts.next().unwrap_or_default() } else { old_path.clone() };
        changes.push(Change { status, old_path, path });
    }
    Ok(changes)
}
