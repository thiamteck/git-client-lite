use crate::common::TestRepo;
use git_client_lite::git::{Cancel, EMPTY_TREE, Git, GitError, OpenError};
use git_client_lite::log::{self, Filter, Scope};
use git_client_lite::{blame, commit, stash, status};
use std::collections::HashMap;

#[test]
fn opens_from_a_subfolder() {
    let repo = TestRepo::new();
    repo.write("a/b/f.txt", "x");
    let git = Git::open(&repo.git.root().join("a/b")).unwrap();
    assert_eq!(git.root(), repo.git.root());
}

#[test]
fn rejects_a_plain_folder() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(Git::open(dir.path()), Err(OpenError::NotARepository(_))));
}

#[test]
fn rejects_a_folder_that_does_not_exist() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(Git::open(&dir.path().join("gone")), Err(OpenError::NotARepository(_))));
}

#[test]
fn base_without_commits() {
    let repo = TestRepo::new();
    assert_eq!(repo.git.base(), EMPTY_TREE);
    repo.write("a", "a");
    repo.commit_all("one");
    assert_eq!(repo.git.base(), "HEAD");
}

#[test]
fn error_has_the_git_output() {
    let error = TestRepo::new().git.run(&["switch", "nope"]).unwrap_err();
    assert!(error.output.contains("nope"), "{error:?}");
}

#[test]
fn accepts_other_exit_codes() {
    let repo = TestRepo::new();
    repo.write("a", "one\n");
    repo.write("b", "two\n");
    let args = ["diff", "--no-index", "-U0", "a", "b"];
    assert!(repo.git.run(&args).is_err());
    assert!(String::from_utf8(repo.git.run_codes(&args, 0..=1).unwrap()).unwrap().contains("+two"));
    assert!(repo.git.run_codes(&["no-such-command"], 0..=0).is_err());
}

#[test]
fn paths_are_literal() {
    let repo = TestRepo::new();
    repo.write("a[1].txt", "x");
    repo.write("a1.txt", "x");
    repo.git.run_paths(&["add"], &["a[1].txt"]).unwrap();
    assert_eq!(repo.sh(&["diff", "--cached", "--name-only"]), "a[1].txt");
}

#[test]
fn many_paths_do_not_block() {
    let repo = TestRepo::new();
    let paths: Vec<String> = (0..3000).map(|i| format!("folder/a-long-file-name-{i:05}-{}", "x".repeat(60))).collect();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let error = repo.git.run_paths(&["add"], &refs).unwrap_err();
    assert!(error.output.contains("did not match"), "{}", error.output);
}

#[test]
fn cancel_before_start() {
    let cancel = Cancel::default();
    cancel.cancel();
    let error = TestRepo::new().git.run_cancellable(&["status"], &cancel).unwrap_err();
    assert_eq!(error.output, "Canceled");
}

#[test]
fn cancel_stops_a_running_command() {
    let repo = TestRepo::new();
    repo.sh(&["config", "alias.wait", "!sleep 30"]);
    let cancel = Cancel::default();
    let other = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(700));
        other.cancel();
    });
    let start = std::time::Instant::now();
    let error = repo.git.run_cancellable(&["wait"], &cancel).unwrap_err();
    assert_eq!(error.output, "Canceled");
    assert!(start.elapsed().as_secs() < 10);
}

#[test]
fn a_repository_that_git_refuses_has_the_git_output() {
    let repo = TestRepo::new();
    repo.write(".git/config", "[core]\nrepositoryformatversion = 99\n");
    let Err(OpenError::Refused(output)) = Git::open(repo.git.root()) else { panic!("no error") };
    assert!(output.contains("99"), "{output}");
}

#[test]
fn texts_are_utf_8_with_other_settings_of_the_user() {
    let repo = TestRepo::new();
    for key in ["i18n.commitEncoding", "i18n.logOutputEncoding"] {
        repo.sh(&["config", key, "GBK"]);
    }
    repo.sh(&["config", "user.name", "Jörg"]);
    repo.write("a", "one\n");
    let entries = status::load(&repo.git).unwrap().entries;
    commit::commit(&repo.git, &entries, &HashMap::new(), "Größe", false).unwrap();
    assert!(!repo.sh(&["cat-file", "commit", "HEAD"]).contains("\nencoding "));
    assert_eq!(commit::last_message(&repo.git), "Größe");
    let commits = log::load(&repo.git, &Scope::All, &Filter::default(), 0).unwrap();
    assert_eq!((commits[0].author.as_str(), commits[0].subject.as_str()), ("Jörg", "Größe"));
    assert_eq!(log::details(&repo.git, &commits[0].hash).unwrap().message, "Größe");
    assert_eq!(blame::load(&repo.git, None, "a").unwrap()[0].author, "Jörg");
    repo.write("a", "two\n");
    stash::push(&repo.git, "Maß", false).unwrap();
    assert_eq!(stash::list(&repo.git).unwrap()[0].message, "Maß");
}

#[test]
fn a_signed_commit_has_its_hash_with_shown_signatures() {
    let repo = TestRepo::new();
    repo.write("a", "one\n");
    repo.commit_all("one");
    repo.sh(&["config", "log.showSignature", "true"]);
    let signature = "gpgsig -----BEGIN PGP SIGNATURE-----\n \n iQ\n =AAAA\n -----END PGP SIGNATURE-----\n\n";
    let signed = repo.sh(&["cat-file", "commit", "HEAD"]).replacen("\n\n", &format!("\n{signature}"), 1);
    let hash = repo.git.run_input(&["hash-object", "-t", "commit", "-w", "--stdin"], signed.into()).unwrap();
    let hash = String::from_utf8(hash).unwrap().trim().to_string();
    repo.sh(&["update-ref", "HEAD", &hash]);
    let commits = log::load(&repo.git, &Scope::All, &Filter::default(), 0).unwrap();
    assert_eq!(commits[0].hash, hash);
    assert_eq!(commit::last_message(&repo.git), "one");
}

#[test]
fn an_error_shows_only_the_first_line_of_the_command() {
    let error =
        GitError { command: "git commit -m Title\n\nA long text".into(), output: "The hook failed.\nNo.".into() };
    assert_eq!(error.to_string(), "git commit -m Title\n\nThe hook failed.\nNo.");
}
