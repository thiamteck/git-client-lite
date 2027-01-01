//! Worktrees: more folders of the same repository, each with its own branch.

use crate::branches::{Branch, check_folder};
use crate::git::{Git, GitError};
use crate::repository::{new_folder, remove_folder};
use crate::status::{Operation, operation};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Worktree {
    pub folder: PathBuf,
    /// The name without `refs/heads/`.
    pub branch: Option<String>,
    pub head: String,
    /// The folder with the repository itself. Git cannot delete it.
    pub main: bool,
    /// The repository has no files of its own there.
    pub bare: bool,
    pub current: bool,
    /// The folder is gone, or it is on a drive that is not connected.
    pub missing: bool,
}

/// Returns all worktrees. The main one is the first.
pub fn list(git: &Git) -> Result<Vec<Worktree>, GitError> {
    let text = git.text(&["worktree", "list", "--porcelain"])?;
    let mut all: Vec<Worktree> = vec![];
    for line in text.lines() {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if key == "worktree" {
            let (folder, main) = (PathBuf::from(value), all.is_empty());
            let missing = !main && !folder.join(".git").exists();
            all.push(Worktree { current: same(&folder, git.root()), folder, main, missing, ..Worktree::default() });
        }
        let Some(worktree) = all.last_mut() else { continue };
        match key {
            "HEAD" => worktree.head = value.into(),
            "bare" => worktree.bare = true,
            "branch" => worktree.branch = Some(value.strip_prefix("refs/heads/").unwrap_or(value).into()),
            _ => {}
        }
    }
    Ok(all)
}

/// What nobody can get back after the delete of a worktree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Losses {
    /// Changed and new files.
    pub changed: Vec<String>,
    /// A merge, a rebase, or another operation is not complete.
    pub open: bool,
    /// The Git folder of the worktree has the repositories of its submodules.
    pub submodules: bool,
    /// The number of commits that no branch and no tag has.
    pub commits: usize,
    /// Ignored files, and files that Git does not compare because of a flag of the user.
    pub ignored: Vec<String>,
}

impl Losses {
    /// Returns the reason why the app does not delete the worktree.
    pub fn refusal(&self) -> Option<String> {
        if self.open {
            return Some("A merge, a rebase, or another operation is not complete there.".into());
        }
        if !self.changed.is_empty() {
            return Some(format!("It has changes that are not in a commit:\n\n{}", names(&self.changed)));
        }
        if self.submodules {
            return Some("It has a submodule, and the commits in it can be only there.".into());
        }
        let commits = if self.commits == 1 { "1 commit".into() } else { format!("{} commits", self.commits) };
        (self.commits > 0).then(|| format!("It has {commits} that no branch has. Create a branch there first."))
    }
}

/// Returns at most 10 names, one in each line.
pub fn names(names: &[String]) -> String {
    let mut text = names[..names.len().min(10)].join("\n");
    if names.len() > 10 {
        text += &format!("\nand {} more", names.len() - 10);
    }
    text
}

