use crate::common::TestRepo;
use git_client_lite::commit::{Options, commit};
use git_client_lite::diff::file_blocks;
use git_client_lite::part::Choice;
use git_client_lite::patch::*;
use git_client_lite::status::{self, Entry, Kind};
use std::collections::HashMap;
use std::fs;
use std::os::windows::fs::OpenOptionsExt;

/// Settings that change what `git diff` and `git show` write.
const SETTINGS: [(&str, &str); 11] = [
    ("diff.noprefix", "true"),
    ("diff.mnemonicPrefix", "true"),
    ("diff.external", "false"),
    ("diff.renames", "false"),
    ("diff.context", "0"),
    ("diff.submodule", "log"),
    ("color.ui", "always"),
    ("core.quotePath", "true"),
    ("format.pretty", "oneline"),
    ("log.showSignature", "true"),
    ("log.showRoot", "false"),
];

/// The names and the bytes of files.
type Files = Vec<(String, Vec<u8>)>;

fn write(repo: &TestRepo, path: &str, bytes: &[u8]) {
    repo.write(path, "");
    fs::write(repo.git.root().join(path), bytes).unwrap();
}

/// Returns the content of all files in the last commit and on the disk.
fn files(repo: &TestRepo) -> Files {
    repo.sh(&["add", "-A"]);
    let names = repo.sh(&["ls-files"]);
    names.lines().map(|name| (name.into(), fs::read(repo.git.root().join(name)).unwrap())).collect()
}

fn state(repo: &TestRepo) -> (Vec<u8>, String, String) {
    let status = repo.sh(&["--no-optional-locks", "status", "--porcelain"]);
    (fs::read(repo.git.git_path("index")).unwrap(), status, repo.sh(&["reflog"]))
}

fn lines(change: &str) -> String {
    (1..=9).map(|i| format!("line {i}\n")).collect::<String>() + change
}

#[test]
fn a_patch_makes_the_same_files() {
    let repo = TestRepo::new();
    repo.write("windows.txt", "one\r\ntwo\r\n");
    repo.write("no end.txt", "one\ntwo");
    repo.write("gone.txt", "gone\n");
    repo.write("old.txt", &lines("old\n"));
    write(&repo, "data.bin", &[0, 1, 2, 255]);
    repo.write("中文/文件.txt", "一\n");
    repo.commit_all("base");
    let clone = TestRepo::clone_of(repo.git.root());
    let commit_time = fs::metadata(repo.git.root().join("中文/文件.txt")).unwrap().modified().unwrap();

    repo.write("windows.txt", "one\r\nTWO\r\n");
    repo.write("no end.txt", "one\nTWO");
    repo.delete("gone.txt");
    repo.sh(&["mv", "old.txt", "new.txt"]);
    repo.write("new.txt", &lines("new\n"));
    write(&repo, "data.bin", &[0, 9, 2, 254, 7]);
    repo.write("中文/文件.txt", "二\n");
    repo.write("fresh.txt", "fresh\n");
    for (name, value) in SETTINGS {
        repo.sh(&["config", name, value]);
    }
    // With an edit in the second of the commit and the same size, `git status` writes to the index. This happens by chance
    // on a fast computer.
    for file in [repo.git.root().join("中文/文件.txt"), repo.git.git_path("index")] {
        fs::File::options().write(true).open(file).unwrap().set_modified(commit_time).unwrap();
    }
    let before = state(&repo);
    let patch = of_changes(&repo.git, &status::load(&repo.git).unwrap().entries, &HashMap::new()).unwrap();
    assert_eq!(state(&repo), before);
    assert!(!repo.git.git_path("lite-patch-index").exists());

    clone.git.run_input(&["apply", "-"], patch).unwrap();
    assert_eq!(files(&clone), files(&repo));
}

