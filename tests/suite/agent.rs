use crate::common::TestRepo;
use git_client_lite::agent::*;
use git_client_lite::diff::file_blocks;
use git_client_lite::git::{CANCELED, Cancel, Git, GitError};
use git_client_lite::part::Choice;
use git_client_lite::state::Changes;
use git_client_lite::status;
use std::cell::Cell;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CUT: &str = "[The app cut this diff here.]";

/// Collects all open changes.
fn all(repo: &TestRepo, amend: bool) -> Request {
    let entries = status::load(&repo.git).unwrap().entries;
    collect(&repo.git, &entries, &HashMap::new(), amend).unwrap()
}

fn request(diffs: &[&str]) -> Request {
    Request {
        files: (1..=diffs.len()).map(|i| format!("changed file{i}")).collect(),
        diffs: diffs.iter().map(|diff| diff.to_string()).collect(),
        subjects: vec!["feat: new".into(), "fix: old".into()],
        branch: "GCL-7-login".into(),
    }
}

#[test]
fn has_only_the_checked_blocks() {
    let repo = TestRepo::new();
    let text = |first: &str, last: &str| format!("{first}\n{}{last}\n", "same\n".repeat(9));
    repo.write("a", &text("one", "two"));
    repo.commit_all("base");
    repo.write("a", &text("CHECKED", "SECRET"));
    repo.write("b", "SECRET TOO\n");
    let mut entries = status::load(&repo.git).unwrap().entries;
    entries.retain(|entry| entry.path == "a");
    let blocks = file_blocks(&repo.git, &entries[0]).unwrap().blocks;
    let mut choice = Choice::new(&blocks, true);
    choice.flip(1, None);
    let index = || fs::read(repo.git.git_path("index")).unwrap();
    let (before, state) = (index(), repo.sh(&["status", "--porcelain"]));
    let request = collect(&repo.git, &entries, &HashMap::from([("a".into(), choice)]), false).unwrap();
    assert!(index() == before && repo.sh(&["status", "--porcelain"]) == state);
    assert_eq!(request.files, ["changed a"]);
    assert!(request.diffs[0].contains("+CHECKED"), "{}", request.diffs[0]);
    for text in [&request.diffs[0], &question(&request, Changes::Diff), &question(&request, Changes::Files)] {
        assert!(!text.contains("SECRET"), "{text}");
    }
}

#[test]
fn has_each_kind_of_file() {
    let repo = TestRepo::new();
    repo.write("changed 文", "one\n");
    repo.write("deleted", "x\n");
    repo.write("old", &"line\n".repeat(20));
    repo.commit_all("base");
    repo.write("changed 文", "two\ndiff --git a/x b/x\n");
    repo.delete("deleted");
    repo.sh(&["mv", "old", "renamed"]);
    repo.write("new", "new\n");
    fs::write(repo.git.root().join("picture"), [0, 1, 2, 255]).unwrap();
    let request = all(&repo, false);
    let files = ["changed changed 文", "deleted deleted", "new new", "new picture", "renamed renamed (from old)"];
    assert_eq!(request.files, files);
    assert_eq!(request.diffs.len(), 5);
    let words = ["+diff --git a/x b/x", "-x", "+new", "Binary files", "rename from old"];
    for (diff, word) in request.diffs.iter().zip(words) {
        assert!(diff.starts_with("diff --git ") && diff.contains(word), "{diff}");
    }
}

#[test]
fn amend_has_the_complete_commit() {
    let repo = TestRepo::new();
    for name in ["base", "a"] {
        repo.write(name, "1\n");
        repo.commit_all(name);
    }
    repo.write("b", "1\n");
    let request = all(&repo, true);
    assert_eq!((request.files, request.subjects), (vec!["new a".into(), "new b".into()], vec!["base".into()]));
    let request = all(&repo, false);
    assert_eq!((request.files, request.subjects), (vec!["new b".into()], vec!["a".into(), "base".into()]));
}

#[test]
fn the_first_commit() {
    for format in ["sha1", "sha256"] {
        let repo = TestRepo::with_hash(format);
        repo.write("a", "1\n");
        let request = all(&repo, false);
        assert_eq!((request.files.join(","), request.subjects.len()), ("new a".into(), 0));
        // With a staged file, there is an index.
        repo.sh(&["add", "a"]);
        assert_eq!(all(&repo, false).files, ["new a"]);
        repo.commit_all("first");
        repo.write("b", "1\n");
        let request = all(&repo, true);
        assert_eq!((request.files.join(","), request.subjects.len()), ("new a,new b".into(), 0));
    }
}

