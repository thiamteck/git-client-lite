use git_client_lite::git::Git;
use std::{fs, path::Path};

pub struct TestRepo {
    pub git: Git,
    _dir: tempfile::TempDir,
}

impl TestRepo {
    pub fn new() -> TestRepo {
        TestRepo::with_hash("sha1")
    }

    /// Creates a repository with `sha1` or `sha256` hashes.
    pub fn with_hash(format: &str) -> TestRepo {
        let dir = tempfile::tempdir().unwrap();
        run(dir.path(), &["init", "-q", "-b", "main", "--object-format", format]);
        TestRepo::at(dir)
    }

    /// Clones `source` into a new folder.
    pub fn clone_of(source: &Path) -> TestRepo {
        let dir = tempfile::tempdir().unwrap();
        run(dir.path(), &["clone", "-q", "-c", "core.autocrlf=false", source.to_str().unwrap(), "."]);
        TestRepo::at(dir)
    }

    /// Adds a linked worktree with a new branch.
    pub fn worktree(&self, branch: &str) -> TestRepo {
        let dir = tempfile::tempdir().unwrap();
        self.sh(&["worktree", "add", "-q", "-b", branch, dir.path().to_str().unwrap()]);
        TestRepo { git: Git::open(dir.path()).unwrap(), _dir: dir }
    }

    /// A merge of `side` into `main` with a conflict in the file `a`.
    pub fn conflict() -> TestRepo {
        TestRepo::merge_of(&[("a", "base\n")], &[("a", "main\n")], &[("a", "side\n")])
    }

    /// A change of the file `a` on `side`, and another one on `main`. The file `b` is equal on both.
    pub fn two_sides() -> TestRepo {
        let repo = TestRepo::new();
        repo.commit_files("base", &[("a", "base\n"), ("b", "b\n")]);
        repo.sh(&["switch", "-q", "-c", "side"]);
        repo.commit_files("side", &[("a", "side\n"), ("b", "b\n")]);
        repo.sh(&["switch", "-q", "main"]);
        repo.commit_files("main", &[("a", "main\n"), ("b", "b\n")]);
        repo
    }

    /// A merge of `side` into `main` with a conflict. Each list has all files of one version.
    pub fn merge_of(
        base: &[(&str, impl AsRef<[u8]>)],
        yours: &[(&str, impl AsRef<[u8]>)],
        theirs: &[(&str, impl AsRef<[u8]>)],
    ) -> TestRepo {
        let repo = TestRepo::new();
        repo.commit_files("base", base);
        repo.sh(&["switch", "-q", "-c", "side"]);
        repo.commit_files("side", theirs);
        repo.sh(&["switch", "-q", "main"]);
        repo.commit_files("main", yours);
        assert!(repo.git.run(&["merge", "side"]).is_err());
        repo
    }

    /// The submodule `sub` is at another commit on `side` and on `main`. Returns it, and the commits of both.
    pub fn two_submodule_sides() -> (TestRepo, TestRepo, [String; 2]) {
        let inner = TestRepo::new();
        inner.commit_files("base", &[("x", "base\n")]);
        inner.write(".gitignore", "*.env\n");
        inner.commit_all("ignore");
        for name in ["yours", "theirs"] {
            inner.sh(&["switch", "-q", "-c", name, "main"]);
            inner.write("x", name);
            inner.commit_all(&format!("lib {name}"));
        }
        let commits = ["yours", "theirs"].map(|name| inner.sh(&["rev-parse", name]));
        inner.sh(&["switch", "-q", "main"]);
        let repo = TestRepo::new();
        let url = inner.git.root().to_str().unwrap();
        repo.sh(&["-c", "protocol.file.allow=always", "submodule", "--quiet", "add", url, "sub"]);
        repo.commit_all("base");
        repo.sh(&["switch", "-q", "-c", "side"]);
        for (branch, commit) in [("side", &commits[1]), ("main", &commits[0])] {
            repo.sh(&["switch", "-q", branch]);
            repo.sh(&["-C", "sub", "checkout", "-q", "--detach", commit]);
            repo.commit_all(branch);
        }
        (repo, inner, commits)
    }

    fn commit_files(&self, message: &str, files: &[(&str, impl AsRef<[u8]>)]) {
        self.sh(&["rm", "-rq", "--ignore-unmatch", "."]);
        for (path, content) in files {
            fs::write(self.git.root().join(path), content).unwrap();
        }
        self.commit_all(message);
    }

    fn at(dir: tempfile::TempDir) -> TestRepo {
        // Write the settings directly, because five more git calls per repository make the tests slow.
        let config = dir.path().join(".git/config");
        let settings = "[user]\nname = Test\nemail = test@example.invalid\n[core]\nautocrlf = false\n\
                        hooksPath = .git/hooks\n[commit]\ngpgsign = false\n";
        fs::write(&config, fs::read_to_string(&config).unwrap() + settings).unwrap();
        TestRepo { git: Git::open(dir.path()).unwrap(), _dir: dir }
    }

    pub fn write(&self, path: &str, content: &str) {
        let file = self.git.root().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    }

    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.git.root().join(path)).unwrap()
    }

    pub fn delete(&self, path: &str) {
        fs::remove_file(self.git.root().join(path)).unwrap();
    }

    /// Runs git and returns its output without the last line end.
    pub fn sh(&self, args: &[&str]) -> String {
        run(self.git.root(), args)
    }

    pub fn commit_all(&self, message: &str) {
        self.sh(&["add", "-A"]);
        self.sh(&["commit", "-q", "-m", message]);
    }
}

fn run(folder: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(["-c", "core.quotepath=false"])
        .args(args)
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim_end().to_string()
}