#[test]
fn a_patch_has_only_the_chosen_blocks() {
    let repo = TestRepo::new();
    repo.write("a", &format!("x\n{}x\n", lines("")));
    repo.write("b", "b\n");
    repo.commit_all("base");
    let clone = TestRepo::clone_of(repo.git.root());
    repo.write("a", &format!("y\n{}y\n", lines("")));
    repo.write("b", "staged\n");
    repo.sh(&["add", "b"]);
    let mut entries = status::load(&repo.git).unwrap().entries;
    entries.retain(|entry| entry.path == "a");
    let mut choice = Choice::new(&file_blocks(&repo.git, &entries[0]).unwrap().blocks, false);
    choice.set_blocks(&[1], true);
    let parts = HashMap::from([("a".to_string(), choice)]);

    let patch = of_changes(&repo.git, &entries, &parts).unwrap();
    clone.git.run_input(&["apply", "-"], patch).unwrap();
    assert_eq!(clone.read("a"), format!("x\n{}y\n", lines("")));
    assert_eq!(clone.sh(&["status", "--porcelain"]), " M a");

    repo.write("a", &format!("y\n{}z\n", lines("")));
    let error = of_changes(&repo.git, &entries, &parts).unwrap_err();
    assert!(error.output.contains("\na\n"), "{}", error.output);
}

#[test]
fn a_patch_of_a_commit() {
    let repo = TestRepo::new();
    repo.write("old.txt", &lines("old\n"));
    repo.write(".mailmap", "Other <other@example.invalid> <zoe@example.invalid>\n");
    repo.sh(&["add", "-A"]);
    let author = "Zoë 文 <zoe@example.invalid>";
    repo.sh(&["commit", "-q", "--author", author, "-m", "Erste Änderung 文\n\nMore text.\n\nLast line."]);
    repo.sh(&["mv", "old.txt", "new.txt"]);
    repo.write("new.txt", &lines("new\r\n"));
    write(&repo, "data.bin", &[0, 1, 2, 255]);
    repo.sh(&["add", "-A"]);
    repo.sh(&["commit", "-q", "--author", author, "-m", "Second"]);
    for (name, value) in SETTINGS {
        repo.sh(&["config", name, value]);
    }

    let clone = TestRepo::new();
    clone.sh(&["commit", "-q", "--allow-empty", "-m", "empty"]);
    for commit in ["HEAD~1", "HEAD"] {
        let hash = repo.sh(&["rev-parse", commit]);
        let patch = of_commit(&repo.git, &hash).unwrap();
        clone.git.run_input(&["am", "-q", "--keep-cr"], patch).unwrap();
        let of = |repo: &TestRepo, commit| {
            repo.sh(&[
                "-c",
                "color.ui=false",
                "log",
                "-1",
                "--no-show-signature",
                "--format=%T%n%an <%ae> %ad%n%B",
                commit,
            ])
        };
        assert_eq!(of(&clone, "HEAD"), of(&repo, commit));
    }
}

/// Returns the names and the bytes of all files on the disk outside `.git`, and the state of the repository.
fn everything(repo: &TestRepo) -> (Files, String, String) {
    let names = repo.sh(&["ls-files", "--cached", "--others", "--deduplicate"]);
    let read = |name: &str| (name.to_string(), fs::read(repo.git.root().join(name)).unwrap_or_default());
    let staged = repo.sh(&["ls-files", "--stage"]);
    (names.lines().map(read).collect(), staged, repo.sh(&["status", "--porcelain"]))
}

