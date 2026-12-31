use crate::common::TestRepo;
use git_client_lite::ignore::{File, add};
use std::fs;

/// The unversioned files that Git still shows.
fn visible(repo: &TestRepo) -> String {
    repo.sh(&["ls-files", "--others", "--exclude-standard"])
}

#[test]
fn ignores_exactly_one_path() {
    let repo = TestRepo::new();
    for name in ["we ird[1]#.txt", "we ird1#.txt", "!bang", "#hash", "größe.txt", "sub/a", "sub/deep/a", "deep/a"] {
        repo.write(name, "x");
    }
    for path in ["we ird[1]#.txt", "!bang", "#hash", "größe.txt", "sub/a", "deep/"] {
        assert!(add(&repo.git, path, File::Shared).unwrap(), "{path}");
    }
    assert_eq!(visible(&repo), ".gitignore\nsub/deep/a\nwe ird1#.txt");
}

#[test]
fn keeps_the_lines_of_the_user() {
    let repo = TestRepo::new();
    for (old, new) in [
        ("", "/a\n"),
        ("*.log\n", "*.log\n/a\n"),
        ("*.log", "*.log\n/a\n"),
        ("*.log\r\nb", "*.log\r\nb\r\n/a\r\n"),
        ("/a\r\nb\r\n", "/a\r\nb\r\n"),
        // A later rule in the same file cancels the first line.
        ("/a\n!/a\n", "/a\n!/a\n/a\n"),
        // For Git, a tab is a part of the name.
        ("/a\t\n", "/a\t\n/a\n"),
    ] {
        repo.write("a", "x");
        repo.write(".gitignore", old);
        assert!(add(&repo.git, "a", File::Shared).unwrap());
        assert_eq!(repo.read(".gitignore"), new);
    }
}

#[test]
fn tells_if_another_rule_wins() {
    let repo = TestRepo::new();
    repo.write("sub/a", "x");
    repo.write("sub/.gitignore", "!a\n");
    assert!(!add(&repo.git, "sub/a", File::Shared).unwrap());
    assert!(!add(&repo.git, "sub/a", File::Shared).unwrap());
    assert_eq!(repo.read(".gitignore"), "/sub/a\n");
}

#[test]
fn does_not_damage_a_file_that_git_cannot_read() {
    let repo = TestRepo::new();
    repo.write("a", "x");
    let old = [0xFF, 0xFE, b'b', 0, b'\n', 0];
    fs::write(repo.git.root().join(".gitignore"), old).unwrap();
    assert!(add(&repo.git, "a", File::Shared).unwrap_err().output.contains("UTF-16"));
    assert_eq!(fs::read(repo.git.root().join(".gitignore")).unwrap(), old);
}

#[test]
fn the_local_file_also_works_in_a_linked_worktree() {
    let repo = TestRepo::new();
    repo.write("f", "x");
    repo.commit_all("one");
    fs::remove_dir_all(repo.git.root().join(".git/info")).unwrap();
    let folder = tempfile::tempdir().unwrap();
    repo.sh(&["worktree", "add", "-q", folder.path().join("w").to_str().unwrap()]);
    let git = git_client_lite::git::Git::open(&folder.path().join("w")).unwrap();
    fs::write(git.root().join("a"), "x").unwrap();
    assert!(add(&git, "a", File::Local).unwrap());
    assert_eq!(repo.read(".git/info/exclude"), "/a\n");
    assert!(!git.is_on_disk(".gitignore"));
}
