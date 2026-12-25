use crate::common::TestRepo;
use git_client_lite::log::*;

fn push(lanes: &mut Lanes, hash: &str, parents: &[&str]) -> GraphRow {
    lanes.push(hash, &parents.iter().map(|p| p.to_string()).collect::<Vec<_>>())
}

fn ends(lines: &[Line]) -> Vec<(usize, usize)> {
    lines.iter().map(|line| (line.from, line.to)).collect()
}

#[test]
fn straight_history() {
    let mut lanes = Lanes::default();
    let third = push(&mut lanes, "3", &["2"]);
    let second = push(&mut lanes, "2", &["1"]);
    let first = push(&mut lanes, "1", &[]);
    assert_eq!([third.lane, second.lane, first.lane], [0, 0, 0]);
    assert_eq!([third.color, second.color, first.color], [0, 0, 0]);
    assert_eq!((ends(&third.top), ends(&third.bottom)), (vec![], vec![(0, 0)]));
    assert_eq!((ends(&second.top), ends(&second.bottom)), (vec![(0, 0)], vec![(0, 0)]));
    assert_eq!((ends(&first.top), ends(&first.bottom)), (vec![(0, 0)], vec![]));
    assert_eq!([third.width, second.width, first.width], [1, 1, 1]);
}

#[test]
fn merge_and_join() {
    let mut lanes = Lanes::default();
    let merge = push(&mut lanes, "m", &["p1", "p2"]);
    assert_eq!((merge.lane, ends(&merge.bottom), merge.width), (0, vec![(0, 0), (0, 1)], 2));
    let p2 = push(&mut lanes, "p2", &["base"]);
    assert_eq!((p2.lane, p2.color, ends(&p2.top)), (1, 1, vec![(0, 0), (1, 1)]));
    assert_eq!(merge.bottom[1].color, p2.color);
    let p1 = push(&mut lanes, "p1", &["base"]);
    assert_eq!((p1.lane, p1.color), (0, 0));
    let base = push(&mut lanes, "base", &[]);
    assert_eq!((base.lane, ends(&base.top), ends(&base.bottom)), (0, vec![(0, 0), (1, 0)], vec![]));
}

#[test]
fn a_merge_parent_uses_a_waiting_lane() {
    let mut lanes = Lanes::default();
    push(&mut lanes, "x", &["base"]);
    let merge = push(&mut lanes, "m", &["p1", "base"]);
    assert_eq!(merge.lane, 1);
    let mut bottom = ends(&merge.bottom);
    bottom.sort();
    assert_eq!(bottom, [(0, 0), (1, 0), (1, 1)]);
}

#[test]
fn second_branch_head() {
    let mut lanes = Lanes::default();
    push(&mut lanes, "a2", &["a1"]);
    let head = push(&mut lanes, "b2", &["b1"]);
    assert_eq!((head.lane, head.color, ends(&head.top)), (1, 1, vec![(0, 0)]));
    push(&mut lanes, "a1", &[]);
    // Lane 0 is free again, and the new branch gets a new color.
    let head = push(&mut lanes, "z", &["y"]);
    assert_eq!((head.lane, head.color), (0, 2));
}

/// main: one, two (tag v1). side: one, side.
fn two_branches() -> TestRepo {
    let repo = TestRepo::new();
    repo.write("a", "one");
    repo.commit_all("one");
    repo.sh(&["switch", "-q", "-c", "side"]);
    repo.write("b", "side");
    repo.commit_all("side");
    repo.sh(&["switch", "-q", "main"]);
    repo.write("a", "two");
    repo.commit_all("two");
    repo.sh(&["tag", "v1"]);
    repo
}

fn subjects(commits: &[Commit]) -> Vec<&str> {
    let mut names: Vec<&str> = commits.iter().map(|commit| commit.subject.as_str()).collect();
    names.sort();
    names
}

#[test]
fn scope_filters() {
    let repo = two_branches();
    assert_eq!(subjects(&load(&repo.git, &Scope::All, 0).unwrap()), ["one", "side", "two"]);
    let main = load(&repo.git, &Scope::Ref("refs/heads/main".into()), 0).unwrap();
    assert_eq!(subjects(&main), ["one", "two"]);
    assert_eq!(main[0].parents, [main[1].hash.clone()]);
    assert_eq!((main[0].author.as_str(), main[0].date.len()), ("Test", 16));
}

