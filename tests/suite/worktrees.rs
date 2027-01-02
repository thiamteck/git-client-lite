use crate::common::TestRepo;
use git_client_lite::branches::{self, Branch};
use git_client_lite::git::Git;
use git_client_lite::worktrees::*;
use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// A repository in the folder `shop`, and the folder above it.
fn shop() -> (tempfile::TempDir, TestRepo) {
    let source = TestRepo::new();
    source.write("a", "a\n");
    source.write(".gitignore", "*.env\nout/\n");
    source.commit_all("base");
    // Git reports long names, but the temporary folder can have a short one, such as `C:\Users\RUNNER~1`.
    let long = std::env::temp_dir().canonicalize().unwrap();
    let long = long.to_str().unwrap().trim_start_matches(r"\\?\");
    (tempfile::tempdir_in(long).unwrap(), source)
}

fn local(name: &str) -> Branch {
    Branch { name: name.into(), remote: None, current: false, favorite: false, worktree: None }
}

fn added(repo: &TestRepo, dir: &Path, branch: &str) -> (Git, Worktree) {
    let folder = add(&repo.git, &local("main"), branch, dir, branch).unwrap();
    (Git::open(&folder).unwrap(), find(repo, &folder).unwrap())
}

fn find(repo: &TestRepo, folder: &Path) -> Option<Worktree> {
    list(&repo.git).unwrap().into_iter().find(|worktree| worktree.folder == folder.to_path_buf())
}

fn write(git: &Git, path: &str, text: &str) {
    let file = git.root().join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

#[test]
fn lists_worktrees() {
    let (dir, repo) = shop();
    let head = repo.sh(&["rev-parse", "HEAD"]);
    let other = add(&repo.git, &local("main"), "two-words-文", dir.path(), "two words 文").unwrap();
    let other = Git::open(&other).unwrap();
    let (gone, _) = added(&repo, dir.path(), "gone");
    fs::remove_dir_all(gone.root()).unwrap();
    repo.sh(&["worktree", "add", "-q", "--detach", dir.path().join("free").to_str().unwrap()]);
    for git in [&repo.git, &other] {
        let all = list(git).unwrap();
        assert!(all.iter().all(|worktree| worktree.head == head));
        let is_current: Vec<_> = all.iter().filter(|worktree| worktree.current).map(|w| w.folder.as_path()).collect();
        assert_eq!(is_current, [git.root()]);
        assert_eq!(all.iter().map(|worktree| worktree.main).collect::<Vec<_>>(), [true, false, false, false]);
        let missing: Vec<_> = all.iter().filter(|worktree| worktree.missing).map(|w| w.branch.as_deref()).collect();
        assert_eq!(missing, [Some("gone")]);
        let branch = |name: &str| {
            let folder = if name == "main" { repo.git.root().into() } else { dir.path().join(name) };
            all.iter().find(|worktree| worktree.folder == folder).unwrap().branch.as_deref()
        };
        let branches = ["main", "two words 文", "gone", "free"].map(branch);
        assert_eq!(branches, [Some("main"), Some("two-words-文"), Some("gone"), None]);
    }
}

#[test]
fn a_branch_knows_its_other_worktree() {
    let (dir, repo) = shop();
    let other = added(&repo, dir.path(), "other").0;
    let used = |git: &Git| -> Vec<(String, Option<PathBuf>)> {
        branches::list(git).unwrap().into_iter().map(|branch| (branch.name, branch.worktree)).collect()
    };
    let root = |git: &Git| Some(git.root().to_path_buf());
    assert_eq!(used(&repo.git), [("main".into(), None), ("other".into(), root(&other))]);
    assert_eq!(used(&other), [("main".into(), root(&repo.git)), ("other".into(), None)]);
}

#[test]
fn adds_a_worktree() {
    let (_server, _, repo) = crate::branches::remote();
    let dir = tempfile::tempdir().unwrap();
    let branches = || repo.sh(&["for-each-ref", "--format=%(refname:short) %(upstream:short)", "refs/heads"]);
    repo.sh(&["branch", "--no-track", "free"]);
    let free = add(&repo.git, &local("free"), "", dir.path(), "free").unwrap();
    assert_eq!(Git::open(&free).unwrap().text(&["branch", "--show-current"]).unwrap(), "free");
    add(&repo.git, &local("main"), "main-2", dir.path(), "second").unwrap();
    let remote = Branch { remote: Some("origin".into()), ..local("feature/x") };
    add(&repo.git, &remote, "feature/x", dir.path(), "third").unwrap();
    assert_eq!(branches(), "feature/x origin/feature/x\nfree \nmain origin/main\nmain-2");

    // Nothing stays after an error, and a used folder keeps its files.
    fs::create_dir(dir.path().join("full")).unwrap();
    fs::write(dir.path().join("full/x"), "x").unwrap();
    fs::create_dir(repo.git.root().join("inside")).unwrap();
    let before = (branches(), list(&repo.git).unwrap().len());
    let inside = repo.git.root().join("inside");
    for (new, parent, folder) in [
        ("new", dir.path(), "full"),
        ("new", dir.path(), ".."),
        ("new", dir.path(), "a/b"),
        ("new", repo.git.root(), "b"),
        ("new", &inside, "b"),
        ("new", &free, "b"),
        ("Feature/y", dir.path(), "b"),
        ("main", dir.path(), "b"),
        ("bad..name", dir.path(), "b"),
        ("", dir.path(), "b"),
    ] {
        assert!(add(&repo.git, &local("main"), new, parent, folder).is_err(), "{new} {folder}");
        assert_eq!((branches(), list(&repo.git).unwrap().len()), before, "{new} {folder}");
        assert!(!parent.join("b").exists());
    }
    assert_eq!(fs::read(dir.path().join("full/x")).unwrap(), b"x");
}

#[test]
fn a_failed_checkout_leaves_no_branch() {
    let (dir, repo) = shop();
    repo.write(".gitattributes", "a filter=broken\n");
    repo.commit_all("filter");
    repo.sh(&["config", "filter.broken.smudge", "false"]);
    repo.sh(&["config", "filter.broken.required", "true"]);
    assert!(add(&repo.git, &local("main"), "new", dir.path(), "b").is_err());
    assert_eq!(repo.sh(&["branch", "--format=%(refname:short)"]), "main");
    assert!(!dir.path().join("b").exists());
}

#[test]
fn names_what_a_delete_loses() {
    for hidden in [false, true] {
        let (dir, repo) = shop();
        if hidden {
            repo.sh(&["config", "status.showUntrackedFiles", "no"]);
        }
        let lost = |name: &str, change: &dyn Fn(&Git)| {
            let (git, worktree) = added(&repo, dir.path(), name);
            change(&git);
            losses(&repo.git, &worktree).unwrap()
        };
        let none = Losses::default();
        assert_eq!(lost("clean", &|_| {}), none);
        assert_eq!(none.refusal(), None);
        let changed = |names: &[&str]| Losses {
            changed: names.iter().map(|name| name.to_string()).collect(),
            ..Losses::default()
        };
        assert_eq!(lost("edit", &|git| write(git, "a", "b\n")), changed(&["a"]));
        let staged = lost("staged", &|git| {
            write(git, "new 文", "b\n");
            git.run(&["add", "."]).unwrap();
            git.run(&["mv", "a", "b"]).unwrap();
        });
        assert_eq!(staged, changed(&["a", "b", "new 文"]));
        let new = lost("new", &|git| write(git, "dir/new", "b\n"));
        assert_eq!(new, changed(&["dir/"]));
        assert!(new.refusal().unwrap().contains("dir/"));
        let ignored = lost("ignored", &|git| {
            write(git, "my.env", "b\n");
            write(git, "out/1/x", "b\n");
        });
        assert_eq!(ignored, Losses { ignored: vec!["my.env".into(), "out/".into()], ..Losses::default() });
        assert_eq!(ignored.refusal(), None);
        for flag in ["--skip-worktree", "--assume-unchanged"] {
            let skipped = lost(&flag[2..], &|git| {
                git.run(&["update-index", flag, "a"]).unwrap();
                write(git, "a", "my settings\n");
            });
            assert_eq!(skipped, Losses { ignored: vec!["a".into()], ..Losses::default() });
        }
        let bisect = lost("bisect", &|git| drop(git.run(&["bisect", "start"]).unwrap()));
        assert!(bisect.open && bisect.refusal().is_some());
        let commit = lost("commit", &|git| {
            git.run(&["checkout", "-q", "--detach"]).unwrap();
            git.run(&["commit", "-q", "--allow-empty", "-m", "x"]).unwrap();
        });
        assert_eq!(commit, Losses { commits: 1, ..Losses::default() });
        assert!(commit.refusal().is_some());
        let merge = lost("merge", &|git| {
            git.run(&["switch", "-q", "-c", "side"]).unwrap();
            git.run(&["commit", "-q", "--allow-empty", "-m", "x"]).unwrap();
            git.run(&["switch", "-q", "merge"]).unwrap();
            git.run(&["merge", "-q", "--no-ff", "--no-commit", "side"]).unwrap();
        });
        assert!(merge.open && merge.refusal().is_some());
    }
}

#[test]
fn many_names_are_short() {
    let names: Vec<String> = (1..=12).map(|i| format!("file {i}")).collect();
    let text = Losses { changed: names, ..Losses::default() }.refusal().unwrap();
    assert!(text.contains("file 10\n") && !text.contains("file 11") && text.contains("2 more"), "{text}");
}

#[test]
fn a_delete_loses_nothing_else() {
    let (dir, repo) = shop();
    let (git, worktree) = added(&repo, dir.path(), "other");
    write(&git, "my.env", "b\n");
    let seen = losses(&repo.git, &worktree).unwrap();
    // A file that appears after the question
    for new in ["new", "second.env"] {
        write(&git, new, "b\n");
        assert!(remove(&repo.git, &worktree, &seen).is_err());
        assert!(git.root().join(new).exists() && git.root().join("my.env").exists());
        fs::remove_file(git.root().join(new)).unwrap();
    }
    write(&git, "a", "edit\n");
    let edited = losses(&repo.git, &worktree).unwrap();
    assert!(remove(&repo.git, &worktree, &edited).is_err());
    assert_eq!(fs::read(git.root().join("a")).unwrap(), b"edit\n");
    write(&git, "a", "a\n");
    remove(&repo.git, &worktree, &seen).unwrap();
    assert!(!git.root().exists() && find(&repo, git.root()).is_none());
    assert_eq!(repo.sh(&["branch", "--format=%(refname:short)"]), "main\nother");
    // The main folder and the current one stay.
    let all = list(&repo.git).unwrap();
    assert!(remove(&repo.git, &all[0], &Losses::default()).is_err());
}

#[test]
fn a_file_in_use_keeps_the_whole_worktree() {
    let (dir, repo) = shop();
    let (git, worktree) = added(&repo, dir.path(), "other");
    write(&git, "my.env", "b\n");
    let seen = losses(&repo.git, &worktree).unwrap();
    let lock = fs::OpenOptions::new().read(true).share_mode(7).open(git.root().join("a")).unwrap();
    let error = remove(&repo.git, &worktree, &seen).unwrap_err();
    drop(lock);
    assert!(error.output.contains("Another program uses"), "{}", error.output);
    assert_eq!(losses(&repo.git, &worktree).unwrap(), seen);
    // The user can also lock a worktree in Git.
    repo.sh(&["worktree", "lock", git.root().to_str().unwrap()]);
    assert!(remove(&repo.git, &worktree, &seen).unwrap_err().output.contains("lock"));
    assert_eq!(losses(&repo.git, &worktree).unwrap(), seen);
    repo.sh(&["worktree", "unlock", git.root().to_str().unwrap()]);
    remove(&repo.git, &worktree, &seen).unwrap();
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn a_submodule_stops_the_delete() {
    let (dir, repo) = shop();
    let (_other, library) = shop();
    let (git, worktree) = added(&repo, dir.path(), "other");
    let source = library.git.root().to_str().unwrap();
    git.run(&["-c", "protocol.file.allow=always", "submodule", "--quiet", "add", source, "lib"]).unwrap();
    git.run(&["commit", "-qm", "lib"]).unwrap();
    // Only the worktree has the commits of its submodule.
    let losses = losses(&repo.git, &worktree).unwrap();
    assert!(losses.refusal().unwrap().contains("submodule"));
    assert!(remove(&repo.git, &worktree, &losses).is_err() && git.root().join("lib/a").exists());
}

#[test]
fn a_delete_does_not_follow_a_link() {
    let (dir, repo) = shop();
    let (git, worktree) = added(&repo, dir.path(), "other");
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("x"), "x").unwrap();
    fs::create_dir(git.root().join("out")).unwrap();
    let link = git.root().join("out").join("link").to_string_lossy().replace('/', "\\");
    let out =
        std::process::Command::new("cmd").args(["/c", "mklink", "/J", &link]).arg(outside.path()).output().unwrap();
    assert!(out.status.success() && git.root().join("out/link/x").exists());
    remove(&repo.git, &worktree, &losses(&repo.git, &worktree).unwrap()).unwrap();
    assert!(outside.path().join("x").exists() && !git.root().exists());
}

#[test]
fn a_missing_folder_loses_only_its_entry() {
    let (dir, repo) = shop();
    let (git, _) = added(&repo, dir.path(), "other");
    let moved = dir.path().join("moved");
    fs::rename(git.root(), &moved).unwrap();
    let worktree = find(&repo, git.root()).unwrap();
    assert!(worktree.missing);
    assert_eq!(losses(&repo.git, &worktree).unwrap(), Losses::default());
    remove(&repo.git, &worktree, &Losses::default()).unwrap();
    assert!(find(&repo, git.root()).is_none() && moved.join("a").exists());
    // Another folder with this name is not the worktree.
    let (git, _) = added(&repo, dir.path(), "second");
    fs::remove_file(git.root().join(".git")).unwrap();
    let worktree = find(&repo, git.root()).unwrap();
    assert!(worktree.missing && remove(&repo.git, &worktree, &Losses::default()).is_err());
    assert!(git.root().join("a").exists());
}

/// Moves the worktree by hand, and another repository takes its folder.
#[test]
fn another_repository_in_the_folder_stays() {
    let (dir, repo) = shop();
    for (name, is_worktree) in [("first", false), ("second", true)] {
        let (git, worktree) = added(&repo, dir.path(), name);
        fs::rename(git.root(), dir.path().join(format!("{name} moved"))).unwrap();
        let other = if is_worktree {
            added(&repo, dir.path(), "other").0
        } else {
            fs::create_dir(dir.path().join("new")).unwrap();
            Git::outside(&dir.path().join("new")).run(&["init", "-q"]).unwrap();
            Git::open(&dir.path().join("new")).unwrap()
        };
        fs::rename(other.root(), git.root()).unwrap();
        let error = losses(&repo.git, &worktree).unwrap_err();
        assert!(error.output.contains("another repository or worktree"), "{}", error.output);
        assert!(remove(&repo.git, &worktree, &Losses::default()).is_err());
        assert!(git.root().join(".git").exists() && find(&repo, git.root()).is_some());
    }
}

#[test]
fn a_nested_repository_stops_the_delete() {
    let (dir, repo) = shop();
    let (git, worktree) = added(&repo, dir.path(), "other");
    write(&git, "nested/n", "n");
    let nested = Git::outside(&git.root().join("nested"));
    nested.run(&["init", "-q"]).unwrap();
    nested.run(&["add", "."]).unwrap();
    nested.run(&["-c", "user.name=T", "-c", "user.email=t@example.com", "commit", "-qm", "n"]).unwrap();
    git.run(&["add", "nested"]).unwrap();
    git.run(&["commit", "-qm", "nested"]).unwrap();
    let seen = losses(&repo.git, &worktree).unwrap();
    assert!(seen.refusal().unwrap().contains("submodule"));
    assert!(remove(&repo.git, &worktree, &seen).is_err() && git.root().join("nested/n").exists());
    // In a new worktree, the folder is empty, so a delete loses nothing.
    let second = add(&repo.git, &local("other"), "second", dir.path(), "second").unwrap();
    let worktree = find(&repo, &second).unwrap();
    remove(&repo.git, &worktree, &losses(&repo.git, &worktree).unwrap()).unwrap();
    assert!(!second.exists());
}

#[test]
fn a_worktree_inside_stops_the_delete() {
    let (dir, repo) = shop();
    let (git, worktree) = added(&repo, dir.path(), "other");
    let inner = git.root().join("out/inner");
    repo.sh(&["worktree", "add", "-q", "-b", "inner", inner.to_str().unwrap()]);
    fs::write(inner.join("a"), "edit").unwrap();
    let error = losses(&repo.git, &worktree).unwrap_err();
    assert!(error.output.contains("out/inner"), "{}", error.output);
    assert!(remove(&repo.git, &worktree, &Losses::default()).is_err());
    assert_eq!(fs::read(inner.join("a")).unwrap(), b"edit");
}

#[test]
fn finds_a_new_file_with_a_long_path() {
    let (dir, repo) = shop();
    repo.sh(&["config", "core.longpaths", "false"]);
    let (git, worktree) = added(&repo, dir.path(), "other");
    let deep = git.root().canonicalize().unwrap().join(["d".repeat(60).as_str(); 5].join("\\"));
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("new"), "x").unwrap();
    assert_eq!(losses(&repo.git, &worktree).unwrap().changed.len(), 1);
}

#[test]
fn a_delete_keeps_an_older_folder() {
    let (dir, repo) = shop();
    for (name, is_folder) in [("first", true), ("second", false)] {
        let (git, worktree) = added(&repo, dir.path(), name);
        let old = dir.path().join(format!("{name}.deleted"));
        if is_folder {
            fs::create_dir(&old).unwrap();
        } else {
            fs::write(&old, "x").unwrap();
        }
        let error = remove(&repo.git, &worktree, &Losses::default()).unwrap_err();
        assert!(error.output.contains(".deleted exists"), "{}", error.output);
        assert!(old.exists() && git.root().join("a").exists());
    }
    assert_eq!(fs::read(dir.path().join("second.deleted")).unwrap(), b"x");
}

#[test]
fn a_folder_that_comes_back_stays() {
    let (dir, repo) = shop();
    let (git, _) = added(&repo, dir.path(), "other");
    let away = dir.path().join("away");
    fs::rename(git.root(), &away).unwrap();
    let worktree = find(&repo, git.root()).unwrap();
    fs::rename(&away, git.root()).unwrap();
    assert!(worktree.missing && remove(&repo.git, &worktree, &Losses::default()).is_err());
    assert!(git.root().join("a").exists());
}

#[test]
fn adds_a_worktree_beside_a_bare_repository() {
    let (dir, repo) = shop();
    let folder = dir.path().join("shop");
    let bare = folder.join(".git");
    repo.sh(&["clone", "-q", "--bare", repo.git.root().to_str().unwrap(), bare.to_str().unwrap()]);
    let main = folder.join("main");
    Git::outside(&folder).run(&["worktree", "add", "-q", main.to_str().unwrap(), "main"]).unwrap();
    let git = Git::open(&main).unwrap();
    assert_eq!(list(&git).unwrap().iter().map(|worktree| worktree.bare).collect::<Vec<_>>(), [true, false]);
    assert!(add(&git, &local("main"), "new", &folder, "new").unwrap().join("a").exists());
    assert!(add(&git, &local("main"), "third", &main, "third").is_err());
}

#[test]
fn a_failed_hook_keeps_the_new_worktree() {
    let (dir, repo) = shop();
    fs::write(repo.git.git_path("hooks/post-checkout"), "#!/bin/sh\nexit 1\n").unwrap();
    let folder = add(&repo.git, &local("main"), "new", dir.path(), "new").unwrap();
    assert!(folder.join("a").exists() && find(&repo, &folder).is_some());
}
