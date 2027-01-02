use std::fmt;
use std::io::{self, ErrorKind, Write};
use std::ops::RangeInclusive;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// The app reads and writes texts in UTF-8. With these settings of the user, they are different or have more lines.
const SETTINGS: [&str; 6] =
    ["-c", "i18n.commitEncoding=UTF-8", "-c", "i18n.logOutputEncoding=UTF-8", "-c", "log.showSignature=false"];

/// A command that ended, for the console.
#[derive(Clone, Debug)]
pub struct Record {
    /// Without `SETTINGS`.
    pub args: Vec<String>,
    pub input: Vec<u8>,
    pub output: String,
    pub ok: bool,
}

pub type Recorder = Arc<dyn Fn(Record) + Send + Sync>;

/// Runs the installed `git` in one repository.
#[derive(Clone)]
pub struct Git {
    root: PathBuf,
    /// The Git folder of this worktree. In a linked worktree, it is not `<root>/.git`.
    folder: PathBuf,
    /// The Git folder that all worktrees share.
    common: PathBuf,
    env: Vec<(String, PathBuf)>,
    recorder: Option<Recorder>,
}

#[derive(Clone, Debug)]
pub struct GitError {
    pub command: String,
    pub output: String,
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        // The command of a commit has the complete message.
        write!(f, "{}\n\n{}", self.command.lines().next().unwrap_or_default(), self.output)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum OpenError {
    GitMissing,
    GitTooOld(String),
    NotARepository(PathBuf),
    /// Git found a repository but does not open it. This is the output of Git.
    Refused(String),
}

/// The output of a command that the user canceled.
pub const CANCELED: &str = "Canceled";

/// Stops a running command from another thread.
#[derive(Clone, Default)]
pub struct Cancel(Arc<Mutex<CancelState>>);

#[derive(Default)]
struct CancelState {
    canceled: bool,
    process: Option<u32>,
}

impl Cancel {
    pub fn cancel(&self) {
        let mut state = self.0.lock().unwrap();
        state.canceled = true;
        if let Some(id) = state.process {
            // `git fetch` starts child processes, so stop the whole tree.
            let _ = Command::new("taskkill")
                .args(["/T", "/F", "/PID", &id.to_string()])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
    }
}

/// Runs a program without a window, and writes `input` to it. After `cancel`, the text of the error is `CANCELED`.
pub(crate) fn run_program(mut command: Command, input: Vec<u8>, cancel: &Cancel) -> io::Result<Output> {
    let canceled = || Err(io::Error::other(CANCELED));
    let mut state = cancel.0.lock().unwrap();
    if state.canceled {
        return canceled();
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    state.process = Some(child.id());
    drop(state);

    // Write from a second thread, because the program can fill its output before it reads all input.
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || {
        // The program can stop early. Its own error is more useful than a broken pipe.
        let _ = stdin.write_all(&input);
    });
    let out = child.wait_with_output();
    let _ = writer.join();
    let mut state = cancel.0.lock().unwrap();
    state.process = None;
    if state.canceled { canceled() } else { out }
}

pub fn check_version(output: &str) -> Result<(), OpenError> {
    let version = output.trim().trim_start_matches("git version ");
    let mut parts = version.split('.').map(|part| part.parse().unwrap_or(0));
    let found: (u32, u32) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    if found >= (2, 34) { Ok(()) } else { Err(OpenError::GitTooOld(version.to_string())) }
}

impl Git {
    pub fn open(folder: &Path) -> Result<Git, OpenError> {
        let version = Command::new("git").arg("--version").creation_flags(CREATE_NO_WINDOW).output();
        let version = version.map_err(|_| OpenError::GitMissing)?;
        check_version(&String::from_utf8_lossy(&version.stdout))?;
        let git = Git::outside(folder);
        let paths = ["--show-toplevel", "--absolute-git-dir", "--path-format=absolute", "--git-common-dir"];
        match git.text(&[&["rev-parse"], &paths[..]].concat()) {
            Ok(paths) => {
                let mut paths = paths.lines().map(PathBuf::from);
                let mut next = || paths.next().unwrap_or_default();
                Ok(Git { root: next(), folder: next(), common: next(), env: vec![], recorder: None })
            }
            Err(error) if folder.is_dir() && !error.output.contains("not a git repository") => {
                Err(OpenError::Refused(error.output))
            }
            Err(_) => Err(OpenError::NotARepository(folder.to_path_buf())),
        }
    }