#[test]
fn a_detached_head_is_in_all() {
    let repo = two_branches();
    repo.sh(&["switch", "-q", "--detach"]);
    repo.write("a", "three");
    repo.commit_all("three");
    let commits = load(&repo.git, &Scope::All, 0).unwrap();
    assert_eq!(subjects(&commits), ["one", "side", "three", "two"]);
    let three = commits.iter().find(|commit| commit.subject == "three").unwrap();
    assert_eq!(three.labels, [Label { name: "HEAD".into(), kind: LabelKind::Head }]);
}

#[test]
fn labels() {
    let origin = two_branches();
    let repo = TestRepo::clone_of(origin.git.root());
    let commits = load(&repo.git, &Scope::All, 0).unwrap();
    let two = commits.iter().find(|commit| commit.subject == "two").unwrap();
    let mut labels: Vec<(&str, LabelKind)> = two.labels.iter().map(|l| (l.name.as_str(), l.kind.clone())).collect();
    labels.sort_by_key(|label| label.0);
    assert_eq!(labels, [("main", LabelKind::Head), ("origin/main", LabelKind::Remote), ("v1", LabelKind::Tag)]);
}

#[test]
fn no_commits() {
    let repo = TestRepo::new();
    assert_eq!(load(&repo.git, &Scope::All, 0).unwrap(), []);
}

#[test]
fn a_branch_with_the_name_of_a_file() {
    let repo = two_branches();
    repo.write("side", "x");
    assert_eq!(load(&repo.git, &Scope::Ref("refs/heads/side".into()), 0).unwrap().len(), 2);
}

#[test]
fn pages() {
    let repo = TestRepo::new();
    for i in 0..5 {
        repo.sh(&["commit", "-q", "--allow-empty", "-m", &format!("commit {i}")]);
    }
    assert_eq!(subjects(&load(&repo.git, &Scope::All, 2).unwrap()), ["commit 0", "commit 1", "commit 2"]);
}

fn change(status: char, old_path: &str, path: &str) -> Change {
    Change { status, old_path: old_path.into(), path: path.into() }
}

#[test]
fn details_of_root_and_rename() {
    let repo = TestRepo::new();
    repo.write("old 文", "a longer text\nfor the rename\n");
    repo.commit_all("subject\n\nbody");
    let root = details(&repo.git, "HEAD").unwrap();
    assert_eq!((root.message.as_str(), root.parent), ("subject\n\nbody", None));
    assert_eq!(root.author, "Test <test@example.invalid>");
    assert_eq!(root.changes, [change('A', "old 文", "old 文")]);

    repo.sh(&["mv", "old 文", "new"]);
    repo.write("other", "x");
    repo.commit_all("two");
    let two = details(&repo.git, "HEAD").unwrap();
    assert_eq!(two.parent, Some(repo.sh(&["rev-parse", "HEAD~1"])));
    assert_eq!(two.changes, [change('R', "old 文", "new"), change('A', "other", "other")]);
}

#[test]
fn details_of_a_merge() {
    let repo = two_branches();
    repo.sh(&["merge", "-q", "--no-edit", "side"]);
    let merge = details(&repo.git, "HEAD").unwrap();
    assert_eq!(merge.changes, [change('A', "b", "b")]);
}

#[test]
fn a_lane_that_is_reused_has_no_straight_line() {
    let mut lanes = Lanes::default();
    push(&mut lanes, "x", &["m"]);
    push(&mut lanes, "y", &["m"]);
    // Lanes 0 and 1 end at the merge, and its second parent starts in lane 1.
    let merge = push(&mut lanes, "m", &["p1", "p2"]);
    assert_eq!(ends(&merge.top), [(0, 0), (1, 0)]);
    assert_eq!(ends(&merge.bottom), [(0, 0), (0, 1)]);
}

#[test]
fn refs_change_only_with_the_history() {
    let repo = TestRepo::new();
    let mut seen = vec![refs(&repo.git).unwrap()];
    let mut next = |change: &dyn Fn()| {
        change();
        let new = refs(&repo.git).unwrap();
        assert_eq!(new, refs(&repo.git).unwrap());
        assert!(!seen.contains(&new), "{new}");
        seen.push(new);
    };
    repo.write("a", "one\n");
    next(&|| repo.commit_all("one"));
    next(&|| drop(repo.sh(&["branch", "other"])));
    next(&|| drop(repo.sh(&["switch", "-q", "other"])));
    next(&|| drop(repo.sh(&["tag", "v1"])));
    next(&|| drop(repo.sh(&["switch", "-q", "--detach"])));
    next(&|| drop(repo.sh(&["commit", "-q", "--allow-empty", "-m", "two"])));

    let before = refs(&repo.git).unwrap();
    repo.write("a", "two\n");
    repo.sh(&["add", "a"]);
    assert_eq!(refs(&repo.git).unwrap(), before);
}
