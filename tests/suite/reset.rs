use crate::common::TestRepo;
use git_client_lite::git::Git;
use git_client_lite::reset::*;
use git_client_lite::status::{self, Kind};

/// Three commits. The second one changes `a`, adds `new`, and removes `k` from Git. The third one adds `z`.
fn repo() -> TestRepo {
    let repo = TestRepo::new();
    repo.write("a", "1\n");
    repo.write("k", "k\n");
    repo.commit_all("c1");
    repo.write("a", "2\n");
    repo.write("new", "n\n");
    repo.delete("k");
    repo.commit_all("c2");
    repo.write("z", "z\n");
    repo.commit_all("c3");
    repo
}

fn open_changes(repo: &TestRepo) {
    repo.write("staged", "staged\n");
    repo.sh(&["add", "staged"]);
    repo.write("known", "known\n");
    repo.sh(&["add", "-N", "known"]);
    repo.write("unversioned", "u\n");
}

fn kinds(git: &Git) -> Vec<(String, Kind)> {
    status::load(git).unwrap().entries.into_iter().map(|entry| (entry.path, entry.kind)).collect()
}

fn reset(repo: &TestRepo, to: &str, mode: Mode) -> Result<(), String> {
    let check = check(&repo.git, &repo.sh(&["rev-parse", to])).unwrap();
    run(&repo.git, &check, mode).map_err(|error| error.output)
}

fn expect(repo: &TestRepo, expected: &[(&str, Kind)]) {
    let expected: Vec<_> = expected.iter().map(|(path, kind)| (path.to_string(), kind.clone())).collect();
    let mut found = kinds(&repo.git);
    found.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(found, expected);
}

#[test]
fn keeps_all_changes() {
    let repo = repo();
    open_changes(&repo);
    reset(&repo, "HEAD~2", Mode::Mixed).unwrap();
    assert_eq!(repo.sh(&["log", "--format=%s"]), "c1");
    let new = ["known", "new", "staged"].map(|path| (path, Kind::Added));
    let [known, added, staged] = new;
    let (a, k) = (("a", Kind::Modified), ("k", Kind::Deleted));
    expect(&repo, &[a, k, known, added, staged, ("unversioned", Kind::Unversioned), ("z", Kind::Added)]);
    assert_eq!((repo.read("a"), repo.read("staged")), ("2\n".into(), "staged\n".into()));
}

#[test]
fn discards_only_the_commits() {
    let repo = repo();
    open_changes(&repo);
    reset(&repo, "HEAD~2", Mode::Keep).unwrap();
    expect(&repo, &[("known", Kind::Added), ("staged", Kind::Added), ("unversioned", Kind::Unversioned)]);
    assert_eq!((repo.read("a"), repo.read("k"), repo.read("known")), ("1\n".into(), "k\n".into(), "known\n".into()));
}

#[test]
fn an_open_change_in_the_way_stops_the_reset() {
    let repo = repo();
    open_changes(&repo);
    repo.write("a", "open\n");
    let (head, before) = (repo.sh(&["rev-parse", "HEAD"]), kinds(&repo.git));
    reset(&repo, "HEAD~2", Mode::Keep).unwrap_err();
    assert_eq!((repo.sh(&["rev-parse", "HEAD"]), kinds(&repo.git)), (head, before));
    assert_eq!(repo.read("a"), "open\n");
}

#[test]
fn discards_everything_but_not_unversioned_files() {
    let repo = repo();
    open_changes(&repo);
    repo.write("a", "open\n");
    reset(&repo, "HEAD~2", Mode::Hard).unwrap();
    expect(&repo, &[("unversioned", Kind::Unversioned)]);
    assert_eq!(repo.read("a"), "1\n");
}

#[test]
fn does_not_overwrite_a_file_that_git_does_not_track() {
    for (path, ignored) in [("k", false), ("k", true), ("k/deep", false)] {
        let repo = repo();
        if ignored {
            repo.write(".git/info/exclude", "k\n");
        }
        repo.write(path, "precious\n");
        let head = repo.sh(&["rev-parse", "HEAD"]);
        for mode in [Mode::Keep, Mode::Hard] {
            // Git itself overwrites an ignored file in the mode `keep`.
            let error = reset(&repo, "HEAD~2", mode).unwrap_err();
            assert!(error.contains("does not track") && error.ends_with("\nk"), "{error}");
        }
        assert_eq!((repo.read(path), repo.sh(&["rev-parse", "HEAD"])), ("precious\n".into(), head));
    }
}