#[test]
fn has_the_last_subjects() {
    let repo = TestRepo::new();
    for i in 1..=16 {
        repo.sh(&["commit", "-q", "--allow-empty", "-m", &format!("fix: {i}\n\nA body"), "-m", "More"]);
    }
    repo.sh(&["switch", "-q", "-c", "side", "main~1"]);
    repo.sh(&["commit", "-q", "--allow-empty", "--date=2020-01-01T00:00:00Z", "-m", "side"]);
    repo.sh(&["switch", "-q", "main"]);
    repo.sh(&["merge", "-q", "--no-ff", "-m", "a merge", "side"]);
    repo.write("a", "1\n");
    let request = all(&repo, false);
    assert_eq!(request.subjects.len(), 15);
    assert!(request.subjects.contains(&"fix: 16".into()) && !request.subjects.contains(&"a merge".into()));
    assert_eq!(request.branch, "main");
    repo.sh(&["switch", "-q", "--detach"]);
    assert_eq!(all(&repo, false).branch, "");
}

#[test]
fn settings_of_the_user_do_not_change_the_diff() {
    let repo = TestRepo::new();
    repo.write("a", "one\n");
    repo.commit_all("base");
    repo.write("a", "two\n");
    let before = all(&repo, false);
    for (key, value) in [("diff.noprefix", "true"), ("diff.external", "false"), ("color.ui", "always")] {
        repo.sh(&["config", key, value]);
    }
    let after = all(&repo, false);
    assert_eq!((before.files, before.diffs), (after.files, after.diffs));
}

#[test]
fn a_long_diff_is_cut() {
    let (one, two) = ("a".repeat(1024), "b".repeat(1024));
    // One of these starts has its cut inside a character.
    for start in ["", "x", "xx"] {
        let long = start.to_string() + &"文".repeat(70_000);
        let text = question(&request(&[&one, &long, &two]), Changes::Diff);
        assert!(text.len() < LIMIT + 8 * 1024 && text.len() > LIMIT - 8, "{}", text.len());
        assert!(text.contains(&one) && text.contains(&two) && !text.contains('\u{fffd}'));
        assert!((1..=3).all(|i| text.contains(&format!("changed file{i}"))));
        assert_eq!(text.matches(CUT).count(), 1);
    }
    assert!(!question(&request(&[&one, &two]), Changes::Diff).contains(CUT));
}

#[test]
fn the_question_for_files_has_no_diff() {
    let text = question(&request(&["+first", "+second line"]), Changes::Files);
    assert!(text.contains("1.diff: changed file1, 6 bytes\n2.diff: changed file2, 12 bytes"), "{text}");
    assert!(!text.contains("+first") && !text.contains("+second"));
    for word in ["feat: new\nfix: old", "GCL-7-login", "Never invent one"] {
        assert!(text.contains(word), "{word}");
    }
}

#[test]
fn the_question_without_history() {
    let text = question(&Request { subjects: vec![], branch: String::new(), ..request(&["+x"]) }, Changes::Diff);
    assert!(text.contains("imperative") && text.contains("+x"), "{text}");
    assert!(!text.contains("earlier messages") && !text.contains("Branch:"), "{text}");
}

/// A folder with a `claude.cmd` that stores what it gets and then runs `end`, a part of a shell script.
fn fake(end: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let script = format!(
        "here=$(dirname \"$0\")\nprintf '%s\\n' \"$@\" > \"$here/args\"\ncat > \"$here/input\"\n\
         ls > \"$here/names\"\ncat *.diff > \"$here/diffs\" 2>&1\n{end}\n"
    );
    fs::write(dir.path().join("script"), script).unwrap();
    // `sh` is beside Git, and not always in PATH.
    let git = TestRepo::new().sh(&["--exec-path"]);
    let sh = Path::new(&git).ancestors().map(|folder| folder.join("usr/bin/sh.exe")).find(|file| file.is_file());
    let sh = sh.unwrap().display().to_string().replace('/', "\\");
    let text = format!("@set PATH={};%PATH%\r\n@\"{sh}\" \"%~dp0script\" %*\r\n", sh.trim_end_matches("\\sh.exe"));
    fs::write(dir.path().join("claude.cmd"), text).unwrap();
    dir
}