pub fn losses(git: &Git, worktree: &Worktree) -> Result<Losses, GitError> {
    if !worktree.folder.join(".git").exists() {
        return Ok(Losses::default());
    }
    let error = |_| failed(format!("Git cannot open {}.", worktree.folder.display()));
    let there = Git::open(&worktree.folder).map_err(error)?;
    // The user can move a worktree, and then put another repository there. The rename in `remove` hides this from Git.
    let link = fs::read_to_string(there.git_path("gitdir")).unwrap_or_default();
    if !same(&there.common_path(""), &git.common_path(""))
        || !same(&there.git_path(link.trim()), &worktree.folder.join(".git"))
    {
        let text = format!("The folder {} now has another repository or worktree.", worktree.folder.display());
        return Err(failed(text));
    }
    for other in list(git)? {
        if other.folder != worktree.folder && is_inside(&other.folder, &worktree.folder) {
            return Err(failed(format!("The worktree {} is in this folder.", other.folder.display())));
        }
    }
    let mut losses = Losses::default();
    // The settings of the user can hide files, and then `git worktree remove` deletes them without a word.
    // Without long paths, Git before 2.53 leaves out the files in a very deep folder.
    let long = ["-c", "core.longpaths=true", "status"];
    let options = ["--porcelain", "-z", "--untracked-files=normal", "--ignored=traditional", "--no-renames"];
    let out = there.run(&[&long, &options[..], &["--ignore-submodules=none"]].concat())?;
    for record in String::from_utf8_lossy(&out).split('\0').filter(|record| record.len() > 3) {
        let list = if record.starts_with("!!") { &mut losses.ignored } else { &mut losses.changed };
        list.push(record[3..].into());
    }
    // A small letter stands for `--assume-unchanged`, and `S` for `--skip-worktree`.
    let out = there.run(&["ls-files", "-v", "-z"])?;
    let out = String::from_utf8_lossy(&out);
    let flagged = out.split('\0').filter(|record| record.starts_with(|c: char| c.is_ascii_lowercase() || c == 'S'));
    let flagged = flagged.filter_map(|record| record.get(2..)).filter(|path| there.is_on_disk(path));
    losses.ignored.extend(flagged.map(String::from));
    losses.open = operation(&there) != Operation::None || there.git_path("BISECT_LOG").exists();
    // A repository in the worktree can have its Git folder in it. In the index, its mode is 160000.
    let out = there.run(&["ls-files", "--stage", "-z"])?;
    let out = String::from_utf8_lossy(&out);
    let mut nested = out.split('\0').filter(|record| record.starts_with("160000 "));
    losses.submodules = there.git_path("modules").exists()
        || nested
            .any(|record| record.split_once('\t').is_some_and(|(_, path)| there.is_on_disk(&format!("{path}/.git"))));
    if there.has_commits() {
        let count = there.text(&["rev-list", "--count", "HEAD", "--not", "--branches", "--tags", "--remotes"])?;
        losses.commits = count.parse().unwrap_or(usize::MAX);
    }
    Ok(losses)
}

/// Deletes a worktree, if it loses only what the user saw. Its branch stays.
pub fn remove(git: &Git, worktree: &Worktree, seen: &Losses) -> Result<(), GitError> {
    let now = losses(git, worktree)?;
    if let Some(reason) = now.refusal() {
        return Err(failed(reason));
    }
    let folder = &worktree.folder;
    if now != *seen || worktree.missing == folder.join(".git").exists() {
        return Err(failed("The files in the worktree changed in the meantime. Try again.".into()));
    }
    let forget = || git.run(&["worktree", "remove", "--", &folder.to_string_lossy()]).map(drop);
    if worktree.missing {
        return forget();
    }
    // Before version 2.56, Git deletes the files behind a link, which can be outside of the worktree. With another name
    // for the folder, Git removes only its own entry. Windows does not rename a folder with a file that is in use.
    let mut old = folder.clone().into_os_string();
    old.push(".deleted");
    if Path::new(&old).symlink_metadata().is_ok() {
        return Err(failed(format!("{} exists already. Rename or delete it first.", Path::new(&old).display())));
    }
    fs::rename(folder, &old).map_err(|error| {
        failed(format!("Another program uses the folder {}. Nothing was deleted.\n\n{error}", folder.display()))
    })?;
    if let Err(error) = forget() {
        fs::rename(&old, folder).map_err(|error| failed(format!("The worktree is now in {old:?}. {error}")))?;
        return Err(error);
    }
    remove_folder(Path::new(&old)).map_err(|error| failed(format!("A part of the folder is left in {old:?}. {error}")))
}

