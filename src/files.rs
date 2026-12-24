use crate::git::{Git, GitError};
use std::collections::{BTreeMap, HashSet};

/// Returns all tracked and unversioned files.
pub fn list(git: &Git) -> Result<Vec<String>, GitError> {
    let out = git.run(&["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--deduplicate"])?;
    let text = String::from_utf8_lossy(&out);
    Ok(text.split('\0').filter(|path| !path.is_empty()).map(String::from).collect())
}

/// One visible line of the file tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub depth: usize,
    pub name: String,
    pub path: String,
    pub folder: bool,
    pub open: bool,
}

/// The keys sort without case, with the exact name as a second part for names that differ only in case.
#[derive(Default)]
struct Folder<'a> {
    folders: BTreeMap<(String, &'a str), Folder<'a>>,
    files: BTreeMap<(String, &'a str), &'a str>,
}

/// Returns the visible lines. A filter compares file names, and it opens all folders.
pub fn rows(paths: &[String], open: &HashSet<String>, filter: &str) -> Vec<Row> {
    let filter = filter.to_lowercase();
    let mut root = Folder::default();
    for path in paths {
        let (parents, name) = path.rsplit_once('/').unwrap_or(("", path));
        if !name.to_lowercase().contains(&filter) {
            continue;
        }
        let mut folder = &mut root;
        for part in parents.split('/').filter(|part| !part.is_empty()) {
            folder = folder.folders.entry((part.to_lowercase(), part)).or_default();
        }
        folder.files.insert((name.to_lowercase(), name), path);
    }
    let mut rows = vec![];
    root.add_rows("", 0, &|path| !filter.is_empty() || open.contains(path), &mut rows);
    rows
}

impl Folder<'_> {
    fn add_rows(&self, parent: &str, depth: usize, is_open: &dyn Fn(&str) -> bool, rows: &mut Vec<Row>) {
        for ((_, name), folder) in &self.folders {
            let path = if parent.is_empty() { name.to_string() } else { format!("{parent}/{name}") };
            let open = is_open(&path);
            rows.push(Row { depth, name: name.to_string(), path: path.clone(), folder: true, open });
            if open {
                folder.add_rows(&path, depth + 1, is_open, rows);
            }
        }
        for ((_, name), path) in &self.files {
            rows.push(Row { depth, name: name.to_string(), path: path.to_string(), folder: false, open: false });
        }
    }
}