#[test]
fn applies_all_or_nothing() {
    let repo = TestRepo::new();
    for name in ["a", "b", "c"] {
        repo.write(name, "one\n");
    }
    repo.commit_all("base");
    let change = |name: &str, old: &str| {
        format!("diff --git a/{name} b/{name}\n--- a/{name}\n+++ b/{name}\n@@ -1 +1 @@\n-{old}\n+two\n")
    };
    let new = |name: &str| {
        format!(
            "diff --git a/{name} b/{name}\nnew file mode 100644\n--- /dev/null\n+++ b/{name}\n@@ -0,0 +1 @@\n+new\n"
        )
    };
    repo.write("exists", "mine\n");
    let config = fs::read(repo.git.git_path("config")).unwrap();
    let before = everything(&repo);
    let good = change("a", "one") + &new("fresh");
    for (bad, name) in [
        (change("c", "other"), "c"),
        (new("exists"), "exists"),
        (new("../evil.txt"), "evil.txt"),
        (new(".git/evil"), ".git/evil"),
        (change(".git/config", "one"), ".git/config"),
    ] {
        let error = apply(&repo.git, (good.clone() + &bad).into_bytes()).unwrap_err();
        assert!(error.output.contains(name), "{}", error.output);
        assert_eq!(everything(&repo), before, "{name}");
    }
    assert!(apply(&repo.git, b"no patch".to_vec()).is_err());
    assert!(!repo.git.root().parent().unwrap().join("evil.txt").exists());
    assert!(!repo.git.git_path("evil").exists());
    assert_eq!(fs::read(repo.git.git_path("config")).unwrap(), config);

    apply(&repo.git, (good + &change("b", "one")).into_bytes()).unwrap();
    assert_eq!([repo.read("a"), repo.read("b"), repo.read("fresh")], ["two\n", "two\n", "new\n"]);
}

#[test]
fn new_files_are_changes() {
    let repo = TestRepo::new();
    repo.write("old 文", &lines("old\n"));
    repo.write(".gitignore", "*.log\n");
    repo.commit_all("base");
    let clone = TestRepo::clone_of(repo.git.root());
    repo.sh(&["mv", "old 文", "new 文"]);
    repo.write("new 文", &lines("new\n"));
    repo.write("dir/fresh [x]", "fresh\n");
    repo.write("dir/a.log", "log\n");
    repo.sh(&["add", "-f", "-A", "dir/a.log"]);
    let patch = of_changes(&repo.git, &status::load(&repo.git).unwrap().entries, &HashMap::new()).unwrap();

    clone.write("other", "mine\n");
    apply(&clone.git, patch).unwrap();
    let entries = status::load(&clone.git).unwrap().entries;
    let kind = |path: &str| entries.iter().find(|entry| entry.path == path).map(|entry| entry.kind.clone());
    assert_eq!(kind("new 文"), Some(Kind::Renamed { from: "old 文".into() }));
    assert_eq!([kind("dir/fresh [x]"), kind("dir/a.log")], [Some(Kind::Added), Some(Kind::Added)]);
    assert_eq!(kind("other"), Some(Kind::Unversioned));
    let tracked: Vec<Entry> = entries.into_iter().filter(|entry| entry.kind != Kind::Unversioned).collect();
    commit(&clone.git, &tracked, &HashMap::new(), "all", &Options::default()).unwrap();
    assert_eq!(clone.sh(&["ls-tree", "-r", "HEAD", "--name-only", "-z"]).matches('\0').count(), 4);
    assert_eq!(clone.sh(&["status", "--porcelain"]), "?? other");
}

#[test]
fn line_ends_of_the_clipboard() {
    for (end, autocrlf) in [("\n", "false"), ("\r\n", "false"), ("\r\n", "true")] {
        let repo = TestRepo::new();
        repo.sh(&["config", "core.autocrlf", autocrlf]);
        // A removed SQL comment looks like the name of a file in a patch.
        let text = |change: &str| format!("one\n-- {change}\n++ {change}\n{change}\n").replace('\n', end);
        repo.write("a", &text("old"));
        repo.commit_all("base");
        repo.write("a", &text("new"));
        let patch = of_changes(&repo.git, &status::load(&repo.git).unwrap().entries, &HashMap::new()).unwrap();
        let patch = String::from_utf8(patch).unwrap();
        let windows = patch.replace("\r\n", "\n").replace('\n', "\r\n");
        for patch in [patch, windows] {
            repo.sh(&["checkout", "-q", "a"]);
            assert_eq!(repo.read("a"), text("old"));
            apply(&repo.git, patch.clone().into_bytes()).unwrap();
            assert_eq!(repo.read("a"), text("new"), "{patch:?}");
        }
    }
}

