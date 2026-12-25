use crate::common::TestRepo;
use git_client_lite::files::{Row, change_rows, list, rows};
use std::collections::HashSet;

fn paths() -> Vec<String> {
    ["b.txt", "src/ui/a.rs", "src/Z.rs", "A.txt"].map(String::from).to_vec()
}

fn names(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|row| row.name.as_str()).collect()
}

#[test]
fn closed_folders() {
    let rows = rows(&paths(), &HashSet::new(), "");
    assert_eq!(names(&rows), ["src", "A.txt", "b.txt"]);
    assert_eq!(rows[0], Row { depth: 0, name: "src".into(), path: "src".into(), folder: true, open: false });
}

#[test]
fn open_folders() {
    let open = HashSet::from(["src".to_string()]);
    assert_eq!(names(&rows(&paths(), &open, "")), ["src", "ui", "Z.rs", "A.txt", "b.txt"]);
    let open = HashSet::from(["src".to_string(), "src/ui".to_string()]);
    let rows = rows(&paths(), &open, "");
    assert_eq!(names(&rows), ["src", "ui", "a.rs", "Z.rs", "A.txt", "b.txt"]);
    assert_eq!(rows[2], Row { depth: 2, name: "a.rs".into(), path: "src/ui/a.rs".into(), folder: false, open: false });
}

#[test]
fn a_filter_opens_the_parents() {
    let rows = rows(&paths(), &HashSet::new(), "A.R");
    assert_eq!(names(&rows), ["src", "ui", "a.rs"]);
    assert!(rows[0].open && rows[1].open);
}

#[test]
fn a_filter_ignores_folder_names() {
    assert_eq!(rows(&paths(), &HashSet::new(), "src"), []);
}

#[test]
fn changes_as_a_tree() {
    let paths = ["src/main/java/B.java", "src/main/java/a.java", "docs/x/y.md", "docs/z.md", "top"];
    let open = change_rows(&paths, true, &|_| false);
    assert_eq!(names(&open), ["docs", "x", "y.md", "z.md", "src\\main\\java", "a.java", "B.java", "top"]);
    assert_eq!(open.iter().map(|row| row.depth).collect::<Vec<_>>(), [0, 1, 2, 1, 0, 1, 1, 0]);
    assert_eq!((open[4].path.as_str(), open[5].path.as_str()), ("src/main/java", "src/main/java/a.java"));

    let closed = change_rows(&paths, true, &|folder| folder == "src/main/java");
    assert_eq!(names(&closed), ["docs", "x", "y.md", "z.md", "src\\main\\java", "top"]);
    assert!(closed[4].folder && !closed[4].open);
}

#[test]
fn changes_as_a_flat_list_keep_their_order() {
    let rows = change_rows(&["src/b", "a"], false, &|_| true);
    assert_eq!(names(&rows), ["b", "a"]);
    assert!(rows.iter().all(|row| row.depth == 0 && !row.folder));
}

#[test]
fn lists_tracked_and_unversioned_files() {
    let repo = TestRepo::new();
    repo.write("tracked", "x");
    repo.write(".gitignore", "ignored\n");
    repo.commit_all("one");
    repo.write("folder/新", "x");
    repo.write("ignored", "x");
    let mut files = list(&repo.git).unwrap();
    files.sort();
    assert_eq!(files, [".gitignore", "folder/新", "tracked"]);
}

#[test]
fn a_conflicted_file_is_listed_once() {
    assert_eq!(list(&TestRepo::conflict().git).unwrap(), ["a"]);
}