/// A fake that needs 30 seconds. Like Node under the `claude.cmd` of npm, the slow program is a child process.
fn slow() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let text = "@echo x> \"%~dp0started\"\r\n@%SystemRoot%\\System32\\ping.exe -n 31 127.0.0.1\r\n";
    fs::write(dir.path().join("claude.cmd"), text).unwrap();
    dir
}

thread_local! {
    /// The next run finds a folder that an earlier process left.
    static OLD_FOLDER: Cell<bool> = const { Cell::new(false) };
}

/// The folder of the process is the same for all tests here.
fn run(dir: &tempfile::TempDir, way: Changes, limit: u64, cancel: &Cancel) -> Result<String, GitError> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|error| error.into_inner());
    if OLD_FOLDER.get() {
        fs::create_dir(folder()).unwrap();
        fs::write(folder().join("9.diff"), "SECRET").unwrap();
    }
    let request = request(&["+first", "+文"]);
    let result = ask(&dir.path().join("claude.cmd"), &request, way, Duration::from_secs(limit), cancel);
    assert!(!folder().exists());
    result
}

fn stored(dir: &tempfile::TempDir, name: &str) -> String {
    fs::read_to_string(dir.path().join(name)).unwrap()
}

const ANSWER: &str = r#"echo '{"is_error":false,"safety_stops":0,"result":"feat: add a file"}'"#;

#[test]
fn sends_the_diff() {
    let dir = fake(ANSWER);
    assert_eq!(run(&dir, Changes::Diff, 30, &Cancel::default()).unwrap(), "feat: add a file");
    let args = stored(&dir, "args");
    let args: Vec<&str> = args.lines().collect();
    let start = ["-p", "--output-format", "json", "--no-session-persistence", "--safe-mode", "--strict-mcp-config"];
    assert_eq!(args[..6], start);
    assert_eq!(args[6..11], ["--setting-sources", "", "--model", "sonnet", "--system-prompt"]);
    assert_eq!((args.len(), &args[12..]), (14, &["--tools", ""][..]));
    assert_eq!(stored(&dir, "input"), question(&request(&["+first", "+文"]), Changes::Diff));
    assert_eq!(stored(&dir, "names"), "");
}

#[test]
fn sends_the_list_of_files() {
    let dir = fake(ANSWER);
    run(&dir, Changes::Files, 30, &Cancel::default()).unwrap();
    assert!(stored(&dir, "args").ends_with("\n--tools\nRead\n"));
    assert_eq!(stored(&dir, "input"), question(&request(&["+first", "+文"]), Changes::Files));
    assert_eq!((stored(&dir, "names"), stored(&dir, "diffs")), ("1.diff\n2.diff\n".into(), "+first+文".into()));
}

#[test]
fn stops_at_the_limit() {
    let dir = slow();
    let start = Instant::now();
    let error = run(&dir, Changes::Files, 2, &Cancel::default()).unwrap_err();
    assert_eq!(error.output, "Claude Code did not answer in 2 seconds.");
    assert!(start.elapsed().as_secs() < 25);
}

#[test]
fn can_be_canceled() {
    let (dir, cancel) = (slow(), Cancel::default());
    let other = cancel.clone();
    let started = dir.path().join("started");
    let thread = std::thread::spawn(move || {
        while !started.exists() {
            std::thread::sleep(Duration::from_millis(50));
        }
        other.cancel();
    });
    assert_eq!(run(&dir, Changes::Diff, 60, &cancel).unwrap_err().output, CANCELED);
    thread.join().unwrap();
}

