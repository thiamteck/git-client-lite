use crate::git::{Cancel, Git, GitError};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const CHANGED: &str = "The branch changed in the meantime. Try again.";

#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    /// The name without the remote, such as `feature/x`.
    pub name: String,
    pub remote: Option<String>,
    pub current: bool,
    /// The branch has a star. `mark_favorites` sets this.
    pub favorite: bool,
    /// The folder of another worktree that uses this branch.
    pub worktree: Option<PathBuf>,
}

impl Branch {
    pub fn full_ref(&self) -> String {
        match &self.remote {
            Some(remote) => format!("refs/remotes/{remote}/{}", self.name),
            None => format!("refs/heads/{}", self.name),
        }
    }

    /// The name for texts, such as `origin/feature/x`.
    pub fn label(&self) -> String {
        self.remote.iter().chain([&self.name]).cloned().collect::<Vec<_>>().join("/")
    }
}

/// Returns the local branches, and then the remote branches.
pub fn list(git: &Git) -> Result<Vec<Branch>, GitError> {
    let remotes = remotes(git)?;
    let text = git.text(&[
        "for-each-ref",
        "--format=%(HEAD)%(refname) %(symref)%00%(worktreepath)",
        "refs/heads",
        "refs/remotes",
    ])?;
    // On Windows, a new branch goes into an existing folder with other upper or lower case letters. Git then marks no
    // branch as the current one.
    let head = fs::read_to_string(git.git_path("HEAD")).unwrap_or_default().trim().to_lowercase();
    let is_head = |name: &str| head.strip_prefix("ref: ").is_some_and(|head| head == name.to_lowercase());
    let branch = |line: &str| {
        let (line, worktree) = line.split_once('\0')?;
        let (name, target) = line.get(1..)?.split_once(' ').unwrap_or((line.get(1..)?, ""));
        if let Some(short) = name.strip_prefix("refs/heads/") {
            let current = line.starts_with('*') || is_head(name);
            let worktree = (!current && !worktree.is_empty()).then(|| PathBuf::from(worktree));
            return Some(Branch { name: short.into(), remote: None, current, favorite: false, worktree });
        }
        // `origin/HEAD` only points to another branch.
        let name = name.strip_prefix("refs/remotes/").filter(|_| target.is_empty())?;
        // The name of a remote can contain a slash.
        let remote = remotes.iter().filter(|remote| name.starts_with(&format!("{remote}/"))).max_by_key(|r| r.len())?;
        Some(Branch {
            name: name[remote.len() + 1..].into(),
            remote: Some(remote.clone()),
            current: false,
            favorite: false,
            worktree: None,
        })
    };
    Ok(text.lines().filter_map(branch).collect())
}

pub fn has_default_star(name: &str) -> bool {
    ["main", "master"].contains(&name)
}

/// Sets `favorite` from the choices of the user, and puts the favorites first in "Local" and in each remote.
pub fn mark_favorites(branches: &mut [Branch], stars: &BTreeMap<String, bool>) {
    for branch in &mut *branches {
        let default = has_default_star(&branch.name);
        branch.favorite = stars.get(&branch.full_ref()).copied().unwrap_or(default);
    }
    for group in branches.chunk_by_mut(|a, b| a.remote == b.remote) {
        group.sort_by_key(|branch| !branch.favorite);
    }
}

pub(crate) fn remotes(git: &Git) -> Result<Vec<String>, GitError> {
    Ok(git.text(&["remote"])?.lines().map(String::from).collect())
}

/// Switches to a branch. For a remote branch, this creates a local one if there is none with its name.
pub fn switch(git: &Git, branch: &Branch) -> Result<(), GitError> {
    let exists = |name: &str| git.run(&["show-ref", "--verify", "--quiet", &format!("refs/heads/{name}")]).is_ok();
    match &branch.remote {
        Some(remote) if !exists(&branch.name) => {
            git.run(&["switch", "--quiet", "--track", "-c", &branch.name, &format!("{remote}/{}", branch.name)])
        }
        _ => git.run(&["switch", "--quiet", &branch.name]),
    }
    .map(drop)
}

