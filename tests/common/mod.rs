#![allow(dead_code)]
use git_client_lite::git::Git;
use std::{fs, path::Path};

pub struct TestRepo {
    pub git: Git,
    _dir: tempfile::TempDir,
}

impl TestRepo {
    pub fn new() -> TestRepo {
        let dir = tempfile::tempdir().unwrap();
        run(dir.path(), &["init", "-q", "-b", "main"]);
        TestRepo::at(dir)
    }

    /// Clones `source` into a new folder.
    pub fn clone_of(source: &Path) -> TestRepo {
        let dir = tempfile::tempdir().unwrap();
        run(dir.path(), &["clone", "-q", "-c", "core.autocrlf=false", source.to_str().unwrap(), "."]);
        TestRepo::at(dir)
    }

    /// A merge of `side` into `main` with a conflict in the file `a`.
    pub fn conflict() -> TestRepo {
        let repo = TestRepo::new();
        repo.write("a", "base\n");
        repo.commit_all("base");
        repo.sh(&["switch", "-q", "-c", "side"]);
        repo.write("a", "side\n");
        repo.commit_all("side");
        repo.sh(&["switch", "-q", "main"]);
        repo.write("a", "main\n");
        repo.commit_all("main");
        assert!(repo.git.run(&["merge", "side"]).is_err());
        repo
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
