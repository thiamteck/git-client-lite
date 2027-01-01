use crate::common::TestRepo;
use git_client_lite::edit::{Base, Saved, open, save};
use git_client_lite::text::{Encoding, encode};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// A repository with the file `a.txt`, and the path of this file.
fn with_file(bytes: &[u8]) -> (TestRepo, PathBuf) {
    let repo = TestRepo::new();
    let file = repo.git.root().join("a.txt");
    fs::write(&file, bytes).unwrap();
    (repo, file)
}

fn done(repo: &TestRepo, base: &Base, text: &str, replace: bool) -> Base {
    match save(&repo.git, "a.txt", base, text, replace).unwrap() {
        Saved::Done(base) => base,
        _ => panic!("not saved"),
    }
}

#[test]
fn keeps_the_encoding_and_all_line_ends() {
    // GBK in the system code page of this computer, or any other one.
    let encodings = [Encoding::Utf8, Encoding::Utf8Bom, Encoding::Utf16Le, Encoding::Utf16Be, Encoding::CodePage];
    for encoding in encodings {
        let word = if encoding == Encoding::CodePage { code_page_word() } else { "文".into() };
        let (old, new) = (format!("{word}\r\ntwo\nthree\r\nend"), format!("{word}\r\n2\nthree\r\nend"));
        let (repo, file) = with_file(&encode(&old, encoding).unwrap());
        let (text, base) = open(&repo.git, "a.txt").unwrap();
        assert_eq!(text, old);
        let base = done(&repo, &base, &new, false);
        assert_eq!(fs::read(&file).unwrap(), encode(&new, encoding).unwrap(), "{encoding:?}");
        // The next save starts from the new bytes.
        done(&repo, &base, &old, false);
        assert_eq!(fs::read(&file).unwrap(), encode(&old, encoding).unwrap(), "{encoding:?}");
    }
}

/// A word whose bytes in the system code page are not UTF-8.
fn code_page_word() -> String {
    let words = ["中文", "é", "я", "あ"];
    let fits = |word: &&str| encode(word, Encoding::CodePage).is_some_and(|b| std::str::from_utf8(&b).is_err());
    words.into_iter().find(fits).expect("a word for the system code page").into()
}

#[test]
fn writes_nothing_without_a_change() {
    let (repo, file) = with_file(b"one\n");
    let (text, base) = open(&repo.git, "a.txt").unwrap();
    let old = SystemTime::now() - Duration::from_secs(3600);
    fs::File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
    let time = || fs::metadata(&file).unwrap().modified().unwrap();
    let before = time();
    done(&repo, &base, &text, false);
    assert_eq!(time(), before);
}

#[test]
fn keeps_a_change_of_another_program() {
    let (repo, file) = with_file(b"one\n");
    let (_, base) = open(&repo.git, "a.txt").unwrap();
    fs::write(&file, "other\n").unwrap();
    assert!(matches!(save(&repo.git, "a.txt", &base, "mine\n", false), Ok(Saved::Changed)));
    assert_eq!(repo.read("a.txt"), "other\n");
    done(&repo, &base, "mine\n", true);
    assert_eq!(repo.read("a.txt"), "mine\n");
}

#[test]
fn does_not_create_a_deleted_file() {
    let (repo, file) = with_file(b"one\n");
    let (_, base) = open(&repo.git, "a.txt").unwrap();
    fs::remove_file(&file).unwrap();
    for replace in [false, true] {
        assert!(matches!(save(&repo.git, "a.txt", &base, "mine\n", replace), Ok(Saved::Gone)));
        assert!(!file.exists());
    }
}

#[test]
fn never_writes_over_conflicts() {
    let repo = TestRepo::conflict();
    let path = repo.sh(&["diff", "--name-only", "--diff-filter=U"]);
    let markers = repo.read(&path);
    let (_, base) = open(&repo.git, &path).unwrap();
    for replace in [false, true] {
        assert!(matches!(save(&repo.git, &path, &base, "mine\n", replace), Ok(Saved::Conflicts)));
        assert_eq!(repo.read(&path), markers);
    }
}

#[test]
fn an_error_keeps_the_file() {
    let bytes = encode(&code_page_word(), Encoding::CodePage).unwrap();
    let (repo, file) = with_file(&bytes);
    let (text, base) = open(&repo.git, "a.txt").unwrap();
    let error = save(&repo.git, "a.txt", &base, &format!("{text}🦀"), false).err().unwrap();
    assert!(error.output.contains("encoding"), "{error}");
    let read_only = |on| {
        let mut rights = fs::metadata(&file).unwrap().permissions();
        rights.set_readonly(on);
        fs::set_permissions(&file, rights).unwrap();
    };
    read_only(true);
    assert!(save(&repo.git, "a.txt", &base, "mine\n", false).is_err());
    assert_eq!(fs::read(&file).unwrap(), bytes);
    // Windows does not delete a read-only file.
    read_only(false);
}

#[test]
fn does_not_open_what_it_cannot_write_back() {
    // A zero byte, and half of a UTF-16 character.
    for bytes in [&b"a\0b"[..], b"\xFF\xFEa\0\0"] {
        let (repo, _) = with_file(bytes);
        assert!(open(&repo.git, "a.txt").is_none());
    }
    let (repo, file) = with_file(b"one\n");
    assert!(open(&repo.git, "missing.txt").is_none());
    let (_, base) = open(&repo.git, "a.txt").unwrap();
    // Windows allows links only with developer mode or administrator rights.
    if std::os::windows::fs::symlink_file(&file, repo.git.root().join("link.txt")).is_ok() {
        assert!(open(&repo.git, "link.txt").is_none());
        assert!(matches!(save(&repo.git, "link.txt", &base, "mine\n", true), Ok(Saved::Gone)));
        assert_eq!(repo.read("a.txt"), "one\n");
    }
}
