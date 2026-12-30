use crate::common::TestRepo;
use git_client_lite::blame::*;

fn commit(repo: &TestRepo, author: &str, date: &str) -> String {
    repo.sh(&["add", "-A"]);
    repo.sh(&["commit", "-q", "--author", &format!("{author} <x@example.invalid>"), "--date", date, "-m", "x"]);
    repo.sh(&["rev-parse", "HEAD"])
}

fn labels(lines: &[Line]) -> Vec<String> {
    lines.iter().map(Line::label).collect()
}

#[test]
fn each_line_has_its_commit() {
    let repo = TestRepo::new();
    repo.write("a 文", "1\n2\n3\n4\n5\n");
    let first = commit(&repo, "Ann", "2024-02-29T23:30:00 -0800");
    repo.write("a 文", "1\nTWO\n3\n4\n5\n");
    let second = commit(&repo, "A very long name 文文文文文", "2025-01-01T00:10:00 +0800");
    repo.sh(&["mv", "a 文", "b"]);
    repo.write("b", "1\nTWO\n3\nlocal\n5");
    let lines = load(&repo.git, None, "b").unwrap();
    let (ann, long) = ("2024-02-29 Ann", "2025-01-01 A very long name 文文文");
    assert_eq!(labels(&lines), [ann, long, ann, "Not committed", "Not committed"]);
    let commits: Vec<_> = lines.iter().map(|line| line.commit.clone()).collect();
    assert_eq!(commits, [Some(first.clone()), Some(second.clone()), Some(first.clone()), None, None]);
    assert_eq!(labels(&load(&repo.git, Some(&first), "a 文").unwrap()), [ann; 5]);
}

#[test]
fn special_files() {
    let repo = TestRepo::new();
    repo.write("empty", "");
    std::fs::write(repo.git.root().join("wide"), b"\xFF\xFEa\0\n\0b\0\n\0").unwrap();
    commit(&repo, "Ann", "2024-12-31T12:00:00 +0000");
    assert_eq!(load(&repo.git, None, "empty").unwrap(), []);
    assert_eq!(load(&repo.git, None, "wide").unwrap()[0].label(), "2024-12-31 Ann");
    repo.write("new", "x\n");
    assert!(load(&repo.git, None, "new").unwrap_err().output.contains("no such path"));
}

#[test]
fn a_text_converter_does_not_change_the_lines() {
    let repo = TestRepo::new();
    repo.write(".gitattributes", "*.x diff=twice\n");
    repo.write("a.x", "1\n2\n");
    repo.commit_all("one");
    repo.sh(&["config", "diff.twice.textconv", "sed p"]);
    assert_eq!(load(&repo.git, None, "a.x").unwrap().len(), 2);
}
