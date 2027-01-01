use crate::common::TestRepo;
use git_client_lite::log::*;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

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
    assert_eq!(subjects(&load(&repo.git, &Scope::All, &Filter::default(), 0).unwrap()), ["one", "side", "two"]);
    let main = load(&repo.git, &Scope::Ref("refs/heads/main".into()), &Filter::default(), 0).unwrap();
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
    let commits = load(&repo.git, &Scope::All, &Filter::default(), 0).unwrap();
    assert_eq!(subjects(&commits), ["one", "side", "three", "two"]);
    let three = commits.iter().find(|commit| commit.subject == "three").unwrap();
    assert_eq!(three.labels, [Label { name: "HEAD".into(), kind: LabelKind::Head }]);
}

#[test]
fn labels() {
    let origin = two_branches();
    let repo = TestRepo::clone_of(origin.git.root());
    let commits = load(&repo.git, &Scope::All, &Filter::default(), 0).unwrap();
    let two = commits.iter().find(|commit| commit.subject == "two").unwrap();
    let mut labels: Vec<(&str, LabelKind)> = two.labels.iter().map(|l| (l.name.as_str(), l.kind.clone())).collect();
    labels.sort_by_key(|label| label.0);
    assert_eq!(labels, [("main", LabelKind::Head), ("origin/main", LabelKind::Remote), ("v1", LabelKind::Tag)]);
}

#[test]
fn no_commits() {
    let repo = TestRepo::new();
    assert_eq!(load(&repo.git, &Scope::All, &Filter::default(), 0).unwrap(), []);
}

#[test]
fn a_branch_with_the_name_of_a_file() {
    let repo = two_branches();
    repo.write("side", "x");
    assert_eq!(load(&repo.git, &Scope::Ref("refs/heads/side".into()), &Filter::default(), 0).unwrap().len(), 2);
}

#[test]
fn pages() {
    let repo = TestRepo::new();
    for i in 0..5 {
        repo.sh(&["commit", "-q", "--allow-empty", "-m", &format!("commit {i}")]);
    }
    let commits = load(&repo.git, &Scope::All, &Filter::default(), 2).unwrap();
    assert_eq!(subjects(&commits), ["commit 0", "commit 1", "commit 2"]);
}

/// Bob: "other" in b.txt, 40 days ago, and "Fix login" in src/i.tsx. Ann: "Add [login] page" in src/App/[id].tsx.
fn searchable() -> TestRepo {
    let repo = TestRepo::new();
    repo.write("b.txt", "x\n");
    repo.sh(&["add", "-A"]);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let old = repo.git.with_env("GIT_COMMITTER_DATE", Path::new(&format!("@{} +0000", now - 40 * 86400)));
    old.run(&["commit", "-q", "--author", "Bob Ray <bob@example.invalid>", "-m", "other"]).unwrap();
    for (path, author, message) in [
        ("src/App/[id].tsx", "Ann Lee <ann@example.invalid>", "Add [login] page\n\nSecond paragraph"),
        ("src/i.tsx", "Bob Ray <bob@example.invalid>", "Fix login"),
    ] {
        repo.write(path, "x\n");
        repo.sh(&["add", "-A"]);
        repo.sh(&["commit", "-q", "--author", author, "-m", message]);
    }
    repo
}

fn found(repo: &TestRepo, filter: Filter) -> Vec<String> {
    let commits = load(&repo.git, &Scope::All, &filter, 0).unwrap();
    subjects(&commits).into_iter().map(String::from).collect()
}

#[test]
fn filters_by_text() {
    let repo = searchable();
    let text = |text: &str| found(&repo, Filter { text: text.into(), ..Filter::default() });
    assert_eq!(text("LOGIN"), ["Add [login] page", "Fix login"]);
    assert_eq!(text(" [login] "), ["Add [login] page"]);
    assert_eq!(text("second para"), ["Add [login] page"]);
    assert_eq!(text("--all"), [""; 0]);
    assert_eq!(text("lo.in"), [""; 0]);
}

#[test]
fn filters_by_author() {
    let repo = searchable();
    let author = |text: &str| found(&repo, Filter { author: text.into(), ..Filter::default() });
    assert_eq!(author("ann"), ["Add [login] page"]);
    assert_eq!(author("BOB@example"), ["Fix login", "other"]);
}

#[test]
fn filters_by_path() {
    let repo = searchable();
    let path = |text: &str| found(&repo, Filter { path: text.into(), ..Filter::default() });
    assert_eq!(path("[ID].tsx"), ["Add [login] page"]);
    assert_eq!(path("src\\app"), ["Add [login] page"]);
    assert_eq!(path("src"), ["Add [login] page", "Fix login"]);
    assert_eq!(path("*"), [""; 0]);
    assert_eq!(path("?"), [""; 0]);
}

#[test]
fn a_path_filter_finds_renames_and_solved_conflicts() {
    let repo = TestRepo::conflict();
    repo.write("a", "both\n");
    repo.commit_all("merge");
    repo.sh(&["mv", "a", "Größe"]);
    repo.commit_all("rename");
    let path = |text: &str| found(&repo, Filter { path: text.into(), ..Filter::default() });
    assert_eq!(path("a"), ["base", "main", "merge", "rename", "side"]);
    assert_eq!(path("GRÖ"), ["rename"]);
}

