use crate::common::TestRepo;
use git_client_lite::commit::commit;
use git_client_lite::console::{MAX_OUTPUT, text};
use git_client_lite::git::{Git, Record};
use git_client_lite::remotes::hide_passwords;
use git_client_lite::status;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Returns a `Git` that records, and its records.
fn recorded(repo: &TestRepo) -> (Git, Arc<Mutex<Vec<Record>>>) {
    let records = Arc::new(Mutex::new(vec![]));
    let list = records.clone();
    (repo.git.recorded(Arc::new(move |record| list.lock().unwrap().push(record))), records)
}

fn record(args: &[&str], input: &str, output: &str) -> Record {
    Record {
        args: args.iter().map(|arg| arg.to_string()).collect(),
        input: input.into(),
        output: output.into(),
        ok: true,
    }
}

#[test]
fn records_the_commands_of_a_commit() {
    let repo = TestRepo::new();
    repo.write("a.txt", "one\n");
    repo.commit_all("one");
    repo.write("a.txt", "two\n");
    let entries = status::load(&repo.git).unwrap().entries;
    let (git, records) = recorded(&repo);
    commit(&git, &entries, &HashMap::new(), "My change", &Default::default()).unwrap();
    let all: Vec<String> = records.lock().unwrap().iter().map(text).collect();
    let all = all.join("\n");
    assert!(all.contains("git commit --quiet --only -m \"My change\" --pathspec-from-file=-"), "{all}");
    assert!(all.contains("\n  a.txt") && !all.contains("i18n"), "{all}");
}

#[test]
fn records_a_refused_command() {
    let repo = TestRepo::new();
    let (git, records) = recorded(&repo);
    git.run(&["switch", "nope"]).unwrap_err();
    let records = records.lock().unwrap();
    assert!(!records[0].ok && records[0].output.contains("nope"), "{records:?}");
}

#[test]
fn shows_the_input_in_a_short_form() {
    let names: Vec<String> = (1..=13).map(|i| format!("f{i}")).collect();
    let paths = text(&record(&["add", "--pathspec-from-file=-", "--pathspec-file-nul"], &names.join("\0"), ""));
    assert!(paths.ends_with("\n  f9\n  f10\n  and 3 more"), "{paths}");
    let patch = text(&record(&["apply", "--cached", "-"], "--- a/f\n+secret line\n", ""));
    assert_eq!(patch, "git apply --cached -\n  (patch)");
    assert_eq!(
        text(&record(&["log", "a b", "", "say \"x\""], "", "out\n")),
        "git log \"a b\" \"\" \"say \\\"x\\\"\"\nout"
    );
}

#[test]
fn cuts_a_long_output() {
    let shown = text(&record(&["log"], "", &"文".repeat(MAX_OUTPUT + 9)));
    assert_eq!(shown.chars().filter(|c| *c == '文').count(), MAX_OUTPUT);
    assert!(shown.ends_with("\n..."));
}

#[test]
fn shows_no_data_of_a_binary_output() {
    let repo = TestRepo::new();
    repo.write("a", "a");
    repo.commit_all("one");
    let (git, records) = recorded(&repo);
    git.run(&["ls-tree", "-z", "HEAD"]).unwrap();
    assert!(!text(&records.lock().unwrap()[0]).contains('\0'));
}

#[test]
fn hides_each_password() {
    let cases = [
        ("https://ann:secret@host/x", "https://ann:***@host/x"),
        ("a 'https://ann:secret@host/x' b", "a 'https://ann:***@host/x' b"),
        ("url=\"https://ann:se'cret@host\"", "url=\"https://ann:***@host\""),
        ("https://a:secret@h/x https://b:secret@h/y", "https://a:***@h/x https://b:***@h/y"),
        ("https://h/x,https://b:secret@h/y", "https://h/x,https://b:***@h/y"),
        ("https://ghp_token@host/x", "https://***@host/x"),
        ("ssh://git@host/x and https://h/a@b", "ssh://git@host/x and https://h/a@b"),
        ("https://host:8080/x and ann@host:x", "https://host:8080/x and ann@host:x"),
    ];
    for (text, hidden) in cases {
        assert_eq!(hide_passwords(text), hidden);
    }
    let long = record(&["fetch"], "", &format!("{}https://ann:secret@host/x", " ".repeat(MAX_OUTPUT - 16)));
    assert!(!text(&long).contains("sec"));
    let record = record(&["fetch", "https://ann:secret@host/x"], "", "fatal: https://ann:secret@host/x: no");
    assert!(!text(&record).contains("secret"));
}