#[test]
fn a_file_in_the_place_of_a_folder_stops_the_reset() {
    let repo = TestRepo::new();
    repo.write("dir/a", "a\n");
    repo.commit_all("c1");
    repo.delete("dir/a");
    repo.write("b", "b\n");
    repo.commit_all("c2");
    let _ = std::fs::remove_dir(repo.git.root().join("dir"));
    repo.write("dir", "precious\n");
    assert!(reset(&repo, "HEAD~1", Mode::Hard).unwrap_err().ends_with("\ndir"));
    assert_eq!(repo.read("dir"), "precious\n");
}

#[test]
fn counts_the_commits_that_get_lost() {
    let repo = repo();
    let count = |to: &str| {
        let check = check(&repo.git, &repo.sh(&["rev-parse", to])).unwrap();
        (check.leaving, check.lost, check.inside)
    };
    assert_eq!(count("HEAD~2"), (2, 2, true));
    assert_eq!(count("HEAD"), (0, 0, true));
    repo.sh(&["tag", "t", "HEAD~1"]);
    assert_eq!(count("HEAD~2"), (2, 1, true));
    repo.sh(&["branch", "other"]);
    assert_eq!(count("HEAD~2"), (2, 0, true));
    repo.sh(&["switch", "-q", "--orphan", "x"]);
    repo.write("x", "x\n");
    repo.commit_all("x");
    assert_eq!(count("other"), (1, 1, false));
}

#[test]
fn stops_if_something_changed_or_is_open() {
    let repo = repo();
    let seen = check(&repo.git, &repo.sh(&["rev-parse", "HEAD~1"])).unwrap();
    repo.write("later", "l\n");
    repo.commit_all("later");
    assert!(run(&repo.git, &seen, Mode::Mixed).unwrap_err().output.contains("in the meantime"));

    let open = TestRepo::conflict();
    assert!(check(&open.git, &open.sh(&["rev-parse", "HEAD"])).unwrap_err().output.contains("open operation"));
}

#[test]
fn only_a_hard_reset_discards_a_staged_version() {
    let repo = repo();
    repo.write("a", "staged\n");
    repo.sh(&["add", "a"]);
    repo.write("a", "on disk\n");
    for mode in [Mode::Mixed, Mode::Keep] {
        let error = reset(&repo, "HEAD~1", mode).unwrap_err();
        assert!(error.contains("partly staged") && error.ends_with(":\na"), "{error}");
        assert_eq!([repo.sh(&["show", ":a"]), repo.read("a")], ["staged", "on disk\n"]);
    }
    reset(&repo, "HEAD~1", Mode::Hard).unwrap();
    assert_eq!(repo.read("a"), "2\n");
}

#[test]
fn a_new_name_with_other_letters_is_the_same_file() {
    for mode in [Mode::Mixed, Mode::Keep, Mode::Hard] {
        let repo = TestRepo::new();
        repo.write("File", "1\n");
        repo.commit_all("c1");
        repo.sh(&["mv", "File", "file"]);
        repo.write("file", "2\n");
        repo.commit_all("c2");
        reset(&repo, "HEAD~1", mode).unwrap();
        assert_eq!(repo.sh(&["ls-files"]), "File", "{mode:?}");
        let expected = if mode == Mode::Mixed { "2\n" } else { "1\n" };
        assert_eq!(repo.read("File"), expected, "{mode:?}");
        assert_eq!(status::load(&repo.git).unwrap().entries.len(), (mode == Mode::Mixed) as usize);
    }
}

#[test]
fn a_file_can_replace_a_folder_that_git_tracks() {
    let repo = TestRepo::new();
    repo.write("conf", "file\n");
    repo.commit_all("c1");
    repo.delete("conf");
    repo.write("conf/a", "a\n");
    repo.commit_all("c2");
    reset(&repo, "HEAD~1", Mode::Hard).unwrap();
    assert_eq!(repo.read("conf"), "file\n");
}

#[test]
fn does_not_show_a_new_file_that_the_user_deleted() {
    let repo = repo();
    repo.delete("new");
    reset(&repo, "HEAD~2", Mode::Mixed).unwrap();
    expect(&repo, &[("a", Kind::Modified), ("k", Kind::Deleted), ("z", Kind::Added)]);
}