/// Creates a worktree in a new folder. Without a new name, it uses the local branch itself.
pub fn add(git: &Git, from: &Branch, new: &str, parent: &Path, folder: &str) -> Result<PathBuf, GitError> {
    let (new, name) = (new.trim(), folder.trim());
    let folder = new_folder(parent, name).map_err(failed)?;
    if fs::read_dir(&folder).is_ok_and(|mut files| files.next().is_some()) || folder.is_file() {
        return Err(failed(format!("The folder {} is not empty.", folder.display())));
    }
    for other in list(git)? {
        // The folder of a bare repository can be the parent of all worktrees.
        if !other.bare && is_inside(parent, &other.folder) {
            return Err(failed(format!("This folder is in the worktree {}.", other.folder.display())));
        }
    }
    let (path, start) = (folder.to_string_lossy(), from.full_ref());
    // After an error of the hook `post-checkout`, Git keeps the complete worktree.
    let exists_now = || folder.join(".git").exists();
    if new.is_empty() {
        // With the full name, Git uses only the commit of the branch.
        let result = git.run(&["worktree", "add", "--quiet", "--", &path, &from.name]);
        return if exists_now() { Ok(folder) } else { result.map(|_| folder) };
    }
    check_folder(git, new)?;
    let branch = format!("refs/heads/{new}");
    let exists = || git.run(&["show-ref", "--verify", "--quiet", &branch]).is_ok();
    if exists() {
        return Err(failed(format!("The branch {new} exists already.")));
    }
    let track = if from.remote.is_some() { "--track" } else { "--no-track" };
    if let Err(error) = git.run(&["worktree", "add", "--quiet", track, "-b", new, "--", &path, &start]) {
        if exists_now() {
            return Ok(folder);
        }
        // Git removes the folder after an error, but not always the branch. It refuses this if the worktree exists.
        if exists() {
            let _ = git.run(&["branch", "--quiet", "-D", "--", new]);
        }
        return Err(error);
    }
    Ok(folder)
}

fn same(a: &Path, b: &Path) -> bool {
    a.canonicalize().is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
}

/// Tells if a folder is the other folder, or somewhere in it.
fn is_inside(folder: &Path, other: &Path) -> bool {
    folder.canonicalize().is_ok_and(|folder| other.canonicalize().is_ok_and(|other| folder.starts_with(other)))
}

/// Returns the name, or the first free one of `name-2`, `name-3`, and so on.
pub fn free_name(name: &str, branches: &[Branch]) -> String {
    // On Windows, two names that differ only in upper and lower case are the same.
    let used = |name: &str| branches.iter().any(|b| b.remote.is_none() && b.name.to_lowercase() == name.to_lowercase());
    let numbers = (2..).map(|i| format!("{name}-{i}"));
    std::iter::once(name.to_string()).chain(numbers).find(|name| !used(name)).unwrap()
}

/// Returns a folder name that Windows accepts, such as `shop-feature-a`.
pub fn folder_name(main: &Path, branch: &str) -> String {
    let main = main.file_name().map_or("worktree".into(), |name| name.to_string_lossy());
    let branch = branch.replace(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c), "-");
    format!("{main}-{branch}").trim_end_matches(['.', ' ', '-']).into()
}

fn failed(output: String) -> GitError {
    GitError { command: "git worktree".into(), output }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_names() {
        let branch = |name: &str, remote: Option<&str>| Branch {
            name: name.into(),
            remote: remote.map(String::from),
            current: false,
            favorite: false,
            worktree: None,
        };
        let branches = [branch("main", None), branch("Main-2", None), branch("x", Some("origin"))];
        assert_eq!(["main", "x"].map(|name| free_name(name, &branches)), ["main-3", "x"]);
        let shop = Path::new("C:\\work\\shop");
        for (name, folder) in
            [("feature/a", "shop-feature-a"), ("a:b", "shop-a-b"), ("CON", "shop-CON"), ("v1.", "shop-v1")]
        {
            assert_eq!(folder_name(shop, name), folder);
        }
        assert_eq!((folder_name(shop, ""), folder_name(Path::new("C:\\"), "a")), ("shop".into(), "worktree-a".into()));
    }
}
