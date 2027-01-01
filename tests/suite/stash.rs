use crate::common::TestRepo;
use git_client_lite::stash::*;

/// `sh` removes the spaces at the end, but the status of a file can start with one.
fn status_text(repo: &TestRepo) -> String {
    String::from_utf8(repo.git.run(&["status", "--porcelain", "-uall"]).unwrap()).unwrap().replace('\n', ";")
}

fn first(repo: &TestRepo) -> String {
    list(&repo.git).unwrap()[0].hash.clone()
}

#[test]
fn does_not_apply_over_open_work() {
    let repo = TestRepo::two_sides();
    repo.write("a", "stashed\n");
    assert!(push(&repo.git, "my work", true).unwrap());
    repo.write("a", "open work\n");
    repo.sh(&["add", "a"]);
    let error = apply(&repo.git, &first(&repo)).unwrap_err();
    assert_eq!(error.output, "These files have open changes:\na");
    assert_eq!(repo.read("a"), "open work\n");
    assert_eq!(status_text(&repo), "M  a;");
}

#[test]
fn restores_new_files_also_with_conflicts() {
    let repo = TestRepo::two_sides();
    repo.write("a", "stashed\n");
    repo.write("dir/n [1].txt", "new\n");
    push(&repo.git, "", true).unwrap();
    repo.write("a", "other\n");
    repo.commit_all("other");
    assert!(apply(&repo.git, &first(&repo)).unwrap());
    assert_eq!(repo.read("dir/n [1].txt"), "new\n");
    assert_eq!(status_text(&repo), "UU a;?? \"dir/n [1].txt\";");
    assert_eq!(list(&repo.git).unwrap().len(), 1);
    assert_eq!(apply(&repo.git, &first(&repo)).unwrap_err().output, "Finish the open operation first.");
}

#[test]
fn lists_messages_without_the_branch() {
    let repo = TestRepo::two_sides();
    repo.sh(&["switch", "-q", "-c", "feature/x"]);
    for message in ["", "fix: a bug"] {
        repo.write("a", message);
        push(&repo.git, message, true).unwrap();
    }
    let stashes = list(&repo.git).unwrap();
    assert_eq!(stashes[0].message, "fix: a bug");
    // Git 2.34 writes only the last part of the branch name.
    assert!(stashes[1].message.starts_with("WIP on "), "{}", stashes[1].message);
    assert_eq!(stashes[0].date.len(), "2026-12-30 10:00".len());
}

#[test]
fn lists_changed_and_new_files() {
    let repo = TestRepo::two_sides();
    repo.write("moved", "a long line that Git can find again\n");
    repo.commit_all("three files");
    repo.write("a", "changed\n");
    repo.delete("b");
    repo.sh(&["mv", "moved", "to"]);
    repo.write("dir/new", "new\n");
    push(&repo.git, "", true).unwrap();
    let hash = first(&repo);
    let files = files(&repo.git, &hash).unwrap();
    let texts: Vec<_> =
        files.iter().map(|file| (file.change.status, &*file.change.old_path, &*file.change.path)).collect();
    assert_eq!(texts, [('M', "a", "a"), ('D', "b", "b"), ('R', "moved", "to"), ('A', "dir/new", "dir/new")]);
    assert_eq!((&files[0].commit, files[0].parent.is_some()), (&hash, true));
    assert_eq!(files[3].parent, None);
    assert_eq!(repo.sh(&["show", &format!("{}:dir/new", files[3].commit)]), "new");
}

#[test]
fn nothing_to_stash() {
    let repo = TestRepo::two_sides();
    repo.write("a", "stashed\n");
    push(&repo.git, "old", true).unwrap();
    assert!(!push(&repo.git, "x", true).unwrap());
    repo.write("new", "new\n");
    assert!(!push(&repo.git, "x", false).unwrap());
    assert_eq!(list(&repo.git).unwrap().len(), 1);
}

#[test]
fn takes_new_files_from_the_disk() {
    let repo = TestRepo::two_sides();
    repo.write("a", "stashed\n");
    repo.write("dir/n [1].txt", "new\n");
    push(&repo.git, "", true).unwrap();
    assert_eq!(status_text(&repo), "");
    assert!(!apply(&repo.git, &first(&repo)).unwrap());
    assert_eq!(repo.read("dir/n [1].txt"), "new\n");
}

#[test]
fn leaves_new_files_on_disk() {
    let repo = TestRepo::two_sides();
    repo.write("a", "stashed\n");
    repo.write("new", "new\n");
    assert!(push(&repo.git, "-x", false).unwrap());
    assert_eq!(list(&repo.git).unwrap()[0].message, "-x");
    assert_eq!(status_text(&repo), "?? new;");
    assert!(!apply(&repo.git, &first(&repo)).unwrap());
    assert_eq!(status_text(&repo), " M a;?? new;");
}