/// Refuses a name such as `Feature/x` if a branch is in the folder `feature`. Windows has only one of these folders, so
/// Git shows the wrong name, and can lose the branch when it packs the names.
pub(crate) fn check_folder(git: &Git, name: &str) -> Result<(), GitError> {
    let branches = git.text(&["for-each-ref", "--format=%(refname)", "refs/heads"])?;
    for branch in branches.lines().filter_map(|branch| branch.strip_prefix("refs/heads/")) {
        for (end, _) in name.match_indices('/') {
            let (folder, own) = (branch.get(..=end), &name[..=end]);
            if let Some(folder) = folder.filter(|folder| *folder != own && folder.to_lowercase() == own.to_lowercase())
            {
                let output = format!("The branch folder {folder} exists. Use the same upper and lower case letters.");
                return Err(GitError { command: "git branch".into(), output });
            }
        }
    }
    Ok(())
}

/// Creates a branch and switches to it. Without a start, it starts at the current commit.
pub fn create(git: &Git, name: &str, start: Option<&str>) -> Result<(), GitError> {
    check_folder(git, name)?;
    let mut args = vec!["switch", "--quiet", "--no-track", "-c", name];
    args.extend(start);
    git.run(&args).map(drop)
}

/// Renames a local branch. The next push creates a branch with the new name on the same remote.
pub fn rename(git: &Git, old: &str, new: &str) -> Result<(), GitError> {
    if old == new {
        return Ok(());
    }
    check_folder(git, new)?;
    // On Windows, Git finds the old branch at the new name if only upper or lower case is different.
    let option = if old.to_lowercase() == new.to_lowercase() { "-M" } else { "-m" };
    git.run(&["branch", option, old, new])?;
    let upstream = format!("branch.{new}.merge");
    if git.run(&["config", "--get", &upstream]).is_ok() {
        git.run(&["config", "--unset", &upstream])?;
    }
    Ok(())
}

/// Counts the commits of a branch that are not in `HEAD`. If its upstream branch has all of them, this is 0.
pub fn unmerged(git: &Git, name: &str) -> Result<usize, GitError> {
    let branch = format!("refs/heads/{name}");
    let count = |other: &str| -> Result<usize, GitError> {
        Ok(git.text(&["rev-list", "--count", &branch, "--not", other, "--"])?.parse().unwrap_or(0))
    };
    let missing = count("HEAD")?;
    if missing > 0 && count(&format!("{name}@{{upstream}}")).is_ok_and(|count| count == 0) {
        return Ok(0);
    }
    Ok(missing)
}

/// Deletes a local branch. `count` is the number of unmerged commits that the user agreed to lose.
pub fn delete(git: &Git, name: &str, count: usize) -> Result<(), GitError> {
    if unmerged(git, name)? != count {
        let output = "The branch changed in the meantime. Try again.".into();
        return Err(GitError { command: "git branch".into(), output });
    }
    git.run(&["branch", "-D", name]).map(drop)
}

pub fn fetch(git: &Git, cancel: &Cancel) -> Result<(), GitError> {
    run_remote(git, &["fetch", "--all", "--prune"], cancel)
}

/// Tells if the current branch already has all commits of another branch.
pub fn is_merged(git: &Git, branch: &Branch) -> bool {
    git.run(&["merge-base", "--is-ancestor", &branch.full_ref(), "HEAD"]).is_ok()
}

/// Merges a branch into the current one. A merge that stops with conflicts is no error.
pub fn merge(git: &Git, branch: &Branch) -> Result<(), GitError> {
    // The full name cannot mean a tag, but Git would write it into the message.
    let message = match &branch.remote {
        Some(remote) => format!("Merge remote-tracking branch '{remote}/{}'", branch.name),
        None => format!("Merge branch '{}'", branch.name),
    };
    run_merge(git, &["-m", &message, &branch.full_ref()])
}

