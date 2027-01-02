use crate::diff::worktree_blocks;
use crate::git::{Git, GitError};
use crate::part::{self, Choice};
use crate::status::{Entry, Kind};
use std::collections::{HashMap, HashSet};
use std::fs;

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub amend: bool,
    /// "Name <email>". Without it, Git uses its own user, or the author of the amended commit.
    pub author: Option<String>,
    pub sign_off: bool,
}

/// Returns the start of a commit command.
fn command<'a>(message: &'a str, options: &'a Options) -> Vec<&'a str> {
    let mut args = vec!["commit", "--quiet", "-m", message];
    args.extend(options.amend.then_some("--amend"));
    args.extend(options.sign_off.then_some("--signoff"));
    args.extend(options.author.iter().flat_map(|author| ["--author", author]));
    args
}

/// Tells if the text has the form "Name <email>". With another text, Git searches the log for a person.
pub fn is_author(text: &str) -> bool {
    let parts = text.strip_suffix('>').and_then(|text| text.split_once(" <"));
    parts.is_some_and(|(name, email)| {
        [name, email].iter().all(|part| !part.trim().is_empty() && !part.contains(['<', '>', '\n', '\r']))
    })
}

/// Returns the authors of the last commits, the newest first.
pub fn recent_authors(git: &Git) -> Vec<String> {
    let text = git.text(&["log", "-1000", "--format=%an <%ae>"]).unwrap_or_default();
    let mut seen = HashSet::new();
    text.lines().filter(|author| seen.insert(*author)).map(String::from).collect()
}

/// Commits the content on disk of `entries`. All other staged files stay staged.
/// `parts` has the paths of the files from which the commit takes only the checked blocks.
pub fn commit(
    git: &Git,
    entries: &[Entry],
    parts: &HashMap<String, Choice>,
    message: &str,
    options: &Options,
) -> Result<(), GitError> {
    let patches = patches(git, entries, parts)?;
    // `git commit --only` adds a removed path again if it finds it on disk. This can be an ignored file,
    // a new file at the old path of a rename, or a rename that changes only upper or lower case.
    let special = entries.iter().any(|entry| match &entry.kind {
        Kind::Renamed { from } => git.is_on_disk(from),
        Kind::Deleted => git.is_on_disk(&entry.path),
        _ => false,
    });
    if special || !patches.is_empty() {
        with_changes(git, "lite-index", entries, patches, |temporary| temporary.run(&command(message, options)))?;
        let mut all = paths(entries, |_| true);
        all.extend(old_paths(entries));
        return git.run_paths(&["reset", "--quiet"], &all).map(drop);
    }

    let mut args = command(message, options);
    args.insert(2, "--only");
    if entries.is_empty() {
        return git.run(&args).map(drop);
    }
    let new: Vec<&str> = paths(entries, |entry| entry.kind == Kind::Unversioned);
    if !new.is_empty() {
        git.run_paths(&["add", "--intent-to-add"], &new)?;
    }
    let mut all = paths(entries, |_| true);
    all.extend(old_paths(entries));
    let result = git.run_paths(&args, &all);
    if result.is_err() && !new.is_empty() {
        git.run_paths(&["reset", "--quiet"], &new)?;
    }
    result.map(drop)
}

/// Returns a patch with the checked blocks of each file that has a choice. The file can change after the choice.
pub(crate) fn patches<'a>(
    git: &Git,
    entries: &'a [Entry],
    parts: &HashMap<String, Choice>,
) -> Result<Vec<(&'a Entry, Vec<u8>)>, GitError> {
    let (mut patches, mut changed) = (vec![], vec![]);
    for entry in entries.iter().filter(|entry| entry.kind != Kind::Unversioned) {
        let Some(choice) = parts.get(&entry.path) else { continue };
        let blocks = worktree_blocks(git, entry)?;
        match choice.select(&blocks) {
            Some(chosen) => patches.push((entry, part::patch(&entry.path, &chosen, false))),
            None => changed.push(entry.path.as_str()),
        }
    }
    if !changed.is_empty() {
        let output = format!("The selected blocks changed in:\n{}\nLook at the changes again.", changed.join("\n"));
        return Err(GitError { command: "git diff".into(), output });
    }
    Ok(patches)
}

/// Gives `run` a copy of the index that has the last commit, if there is one, and these changes. The real index stays
/// as it is.
pub(crate) fn with_changes<T>(
    git: &Git,
    name: &str,
    entries: &[Entry],
    patches: Vec<(&Entry, Vec<u8>)>,
    run: impl FnOnce(&Git) -> Result<T, GitError>,
) -> Result<T, GitError> {
    let copy = git.git_path(name);
    let io_error = |e: std::io::Error| GitError { command: "copy the index".into(), output: e.to_string() };
    let has_commits = git.has_commits();
    // Before the first commit, there can be no index.
    if has_commits {
        fs::copy(git.git_path("index"), &copy).map_err(io_error)?;
    }
    let temporary = git.with_env("GIT_INDEX_FILE", &copy);

    let in_part = |entry: &Entry| patches.iter().any(|(part, _)| *part == entry);
    let add = paths(entries, |entry| entry.kind != Kind::Deleted && !in_part(entry));
    let mut remove = paths(entries, |entry| entry.kind == Kind::Deleted);
    remove.extend(old_paths(entries));
    remove.retain(|path| !add.contains(path));

    let result = (|| {
        // `git reset` also writes to the reflog.
        temporary.run(if has_commits { &["read-tree", "--reset", "HEAD"] } else { &["read-tree", "--empty"] })?;
        if !remove.is_empty() {
            temporary.run_paths(&["rm", "--quiet", "--cached", "--ignore-unmatch"], &remove)?;
        }
        if !add.is_empty() {
            // The user checked these files on purpose, so ignore rules do not matter.
            temporary.run_paths(&["add", "--force"], &add)?;
        }
        for (entry, patch) in patches {
            if let Kind::Renamed { from } = &entry.kind {
                // Put the committed content at the new path. The patch then changes it there.
                let old = git.text(&["ls-tree", "HEAD", "--", from])?;
                let old = old.split('\t').next().unwrap_or_default();
                let line = format!("{old}\t{}\0", entry.path).into_bytes();
                temporary.run_input(&["update-index", "-z", "--index-info"], line)?;
            }
            part::apply(&temporary, &[], &["--cached"], patch)?;
        }
        run(&temporary)
    })();
    let _ = fs::remove_file(&copy);
    result
}