#[test]
fn filters_by_date() {
    let repo = searchable();
    let days = |days| found(&repo, Filter { days, ..Filter::default() });
    assert_eq!(days(30), ["Add [login] page", "Fix login"]);
    assert_eq!(days(365), ["Add [login] page", "Fix login", "other"]);
}

#[test]
fn a_commit_must_match_all_filters() {
    let repo = searchable();
    let filter = Filter { text: "login".into(), author: "bob".into(), path: "src".into(), days: 30 };
    assert_eq!(found(&repo, filter.clone()), ["Fix login"]);
    assert_eq!(found(&repo, Filter { author: "ann".into(), path: "i.tsx".into(), ..filter }), [""; 0]);
}

#[test]
fn finds_a_hash_on_another_branch() {
    let repo = two_branches();
    let hash = repo.sh(&["rev-parse", "side"]);
    let main = Scope::Ref("refs/heads/main".into());
    for text in [&hash[..7], &hash.to_uppercase()] {
        let filter = Filter { text: text.into(), author: "nobody".into(), ..Filter::default() };
        assert_eq!(subjects(&load(&repo.git, &main, &filter, 0).unwrap()), ["side"]);
    }
}

#[test]
fn finds_a_long_hash() {
    let repo = TestRepo::with_hash("sha256");
    repo.write("a", "one");
    repo.commit_all("one");
    let hash = repo.sh(&["rev-parse", "HEAD"]);
    assert_eq!(hash.len(), 64);
    assert_eq!(found(&repo, Filter { text: hash, ..Filter::default() }), ["one"]);
}