/// Merges a remote branch by its name for Git, such as `@{upstream}`.
pub fn merge_remote(git: &Git, name: &str) -> Result<(), GitError> {
    match name.strip_prefix("refs/remotes/") {
        // Git would write the full name into the message.
        Some(short) => run_merge(git, &["-m", &format!("Merge remote-tracking branch '{short}'"), name]),
        None => run_merge(git, &["--no-edit", name]),
    }
}

fn run_merge(git: &Git, args: &[&str]) -> Result<(), GitError> {
    let in_merge = || git.git_path("MERGE_HEAD").exists();
    let before = in_merge();
    git.run(&[&["merge", "--quiet"], args].concat()).map(drop).or_else(|error| {
        let started = !before && in_merge();
        let conflicts = started && git.run(&["ls-files", "-u"]).is_ok_and(|files| !files.is_empty());
        if conflicts { Ok(()) } else { Err(error) }
    })
}

/// Pulls only if no merge is necessary. For a merge, the app asks first.
/// Only the fetch can stop. A stop while Git writes files breaks the working tree, so this does not use `git pull`.
pub fn pull(git: &Git, cancel: &Cancel) -> Result<(), GitError> {
    git.run(&["rev-parse", "--verify", "--quiet", "@{upstream}"])
        .map_err(|_| GitError { command: "git pull".into(), output: "This branch has no upstream branch.".into() })?;
    run_remote(git, &["fetch"], cancel)?;
    git.run(&["merge", "--quiet", "--ff-only", "@{upstream}"]).map(drop)
}

/// Returns the current branch and commit, to find out later if they changed.
pub fn place(git: &Git) -> Result<(String, String), GitError> {
    let branch = fs::read_to_string(git.git_path("HEAD")).unwrap_or_default();
    Ok((branch, git.text(&["rev-parse", "HEAD"])?))
}

/// Fails if the current branch or commit is not the one that the user saw.
pub fn check_place(git: &Git, seen: &(String, String)) -> Result<(), GitError> {
    if place(git)? == *seen {
        return Ok(());
    }
    Err(GitError { command: "git rev-parse HEAD".into(), output: CHANGED.into() })
}

/// Returns the remote that a local branch belongs to.
pub fn remote_of(git: &Git, branch: &str) -> Option<String> {
    let remote = git.text(&["config", "--get", &format!("branch.{branch}.remote")]).ok()?;
    // The value `.` means a local branch.
    remotes(git).ok()?.contains(&remote).then_some(remote)
}

/// Returns the remote for the first push of the current branch, or for a tag.
pub fn push_remote(git: &Git) -> Result<String, GitError> {
    let error = |output: &str| Err(GitError { command: "git push".into(), output: output.into() });
    // The short name is different if a tag has the same name.
    let branch = git.text(&["symbolic-ref", "--quiet", "HEAD"]).unwrap_or_default();
    if let Some(remote) = remote_of(git, branch.trim_start_matches("refs/heads/")) {
        return Ok(remote);
    }
    let remotes = remotes(git)?;
    match remotes.as_slice() {
        [] => error("This repository has no remote."),
        [only] => Ok(only.clone()),
        _ if remotes.iter().any(|remote| remote == "origin") => Ok("origin".into()),
        _ => error("This branch has no upstream branch, and there is more than one remote."),
    }
}

/// Runs a command that can ask for an SSH passphrase. The helper of Git for Windows shows a window for it.
pub(crate) fn run_remote(git: &Git, args: &[&str], cancel: &Cancel) -> Result<(), GitError> {
    let mut git = git.clone();
    let helper = Path::new(&git.text(&["--exec-path"])?).join("../../bin/git-askpass.exe");
    if helper.exists() {
        git = git.with_env("SSH_ASKPASS", &helper).with_env("SSH_ASKPASS_REQUIRE", Path::new("force"));
    }
    git.run_cancellable(args, cancel).map(drop)
}