#[test]
fn shows_the_error_of_the_program() {
    let error = |end: &str| run(&fake(end), Changes::Diff, 30, &Cancel::default()).unwrap_err().output;
    assert_eq!(error("echo 'unknown option' >&2; exit 1"), "unknown option");
    // The text of a failed program is not a message.
    assert!(!error(r#"echo '{"is_error":false,"result":"feat: x"}'; exit 1"#).is_empty());
    assert_eq!(error(r#"echo '{"is_error":true,"result":"Please run /login"}'; exit 1"#), "Please run /login");
}

#[test]
fn finds_the_program() {
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let path = |folders: &[&Path]| std::env::join_paths(folders).unwrap();
    let both = path(&[Path::new(""), Path::new("relative"), one.path(), two.path()]);
    assert_eq!(find(&both), None);
    fs::create_dir(one.path().join("claude.exe")).unwrap();
    fs::write(two.path().join("claude.cmd"), "").unwrap();
    assert_eq!(find(&both), Some(two.path().join("claude.cmd")));
    fs::write(two.path().join("claude.exe"), "").unwrap();
    assert_eq!(find(&both), Some(two.path().join("claude.exe")));
}

#[test]
fn reads_the_message() {
    let answer = |result: &str| format!(r#"{{"is_error":false,"safety_stops":0,"result":{result}}}"#);
    for (result, expected) in [
        (r#""feat: add \u6587 \"x\"""#, "feat: add 文 \"x\""),
        (r#""`fix: a`""#, "fix: a"),
        (r#""\"fix: a\"""#, "fix: a"),
        (r#""\n\nfix: a  \n\nCo-Authored-By: x""#, "fix: a"),
        (r#""feat: quote \"a\"""#, "feat: quote \"a\""),
    ] {
        assert_eq!(message(answer(result).as_bytes()).as_deref(), Ok(expected));
    }
    let long = "文".repeat(121);
    assert!(message(answer(&format!("\"{long}\"")).as_bytes()).unwrap_err().contains(&long));
    assert!(message(answer(&format!("\"{}\"", "文".repeat(120))).as_bytes()).is_ok());
    for bad in [answer("\"\""), answer("null"), "not JSON".into(), String::new()] {
        assert!(!message(bad.as_bytes()).unwrap_err().is_empty());
    }
    assert_eq!(message(br#"{"is_error":true,"result":"No credit"}"#), Err("No credit".into()));
    assert!(message(br#"{"is_error":false,"safety_stops":1,"result":"fix: a"}"#).is_err());
    assert!(message(br#"{"is_error":false,"stop_reason":"refusal","result":"I cannot help."}"#).is_err());
    assert_eq!(message(br#"{"is_error":false,"result":"fix: a"}"#), Ok("fix: a".into()));
}

#[test]
fn a_shallow_clone_cannot_amend() {
    let origin = TestRepo::new();
    for name in ["a", "b"] {
        origin.write(name, "1\n");
        origin.commit_all(name);
    }
    let dir = tempfile::tempdir().unwrap();
    let url = format!("file:///{}", origin.git.root().display().to_string().replace('\\', "/"));
    origin.sh(&["clone", "-q", "--depth=1", &url, &dir.path().join("x").display().to_string()]);
    let Ok(git) = Git::open(&dir.path().join("x")) else { panic!() };
    // Without its parent, the last commit looks like one that adds all files.
    let error = collect(&git, &[], &HashMap::new(), true).err().unwrap();
    assert!(error.output.contains("git fetch --unshallow"), "{}", error.output);
}

#[test]
fn another_window_has_its_own_index() {
    let repo = TestRepo::new();
    repo.write("a", "1\n");
    repo.commit_all("base");
    repo.write("a", "2\n");
    fs::write(repo.git.git_path("lite-message-index.lock"), "").unwrap();
    assert_eq!(all(&repo, false).files, ["changed a"]);
}

#[test]
fn many_files_do_not_make_a_long_question() {
    let diff = "+x\n".repeat(20);
    let request = request(&vec![diff.as_str(); 10_000]);
    for way in [Changes::Diff, Changes::Files] {
        let text = question(&request, way);
        assert!(text.len() < LIMIT + 50 * 1024, "{way:?}: {}", text.len());
        assert!(text.contains("changed file500") && !text.contains("changed file501"));
        assert!(text.contains("[And 9500 more files.]"));
    }
}

#[test]
fn removes_the_files_of_an_old_run() {
    let dir = fake(ANSWER);
    OLD_FOLDER.set(true);
    run(&dir, Changes::Files, 30, &Cancel::default()).unwrap();
    assert_eq!(stored(&dir, "names"), "1.diff\n2.diff\n");
}