#[test]
fn a_branch_name_is_not_a_hash() {
    let repo = two_branches();
    repo.sh(&["branch", "facade1", "side"]);
    assert_eq!(found(&repo, Filter { text: "facade1".into(), ..Filter::default() }), [""; 0]);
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

/// "one" adds a, "two" renames a to b, "three" changes b, "four" renames b to c, "five" deletes c.
fn renamed_twice() -> TestRepo {
    let repo = TestRepo::new();
    let text = |last: &str| format!("1\n2\n3\n4\n5\n6\n7\n8\n{last}\n");
    repo.write("a [x]", &text("one"));
    repo.commit_all("one");
    repo.sh(&["mv", "a [x]", "b"]);
    repo.commit_all("two");
    repo.write("b", &text("three"));
    repo.write("other", "x");
    repo.commit_all("three");
    repo.sh(&["mv", "b", "c"]);
    repo.commit_all("four");
    repo.sh(&["rm", "-q", "c"]);
    repo.commit_all("five");
    repo
}

fn rows(history: &[(Commit, Change)]) -> Vec<(&str, Change)> {
    history.iter().map(|(commit, change)| (commit.subject.as_str(), change.clone())).collect()
}

#[test]
fn history_follows_renames() {
    let repo = renamed_twice();
    let old = [("two", change('R', "a [x]", "b")), ("one", change('A', "a [x]", "a [x]"))];
    let middle = [("four", change('R', "b", "c")), ("three", change('M', "b", "b"))];
    let all = [&[("five", change('D', "c", "c"))][..], &middle, &old].concat();
    assert_eq!(rows(&history(&repo.git, "HEAD", "c").unwrap()), all);
    assert_eq!(rows(&history(&repo.git, "HEAD~1", "c").unwrap()), all[1..]);
    assert_eq!(rows(&history(&repo.git, "HEAD~3", "b").unwrap()), old);
}

#[test]
fn a_history_has_only_merges_that_changed_the_file() {
    let line = |text: &str| format!("1\n2\n3\n4\n5\n6\n7\n8\n{text}\n");
    let repo = TestRepo::merge_of(&[("a", &line("base"))], &[("a", &line("main"))], &[("a", &line("side"))]);
    repo.write("a", &line("both"));
    repo.commit_all("merge");
    repo.sh(&["switch", "-q", "-c", "clean", "HEAD~1"]);
    repo.write("other", "x");
    repo.commit_all("other");
    repo.sh(&["switch", "-q", "main"]);
    repo.sh(&["merge", "-q", "-m", "clean merge", "clean"]);
    repo.sh(&["mv", "a", "b"]);
    repo.commit_all("rename");
    let history = history(&repo.git, "HEAD", "b").unwrap();
    assert_eq!(rows(&history)[1], ("merge", change('M', "a", "a")));
    assert_eq!(history[1].0.parents.len(), 2);
}

#[test]
fn a_merge_that_renames_has_the_names_of_its_first_parent() {
    let text = |first: &str| format!("{first}\n1\n2\n3\n4\n5\n6\n7\n8\n");
    let repo = TestRepo::new();
    repo.write("a", &text("base"));
    repo.commit_all("base");
    repo.sh(&["switch", "-q", "-c", "side"]);
    repo.write("a", &text("side"));
    repo.commit_all("side");
    repo.sh(&["switch", "-q", "main"]);
    repo.sh(&["mv", "a", "b"]);
    repo.commit_all("rename");
    repo.sh(&["merge", "-q", "-m", "merge", "side"]);
    let history = history(&repo.git, "HEAD", "b").unwrap();
    let rows = rows(&history);
    assert_eq!(rows[0], ("merge", change('M', "b", "b")));
    // Since version 2.56, Git also lists the commit of the side branch, before this one.
    assert!(rows.contains(&("rename", change('R', "a", "b"))), "{rows:?}");
}

#[test]
fn a_mailmap_name_is_in_the_list_the_details_and_the_filter() {
    let repo = TestRepo::new();
    repo.write(".mailmap", "Jane Doe <jane@example.invalid> <test@example.invalid>\n");
    repo.commit_all("one");
    let filter = Filter { author: "jane doe".into(), ..Filter::default() };
    assert_eq!(load(&repo.git, &Scope::All, &filter, 0).unwrap()[0].author, "Jane Doe");
    assert_eq!(details(&repo.git, "HEAD").unwrap().author, "Jane Doe <jane@example.invalid>");
}

#[test]
fn compares_two_branches() {
    let repo = TestRepo::two_sides();
    let side = repo.sh(&["rev-parse", "side"]);
    let (hash, details) = compare(&repo.git, ("main", "HEAD"), ("side", "refs/heads/side")).unwrap();
    assert_eq!((hash.as_str(), details.parent.as_deref()), (side.as_str(), Some(&*repo.sh(&["rev-parse", "main"]))));
    assert_eq!(details.changes.iter().map(|change| change.path.as_str()).collect::<Vec<_>>(), ["a"]);
    assert!(details.message.contains("Left: main") && details.message.contains("Right: side"), "{}", details.message);
}

/// One line of the history: the subject, the change, and the first line.
fn line_rows(repo: &TestRepo, start: &str, path: &str, line: usize) -> Vec<(String, Change, Option<usize>)> {
    let history = line_history(&repo.git, start, path, line..=line).unwrap();
    history.into_iter().map(|(commit, change, line)| (commit.subject, change, line)).collect()
}

/// The line 10 changes in several commits, and the file gets another name.
fn changed_line() -> TestRepo {
    let repo = TestRepo::new();
    let mut lines: Vec<String> = (1..=30).map(|i| format!("line {i}")).collect();
    let save = |name: &str, lines: &[String], message: &str| {
        repo.write(name, &(lines.join("\n") + "\n"));
        repo.commit_all(message);
    };
    save("a 文.txt", &lines, "first");
    lines[9] = "\x1e--- a/x".into();
    save("a 文.txt", &lines, "edit");
    lines.insert(0, "new".into());
    lines[20] = "other".into();
    save("a 文.txt", &lines, "above and below");
    repo.sh(&["mv", "a 文.txt", "b 文.txt"]);
    lines[10] = "ten".into();
    save("b 文.txt", &lines, "rename");
    repo.sh(&["switch", "-q", "-c", "side"]);
    lines[10] = "side".into();
    save("b 文.txt", &lines, "side");
    repo.sh(&["switch", "-q", "main"]);
    lines[10] = "main".into();
    save("b 文.txt", &lines, "main");
    assert!(repo.git.run(&["merge", "side"]).is_err());
    lines[10] = "both".into();
    save("b 文.txt", &lines, "merge");
    repo
}

#[test]
fn follows_a_line() {
    let repo = changed_line();
    let (a, b) = ("a 文.txt", "b 文.txt");
    let expected = [
        ("merge", change('M', b, b), None),
        ("side", change('M', b, b), Some(11)),
        ("main", change('M', b, b), Some(11)),
        ("rename", change('R', a, b), Some(11)),
        ("edit", change('M', a, a), Some(10)),
        ("first", change('A', a, a), Some(10)),
    ]
    .map(|(subject, change, line)| (subject.to_string(), change, line));
    let mut rows = line_rows(&repo, "HEAD", b, 11);
    // Both sides have the same time.
    if rows[1].0 == "main" {
        rows.swap(1, 2);
    }
    assert_eq!(rows, expected);
    assert_eq!(line_rows(&repo, "HEAD~3", a, 11), expected[4..]);
    assert!(line_history(&repo.git, "HEAD", b, 99..=99).is_err());
}

#[test]
fn settings_do_not_change_the_history_of_a_line() {
    let repo = changed_line();
    let before = line_rows(&repo, "HEAD", "b 文.txt", 11);
    for (name, value) in [
        ("diff.noprefix", "true"),
        ("diff.mnemonicPrefix", "true"),
        ("diff.external", "false"),
        ("diff.renames", "false"),
        ("color.ui", "always"),
        ("log.showSignature", "true"),
        ("core.quotePath", "true"),
        ("diff.context", "0"),
    ] {
        repo.sh(&["config", name, value]);
        assert_eq!(line_rows(&repo, "HEAD", "b 文.txt", 11), before, "{name}");
    }
}