    /// Runs commands in a folder that is not a repository, such as a clone.
    pub fn outside(folder: &Path) -> Git {
        let root = folder.to_path_buf();
        Git { root, folder: PathBuf::new(), common: PathBuf::new(), env: vec![], recorder: None }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Tells if a file, a folder, or a link exists at this Git path.
    pub fn is_on_disk(&self, path: &str) -> bool {
        self.root.join(path).symlink_metadata().is_ok()
    }

    pub fn run(&self, args: &[&str]) -> Result<Vec<u8>, GitError> {
        self.run_codes(args, 0..=0)
    }

    /// Runs a command that also succeeds with other exit codes, such as a diff.
    pub fn run_codes(&self, args: &[&str], codes: RangeInclusive<i32>) -> Result<Vec<u8>, GitError> {
        Ok(self.run_output(args, codes)?.stdout)
    }

    /// Also returns the exit code and the error text.
    pub fn run_output(&self, args: &[&str], codes: RangeInclusive<i32>) -> Result<Output, GitError> {
        self.execute(args, vec![], &Cancel::default(), codes)
    }

    /// Returns the output as text, without the line end.
    pub fn text(&self, args: &[&str]) -> Result<String, GitError> {
        Ok(String::from_utf8_lossy(&self.run(args)?).trim_end().to_string())
    }

    /// Runs a command that reads its data from the input.
    pub fn run_input(&self, args: &[&str], input: Vec<u8>) -> Result<Vec<u8>, GitError> {
        Ok(self.execute(args, input, &Cancel::default(), 0..=0)?.stdout)
    }

    /// Runs a command for a list of paths. Each path is taken literally.
    pub fn run_paths(&self, args: &[&str], paths: &[&str]) -> Result<Vec<u8>, GitError> {
        let args = [args, &["--pathspec-from-file=-", "--pathspec-file-nul"]].concat();
        self.run_input(&args, paths.join("\0").into_bytes())
    }

    pub fn run_cancellable(&self, args: &[&str], cancel: &Cancel) -> Result<Vec<u8>, GitError> {
        Ok(self.execute(args, vec![], cancel, 0..=0)?.stdout)
    }

    /// Returns a copy that sets one more environment variable.
    pub fn with_env(&self, key: &str, value: &Path) -> Git {
        let mut git = self.clone();
        git.env.push((key.to_string(), value.to_path_buf()));
        git
    }

    /// Returns a copy that reports each command after its end.
    pub fn recorded(&self, recorder: Recorder) -> Git {
        Git { recorder: Some(recorder), ..self.clone() }
    }

    /// Returns the path of a file that belongs to this worktree, such as `index` or `MERGE_HEAD`.
    pub fn git_path(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    /// Returns the path of a file that belongs to all worktrees.
    pub fn common_path(&self, name: &str) -> PathBuf {
        self.common.join(name)
    }

    /// Tells if the current branch has a commit.
    pub fn has_commits(&self) -> bool {
        self.run(&["rev-parse", "--verify", "-q", "HEAD"]).is_ok()
    }

    fn execute(
        &self,
        args: &[&str],
        input: Vec<u8>,
        cancel: &Cancel,
        codes: RangeInclusive<i32>,
    ) -> Result<Output, GitError> {
        let Some(recorder) = &self.recorder else { return self.start(args, input, cancel, codes) };
        let result = self.start(args, input.clone(), cancel, codes);
        let output = match &result {
            Ok(out) if out.stdout.contains(&0) => format!("{}(data)", String::from_utf8_lossy(&out.stderr)),
            Ok(out) => String::from_utf8_lossy(&[&out.stderr[..], &out.stdout].concat()).into(),
            Err(error) => error.output.clone(),
        };
        let args = args.iter().map(|arg| arg.to_string()).collect();
        recorder(Record { args, input, output, ok: result.is_ok() });
        result
    }

    fn start(
        &self,
        args: &[&str],
        input: Vec<u8>,
        cancel: &Cancel,
        codes: RangeInclusive<i32>,
    ) -> Result<Output, GitError> {
        let error = |output: String| GitError { command: format!("git {}", args.join(" ")), output };
        let mut command = Command::new("git");
        command
            .args(SETTINGS)
            .args(args)
            .current_dir(&self.root)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_LITERAL_PATHSPECS", "1")
            .envs(self.env.iter().map(|(key, value)| (key, value)));
        let out = run_program(command, input, cancel).map_err(|e| {
            error(if e.kind() == ErrorKind::NotFound { "Git was not found.".into() } else { e.to_string() })
        })?;
        if out.status.code().is_some_and(|code| codes.contains(&code)) {
            return Ok(out);
        }
        let text = [out.stderr, out.stdout].concat();
        Err(error(String::from_utf8_lossy(&text).trim().to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_new_version() {
        assert_eq!(check_version("git version 2.53.0.windows.1"), Ok(()));
        assert_eq!(check_version("git version 3.0.0"), Ok(()));
    }

    #[test]
    fn rejects_an_old_version() {
        assert_eq!(check_version("git version 2.33.1"), Err(OpenError::GitTooOld("2.33.1".into())));
    }
}
