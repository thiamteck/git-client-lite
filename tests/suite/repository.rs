use crate::common::TestRepo;
use git_client_lite::git::{CANCELED, Cancel};
use git_client_lite::repository::*;
use std::fs;
use std::net::TcpListener;
use std::path::Path;

fn url(repo: &TestRepo) -> String {
    format!("file://{}", repo.git.root().to_str().unwrap().replace('\\', "/"))
}

fn source() -> TestRepo {
    let repo = TestRepo::new();
    repo.write("a", "one\n");
    repo.commit_all("one");
    repo
}

fn is_empty(folder: &Path) -> bool {
    fs::read_dir(folder).unwrap().next().is_none()
}

#[test]
fn the_name_of_the_folder_comes_from_the_url() {
    for (url, name) in [
        ("https://example.invalid/team/app.git", "app"),
        (" https://example.invalid/team/app/ ", "app"),
        ("git@example.invalid:app.git", "app"),
        ("ssh://git@example.invalid/team/my.app.git/", "my.app"),
        (r"C:\work\app\.git", "app"),
        (r"\\server\share\app", "app"),
        ("", ""),
    ] {
        assert_eq!(folder_name(url), name, "{url}");
    }
}

#[test]
fn clones_into_a_new_or_an_empty_folder() {
    let (source, parent) = (source(), tempfile::tempdir().unwrap());
    fs::create_dir(parent.path().join("empty")).unwrap();
    for name in ["my app", "empty"] {
        let (folder, failure) = clone(&format!(" {} ", url(&source)), parent.path(), name, &Cancel::default()).unwrap();
        assert_eq!((folder.as_path(), failure.is_none()), (parent.path().join(name).as_path(), true));
        assert_eq!(fs::read_to_string(folder.join("a")).unwrap().trim(), "one");
    }
}

#[test]
fn a_clone_does_not_touch_other_files() {
    let (source, parent) = (source(), tempfile::tempdir().unwrap());
    let full = parent.path().join("full");
    fs::create_dir(&full).unwrap();
    fs::write(full.join("mine"), "x").unwrap();
    fs::write(parent.path().join("file"), "x").unwrap();
    for name in ["full", "file", "", "..", ".", "a/b", r"a\b", "full/", "C:", "...", ". .", "new."] {
        assert!(clone(&url(&source), parent.path(), name, &Cancel::default()).is_err(), "{name}");
    }
    assert!(clone(&url(&source), &parent.path().join("missing"), "a", &Cancel::default()).is_err());
    assert!(clone(&url(&source), Path::new("relative"), "a", &Cancel::default()).is_err());
    assert!(clone("  ", parent.path(), "a", &Cancel::default()).is_err());
    assert_eq!(fs::read_to_string(full.join("mine")).unwrap(), "x");
    assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 2);
}

#[test]
fn a_link_is_not_an_empty_folder() {
    let (source, parent, other) = (source(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let link = parent.path().join("link");
    let args = ["/c", "mklink", "/J", link.to_str().unwrap(), other.path().to_str().unwrap()];
    assert!(std::process::Command::new("cmd").args(args).output().unwrap().status.success());
    assert!(clone(&url(&source), parent.path(), "link", &Cancel::default()).is_err());
    assert!(is_empty(other.path()) && link.exists());
}

#[test]
fn a_failed_clone_leaves_no_folder() {
    let parent = tempfile::tempdir().unwrap();
    // Git itself hides only the first password in its output.
    for url in ["https://sam:secret@127.0.0.1:1/missing", "https://sam:x/secret@127.0.0.1:1/missing"] {
        let error = clone(url, parent.path(), "a", &Cancel::default()).unwrap_err();
        assert!(!error.to_string().contains("secret"), "{error}");
        assert!(is_empty(parent.path()));
    }
}

#[test]
fn a_canceled_clone_leaves_no_folder() {
    let parent = tempfile::tempdir().unwrap();
    // This server never answers.
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("git://127.0.0.1:{}/a", server.local_addr().unwrap().port());
    let (cancel, folder) = (Cancel::default(), parent.path().join("a"));
    let stop = cancel.clone();
    let thread = std::thread::spawn(move || {
        let connection = server.accept().unwrap();
        assert!(folder.join(".git").exists());
        stop.cancel();
        connection
    });
    let error = clone(&url, parent.path(), "a", &cancel).unwrap_err();
    thread.join().unwrap();
    assert_eq!(error.output, CANCELED);
    assert!(is_empty(parent.path()));
}

#[test]
fn a_missing_submodule_does_not_stop_the_clone() {
    let (source, parent) = (source(), tempfile::tempdir().unwrap());
    source.sh(&["-c", "protocol.file.allow=always", "submodule", "--quiet", "add", &url(&source), "sub"]);
    source.sh(&["config", "-f", ".gitmodules", "submodule.sub.url", &(url(&source) + "-gone")]);
    source.commit_all("sub");
    let (folder, failure) = clone(&url(&source), parent.path(), "a", &Cancel::default()).unwrap();
    assert!(folder.join(".git").exists() && folder.join("a").exists());
    assert!(failure.unwrap().output.contains("sub"));
}

#[test]
fn creates_a_repository_and_keeps_the_files() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path();
    fs::write(path.join("a"), "x").unwrap();
    assert_eq!(check(path).unwrap(), Place::Free);
    create(path).unwrap();
    assert_eq!(fs::read_to_string(path.join("a")).unwrap(), "x");
    assert_eq!(check(path).unwrap(), Place::Repository);
    fs::create_dir(path.join("in")).unwrap();
    let Place::Inside(root) = check(&path.join("in")).unwrap() else { panic!() };
    assert_eq!(root.canonicalize().unwrap(), path.canonicalize().unwrap());
    create(&path.join("in")).unwrap();
    assert_eq!(check(&path.join("in")).unwrap(), Place::Repository);
}

#[test]
fn a_name_of_dots_is_not_the_parent_folder() {
    let source = source();
    for name in ["...", ". .", "new."] {
        // Windows removes dots at the end of a name.
        let parent = tempfile::tempdir().unwrap();
        assert!(clone(&url(&source), parent.path(), name, &Cancel::default()).is_err());
        assert!(parent.path().exists() && is_empty(parent.path()), "{name}");
    }
}