fn paths(entries: &[Entry], filter: impl Fn(&Entry) -> bool) -> Vec<&str> {
    entries.iter().filter(|entry| filter(entry)).map(|entry| entry.path.as_str()).collect()
}

fn old_paths(entries: &[Entry]) -> impl Iterator<Item = &str> {
    entries.iter().filter_map(|entry| match &entry.kind {
        Kind::Renamed { from } => Some(from.as_str()),
        _ => None,
    })
}

/// Commits a merge without open conflicts. Git allows only a commit of all changes here.
pub fn commit_merge(git: &Git, message: &str, sign_off: bool) -> Result<(), GitError> {
    // If this fails, `--all` stages nothing. An abort of the merge discards staged changes.
    let options = Options { sign_off, ..Options::default() };
    git.run(&[command(message, &options), vec!["--all"]].concat()).map(drop)
}

/// Commits a cherry-pick or a revert without open conflicts. Git allows no choice of files here, but it commits
/// only staged files. So this stages the files again, and leaves all other changes.
pub fn commit_operation(git: &Git, paths: &[&str], message: &str, sign_off: bool) -> Result<(), GitError> {
    // Git does not find a file again whose deletion is already staged.
    let deleted = git.run(&["diff", "--cached", "--name-only", "--no-renames", "--diff-filter=D", "-z"])?;
    let deleted = String::from_utf8_lossy(&deleted);
    let deleted: HashSet<&str> = deleted.split('\0').collect();
    let paths: Vec<_> = paths.iter().copied().filter(|path| !deleted.contains(path)).collect();
    // Without a path, `add --all` stages everything.
    if !paths.is_empty() {
        git.run_paths(&["add", "--all", "--force"], &paths)?;
    }
    git.run(&command(message, &Options { sign_off, ..Options::default() })).map(drop)
}

/// Returns the message that Git prepared for the operation, without its comments.
pub fn merge_message(git: &Git) -> String {
    let text = fs::read_to_string(git.git_path("MERGE_MSG")).unwrap_or_default();
    // Only the end is a comment. A line such as `#42: fix` belongs to the message.
    let text = text.split("\n# ------------------------ >8 ---").next().unwrap_or_default();
    let end = text.rfind("\n# Conflicts:\n#\t").unwrap_or(text.len());
    text[..end].trim().to_string()
}

pub fn last_message(git: &Git) -> String {
    git.text(&["log", "-1", "--format=%B"]).unwrap_or_default()
}

/// Returns the last different messages of commits in this repository, also of amended and dropped commits.
pub fn recent_messages(git: &Git) -> Vec<String> {
    // The reflog also has other moves of the branch, such as a pull. Without a commit, there is an error.
    let args = ["log", "-g", "-E", "--grep-reflog=^commit", "-n", "200", "-z", "--format=%B"];
    let out = git.run(&args).unwrap_or_default();
    let mut messages: Vec<String> = vec![];
    for message in String::from_utf8_lossy(&out).split('\0').map(str::trim_end) {
        if !message.is_empty() && !messages.iter().any(|other| other == message) {
            messages.push(message.into());
        }
    }
    messages.truncate(25);
    messages
}

/// Tells if the last commit is already on the upstream branch.
pub fn head_is_pushed(git: &Git) -> bool {
    git.run(&["merge-base", "--is-ancestor", "HEAD", "@{upstream}"]).is_ok()
}

/// Goes back to the committed content. A new file becomes unversioned and stays on disk.
pub fn revert(git: &Git, entry: &Entry) -> Result<(), GitError> {
    let restore = ["restore", "--source=HEAD", "--staged", "--worktree"];
    match &entry.kind {
        Kind::Added => git.run_paths(&["reset", "--quiet"], &[&entry.path]),
        // The old path of a case-only rename is the file itself.
        Kind::Renamed { from } if from.to_lowercase() != entry.path.to_lowercase() && git.is_on_disk(from) => {
            let output = format!("{from} exists again. A revert of the rename would overwrite it.");
            Err(GitError { command: "git restore".into(), output })
        }
        Kind::Renamed { from } => {
            git.run_paths(&["reset", "--quiet"], &[from, &entry.path])?;
            git.run_paths(&restore, &[from])
        }
        _ => git.run_paths(&restore, &[&entry.path]),
    }
    .map(drop)
}

pub fn mark_resolved(git: &Git, path: &str) -> Result<(), GitError> {
    git.run_paths(&["add", "--all"], &[path]).map(drop)
}

/// Finds markers with 7 or more characters, because Git writes longer ones for some conflicts.
pub fn has_conflict_markers(content: &[u8]) -> bool {
    let is_marker = |line: &[u8], mark: u8| {
        let size = line.iter().take_while(|byte| **byte == mark).count();
        size >= 7 && line.get(size) == Some(&b' ')
    };
    content.split(|byte| *byte == b'\n').any(|line| is_marker(line, b'<') || is_marker(line, b'>'))
}