#[test]
fn does_not_replace_a_new_file() {
    let repo = TestRepo::two_sides();
    repo.write("a", "stashed\n");
    repo.write("new", "stashed\n");
    push(&repo.git, "", true).unwrap();
    repo.write("new", "mine\n");
    let error = apply(&repo.git, &first(&repo)).unwrap_err();
    assert_eq!(error.output, "These files already exist:\nnew");
    assert_eq!([repo.read("a"), repo.read("new")], ["main\n", "mine\n"]);
}

#[test]
fn uses_the_hash_and_not_the_position() {
    let repo = TestRepo::two_sides();
    for text in ["one", "two"] {
        repo.write("a", text);
        push(&repo.git, text, true).unwrap();
    }
    let one = list(&repo.git).unwrap()[1].hash.clone();
    repo.write("a", "three");
    repo.sh(&["stash", "push", "-q", "-m", "three"]);
    drop(&repo.git, &one).unwrap();
    let messages: Vec<_> = list(&repo.git).unwrap().into_iter().map(|stash| stash.message).collect();
    assert_eq!(messages, ["three", "two"]);
    assert_eq!(drop(&repo.git, &one).unwrap_err().output, "This stash does not exist anymore.");
    assert_eq!(list(&repo.git).unwrap().len(), 2);
}

#[test]
fn applies_next_to_other_work() {
    let repo = TestRepo::two_sides();
    repo.write("a", "stashed\n");
    push(&repo.git, "", true).unwrap();
    repo.write("b", "open work\n");
    assert!(!apply(&repo.git, &first(&repo)).unwrap());
    assert_eq!([repo.read("a"), repo.read("b")], ["stashed\n", "open work\n"]);
}

#[test]
fn an_empty_repository_has_no_stashes() {
    let repo = TestRepo::new();
    assert!(list(&repo.git).unwrap().is_empty());
    repo.write("a", "a");
    assert!(push(&repo.git, "", true).is_err());
    assert_eq!(repo.read("a"), "a");
}

#[test]
fn stashes_a_file_that_is_only_marked_as_new() {
    for unversioned in [true, false] {
        let repo = TestRepo::two_sides();
        repo.write("new", "new\n");
        repo.sh(&["add", "--intent-to-add", "new"]);
        repo.sh(&["mv", "b", "moved"]);
        repo.sh(&["reset", "-q", "--", "b", "moved"]);
        repo.sh(&["add", "--intent-to-add", "moved"]);
        assert!(push(&repo.git, "", unversioned).unwrap());
        assert_eq!(status_text(&repo), "");
        assert!(!apply(&repo.git, &first(&repo)).unwrap());
        assert_eq!([repo.read("new"), repo.read("moved")], ["new\n", "b\n"]);
    }
}

#[test]
fn does_not_replace_an_ignored_file() {
    let repo = TestRepo::two_sides();
    repo.write("out.log", "stashed\n");
    repo.sh(&["add", "out.log"]);
    push(&repo.git, "", true).unwrap();
    repo.write(".gitignore", "*.log\n");
    repo.commit_all("ignore logs");
    repo.write("out.log", "mine\n");
    assert_eq!(apply(&repo.git, &first(&repo)).unwrap_err().output, "These files already exist:\nout.log");
    assert_eq!(repo.read("out.log"), "mine\n");
}

#[test]
fn does_not_apply_over_open_work_in_a_renamed_file() {
    let repo = TestRepo::two_sides();
    let text = "a line that Git can find again\n".repeat(9);
    repo.write("old", &text);
    repo.commit_all("add old");
    repo.write("old", &format!("{text}stashed\n"));
    push(&repo.git, "", true).unwrap();
    repo.sh(&["mv", "old", "new"]);
    repo.commit_all("rename");
    let work = format!("{text}open work\n");
    repo.write("new", &work);
    repo.sh(&["add", "new"]);
    assert_eq!(apply(&repo.git, &first(&repo)).unwrap_err().output, "These files have open changes:\nnew");
    assert_eq!(repo.read("new"), work);
}

#[test]
fn applies_a_file_that_was_taken_out_of_git() {
    for conflict in [false, true] {
        let repo = TestRepo::two_sides();
        repo.sh(&["rm", "-q", "--cached", "a"]);
        repo.write("a", "mine\n");
        repo.write("new", "new\n");
        push(&repo.git, "", true).unwrap();
        assert_eq!(status_text(&repo), "");
        if conflict {
            repo.write("a", "other\n");
            repo.commit_all("other");
        }
        assert_eq!(apply(&repo.git, &first(&repo)).unwrap(), conflict);
        assert_eq!(repo.read("new"), "new\n");
        assert!(repo.read("a").contains("mine\n"));
        assert_eq!(status_text(&repo), if conflict { "UU a;?? new;" } else { " M a;?? new;" });
    }
}
