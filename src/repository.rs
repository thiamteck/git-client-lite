//! Clones and creates repositories. No repository is open for these commands.

use crate::branches::run_remote;
use crate::git::{CANCELED, Cancel, Git, GitError, OpenError};
use crate::remotes::hide_password_in;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use std::{fs, io, thread};

/// Returns the name that Git gives to the folder of a clone.
pub fn folder_name(url: &str) -> String {
    let slashes = ['/', '\\'];
    let url = url.trim().trim_end_matches(slashes);
    let url = url.strip_suffix(".git").unwrap_or(url).trim_end_matches(slashes);
    url.rsplit(['/', '\\', ':']).next().unwrap_or_default().into()
}

/// Returns the path for a new folder, or the reason why the app cannot create it.
pub(crate) fn new_folder(parent: &Path, name: &str) -> Result<PathBuf, String> {
    if !parent.is_absolute() || !parent.is_dir() {
        return Err(format!("The folder {} does not exist.", parent.display()));
    }
    let mut parts = Path::new(name).components();
    let is_one_part = matches!((parts.next(), parts.next()), (Some(Component::Normal(part)), None) if part == name);
    // Windows removes the dots at the end, so `...` is the parent folder.
    if !is_one_part || name.ends_with('.') {
        return Err("The name of the new folder is not valid.".into());
    }
    Ok(parent.join(name))
}

/// Clones into a new or empty folder in `parent`, with the submodules. The result can have an error if Git got the
/// repository, but not all of its files. After any other error or a cancel, the folder is gone.
pub fn clone(url: &str, parent: &Path, name: &str, cancel: &Cancel) -> Result<(PathBuf, Option<GitError>), GitError> {
    let (url, name) = (url.trim(), name.trim());
    let error = |output: String| GitError { command: "git clone".into(), output };
    if url.is_empty() {
        return Err(error("The URL is empty.".into()));
    }
    let folder = new_folder(parent, name).map_err(error)?;
    make_folder(&folder).map_err(|e| error(format!("The app cannot create {}: {e}", folder.display())))?;
    let args = ["clone", "--quiet", "--recurse-submodules", "--", url, &folder.to_string_lossy()];
    let Err(failure) = run_remote(&Git::outside(parent), &args, cancel) else { return Ok((folder, None)) };
    let mut failure =
        GitError { command: hide_password_in(&failure.command, url), output: hide_password_in(&failure.output, url) };
    // Git removes its files after an error, but keeps a repository in which only some files are missing.
    if failure.output != CANCELED && folder.join(".git").exists() {
        return Ok((folder, Some(failure)));
    }
    if let Err(e) = remove_folder(&folder) {
        failure.output =
            format!("The folder {} is not complete. Delete it: {e}\n\n{}", folder.display(), failure.output);
    }
    Err(failure)
}

/// Creates a folder that belongs only to this clone. An empty folder gets replaced.
fn make_folder(folder: &Path) -> io::Result<()> {
    // For a link, `is_dir` is false.
    if folder.symlink_metadata().is_ok_and(|data| data.is_dir()) {
        fs::remove_dir(folder)?;
    }
    fs::create_dir(folder)
}

/// Windows can keep a file open for a moment after its program ends.
pub(crate) fn remove_folder(folder: &Path) -> io::Result<()> {
    for _ in 0..20 {
        if fs::remove_dir_all(folder).is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    fs::remove_dir_all(folder)
}

/// What a folder is before Git creates a repository in it.
#[derive(Debug, PartialEq)]
pub enum Place {
    Free,
    /// The main folder of a repository.
    Repository,
    /// A folder in the repository with this main folder.
    Inside(PathBuf),
}

pub fn check(folder: &Path) -> Result<Place, OpenError> {
    match Git::open(folder) {
        Ok(git) if git.root().canonicalize().ok() == folder.canonicalize().ok() => Ok(Place::Repository),
        Ok(git) => Ok(Place::Inside(git.root().into())),
        Err(OpenError::NotARepository(_)) => Ok(Place::Free),
        Err(error) => Err(error),
    }
}

pub fn create(folder: &Path) -> Result<(), GitError> {
    Git::outside(folder).run(&["init", "--quiet"]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_the_write_protected_files_of_git() {
        let parent = tempfile::tempdir().unwrap();
        let (folder, file) = (parent.path().join("a"), parent.path().join("a/pack"));
        fs::create_dir(&folder).unwrap();
        fs::write(&file, "x").unwrap();
        let mut rights = fs::metadata(&file).unwrap().permissions();
        rights.set_readonly(true);
        fs::set_permissions(&file, rights).unwrap();
        remove_folder(&folder).unwrap();
        assert!(!folder.exists());
    }
}