#[test]
fn a_locked_file_loses_no_edit() {
    let repo = TestRepo::new();
    let names = ["a", "b", "c", "dir/gone", "old"];
    // Without different texts, Git takes the deleted file for the source of the rename.
    let content = |name: &str, last: &str| format!("{name}\n").repeat(9) + last + "\n";
    for name in names {
        repo.write(name, &content(name, "one"));
    }
    repo.commit_all("base");
    for name in names {
        repo.write(name, &content(name, "two"));
    }
    repo.write("new", "new\n");
    repo.delete("dir/gone");
    repo.sh(&["mv", "old", "renamed"]);
    let patch = of_changes(&repo.git, &status::load(&repo.git).unwrap().entries, &HashMap::new()).unwrap();
    repo.sh(&["reset", "-q", "--hard"]);
    repo.sh(&["clean", "-fdq"]);
    // Edits that are not committed, and that do not stop the patch.
    for name in ["a", "b", "c", "old"] {
        repo.write(name, &("edit\n".to_string() + &content(name, "one")));
    }
    let before = everything(&repo);
    // 1 lets other programs read the file, and 0 nothing. Nobody can write or delete it.
    for (name, share) in [("a", 1), ("b", 1), ("c", 1), ("old", 1), ("dir/gone", 1), ("b", 0)] {
        let lock = fs::OpenOptions::new().read(true).share_mode(share).open(repo.git.root().join(name)).unwrap();
        let error = apply(&repo.git, patch.clone()).unwrap_err();
        assert!(error.output.contains(name.rsplit('/').next().unwrap()), "{}", error.output);
        drop(lock);
        assert_eq!(everything(&repo), before, "{name}");
    }
    apply(&repo.git, patch).unwrap();
    assert!(repo.read("c").starts_with("edit\n") && repo.read("c").ends_with("two\n"));
}

#[test]
fn a_failed_write_changes_nothing() {
    let repo = TestRepo::new();
    for name in ["a", "z"] {
        repo.write(name, "one\n");
    }
    repo.commit_all("base");
    repo.write("folder", "file\n");
    let before = everything(&repo);
    let change =
        |name: &str| format!("diff --git a/{name} b/{name}\n--- a/{name}\n+++ b/{name}\n@@ -1 +1 @@\n-one\n+two\n");
    // Git does not create this file, changes the others, and reports a success.
    let new = "diff --git a/folder/new b/folder/new\nnew file mode 100644\n--- /dev/null\n+++ b/folder/new\n\
               @@ -0,0 +1 @@\n+new\n";
    let error = apply(&repo.git, (change("a") + new + &change("z")).into_bytes()).unwrap_err();
    assert!(error.output.contains("folder/new"), "{}", error.output);
    assert_eq!(everything(&repo), before);
}

#[test]
fn a_patch_removes_an_empty_submodule() {
    let repo = TestRepo::new();
    repo.write("a", "one\n");
    repo.commit_all("base");
    let head = repo.sh(&["rev-parse", "HEAD"]);
    let head = head.trim();
    repo.sh(&["update-index", "--add", "--cacheinfo", &format!("160000,{head},libs/sub")]);
    repo.sh(&["commit", "-qm", "submodule"]);
    fs::create_dir_all(repo.git.root().join("libs/sub")).unwrap();
    let patch = format!(
        "diff --git a/libs/sub b/libs/sub\ndeleted file mode 160000\nindex {head}..{}\n--- a/libs/sub\n+++ /dev/null\n\
         @@ -1 +0,0 @@\n-Subproject commit {head}\n",
        "0".repeat(40)
    );
    apply(&repo.git, patch.into_bytes()).unwrap();
    assert!(!repo.git.root().join("libs/sub").exists());
}

#[test]
fn a_whitespace_setting_does_not_stop_a_patch() {
    let repo = TestRepo::new();
    repo.write("a", "one\n");
    repo.commit_all("base");
    repo.write("a", "two  \n");
    repo.write("new", "new \n");
    let patch = of_changes(&repo.git, &status::load(&repo.git).unwrap().entries, &HashMap::new()).unwrap();
    repo.sh(&["checkout", "-q", "a"]);
    repo.delete("new");
    repo.sh(&["config", "apply.whitespace", "error"]);
    apply(&repo.git, patch).unwrap();
    assert_eq!(repo.sh(&["status", "--porcelain"]), " M a\n A new");
}
