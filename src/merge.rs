//! Solves the conflicts of a merge.

use crate::commit::{has_conflict_markers, mark_resolved};
use crate::diff::{self, Hunk, Mark, Side, parse_hunks};
use crate::git::{Git, GitError};
use crate::status::{Operation, operation};
use crate::text::{Encoding, decode_exact, encode};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{fs, thread};

/// The three versions of a file with conflicts, and the text of the result pane.
#[derive(Clone, Debug)]
pub struct Merge {
    /// The three index entries, and which one is yours. A saved result is valid only for the same ones.
    pub id: String,
    pub yours: String,
    pub theirs: String,
    pub result: String,
    pub encoding: Encoding,
}

pub enum Loaded {
    Merge(Merge),
    /// Explains why the app cannot show the panes for this file.
    Notice(String),
}

/// A conflict block. All values are line numbers of its marker lines, and the first line is 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub start: usize,
    pub base: usize,
    pub middle: usize,
    pub end: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Take {
    Yours,
    Theirs,
    Both,
}

const NO_SUBMODULE: &str =
    "One side deleted this submodule, or has a file in its place. Solve the conflict in a terminal.";

/// The marker lines of a block. `size` is the number of marker characters, normally 7.
fn markers(size: usize) -> [String; 4] {
    [("<", " yours"), ("|", " base"), ("=", ""), (">", " theirs")].map(|(mark, label)| mark.repeat(size) + label)
}

/// Returns the index entries of a file with conflicts.
fn entries(git: &Git, path: &str) -> Result<String, GitError> {
    git.text(&["ls-files", "-u", "-z", "--", path])
}

/// Returns the stages of your version and of their version. A rebase starts at the other branch and puts your commits on
/// it, so Git swaps the two.
fn stages(git: &Git) -> (usize, usize) {
    if git.git_path("rebase-merge").exists() { (3, 2) } else { (2, 3) }
}

/// Tells if the entries have a stage. Stage 1 is the base.
fn has_stage(entries: &str, stage: usize) -> bool {
    entries.split('\0').any(|entry| entry.split(['\t', ' ']).nth(2) == Some(&stage.to_string()))
}

fn has_submodule(entries: &str) -> bool {
    entries.split('\0').any(|entry| entry.starts_with("160000"))
}

/// Tells if the conflict is about the commit of a submodule.
pub fn is_submodule(git: &Git, path: &str) -> bool {
    entries(git, path).is_ok_and(|entries| has_submodule(&entries))
}

/// Returns the commits of the submodule on your side and on their side.
fn submodule_sides(git: &Git, entries: &str) -> Option<[String; 2]> {
    let (yours, theirs) = stages(git);
    let commit = |stage: usize| {
        let mut entries = entries.split('\0').filter_map(|entry| entry.strip_prefix("160000 "));
        entries.find_map(|entry| entry.split('\t').next()?.strip_suffix(&format!(" {stage}")).map(String::from))
    };
    Some([commit(yours)?, commit(theirs)?])
}

fn has_commit(git: &Git, commit: &str) -> bool {
    git.run(&["cat-file", "-e", &format!("{commit}^{{commit}}")]).is_ok()
}

/// Opens the submodule. In an empty folder, Git finds the outer repository, so this returns nothing there.
fn open_submodule(git: &Git, path: &str) -> Result<Option<Git>, GitError> {
    let folder = git.root().join(path);
    if !folder.join(".git").exists() {
        return Ok(None);
    }
    let output = "Git cannot open this submodule.".into();
    Git::open(&folder).map(Some).map_err(|_| GitError { command: format!("open {path}"), output })
}

fn submodule_notice(git: &Git, path: &str, sides: &[String; 2]) -> Result<String, GitError> {
    let there = open_submodule(git, path)?;
    let [yours, theirs] = sides.each_ref().map(|commit| {
        let short = &commit[..7];
        match &there {
            None => short.to_string(),
            Some(there) => there
                .text(&["log", "-1", "--no-show-signature", "--format=%s", commit])
                .map_or(format!("{short} (not on this computer)"), |subject| format!("{short} {subject}")),
        }
    });
    let merge = match there {
        None => "",
        Some(_) => "\n\nTo merge the two commits, do it in the submodule folder. Then select \"Mark as Resolved\".",
    };
    Ok(format!("This is a submodule. Select the commit that it must use.\n\nYours: {yours}\nTheirs: {theirs}{merge}"))
}

/// Switches the submodule to one of the two commits, and puts this commit into the index. Nobody loses work there.
fn accept_submodule(git: &Git, path: &str, sides: &[String; 2], take: Take) -> Result<(), GitError> {
    let error = |text: &str| Err(GitError { command: format!("accept {path}"), output: format!("{path}\n\n{text}") });
    let commit = &sides[(take == Take::Theirs) as usize];
    let there = open_submodule(git, path)?;
    let head = |there: &Git| there.text(&["rev-parse", "--verify", "--quiet", "HEAD"]).unwrap_or_default();
    if let Some(there) = there.filter(|there| head(there) != *commit) {
        if !has_commit(&there, commit) {
            return error("The selected commit is not on this computer. Open the submodule, and fetch there first.");
        }
        if operation(&there) != Operation::None {
            return error("A merge, a rebase, or another operation is not complete in this submodule.");
        }
        // The settings of the user can hide new files.
        let status = ["status", "--porcelain", "--untracked-files=normal", "--ignore-submodules=all"];
        if !there.run(&status)?.is_empty() {
            return error("This submodule has changes that are not in a commit. Commit or stash them there first.");
        }
        if there.has_commits() {
            let sides = sides.iter().filter(|side| has_commit(&there, side)).map(String::as_str);
            let mut args = vec!["rev-list", "--count", "HEAD", "--not", "--branches", "--tags", "--remotes"];
            args.extend(sides);
            if there.text(&args)? != "0" {
                return error("This submodule has a commit that is in no branch. Create a branch there first.");
            }
        }
        let args =
            ["-C", path, "checkout", "--quiet", "--no-overwrite-ignore", "--no-recurse-submodules", "--detach", commit];
        // A hook can fail after the switch.
        if let Err(failed) = git.run(&args)
            && head(&there) != *commit
        {
            return Err(failed);
        }
    }
    // For a submodule, `git checkout --theirs` does nothing, and reports no error.
    git.run(&["update-index", "--cacheinfo", &format!("160000,{commit},{path}")]).map(drop)
}

pub fn load(git: &Git, path: &str) -> Result<Loaded, GitError> {
    let entries = entries(git, path)?;
    let notice = |text: &str| Ok(Loaded::Notice(text.into()));
    if has_submodule(&entries) {
        return notice(&match submodule_sides(git, &entries) {
            Some(sides) => submodule_notice(git, path, &sides)?,
            None => NO_SUBMODULE.into(),
        });
    }
    let (yours_stage, theirs_stage) = stages(git);
    match (has_stage(&entries, yours_stage), has_stage(&entries, theirs_stage)) {
        (true, true) => {}
        // Without a base, no side deleted the file. The branches gave it different names.
        (false, true) if !has_stage(&entries, 1) => {
            return notice(
                "Only the other branch uses this file name. Accept Theirs keeps the file, and Accept Yours removes it.",
            );
        }
        (true, false) if !has_stage(&entries, 1) => {
            return notice(
                "Only your branch uses this file name. Accept Yours keeps the file, and Accept Theirs removes it.",
            );
        }
        (false, true) => {
            return notice("Your branch deleted this file, and the other branch changed it. Accept one side.");
        }
        (true, false) => {
            return notice("The other branch deleted this file, and your branch changed it. Accept one side.");
        }
        (false, false) => return notice("Both branches deleted or renamed this file. Accept one side."),
    }
    if entries.split('\0').any(|entry| !entry.is_empty() && !entry.starts_with("100")) {
        return notice("This is not a normal file. Accept one side, or solve the conflict in a terminal.");
    }

    // This gives the content as Git writes it to disk, such as with other line ends.
    let read = |stage: usize| match has_stage(&entries, stage) {
        true => git.run(&["cat-file", "--filters", &format!(":{stage}:{path}")]),
        false => Ok(vec![]),
    };
    let (base, yours, theirs) = thread::scope(|scope| {
        let (base, yours) = (scope.spawn(|| read(1)), scope.spawn(|| read(yours_stage)));
        let theirs = read(theirs_stage);
        (base.join().unwrap(), yours.join().unwrap(), theirs)
    });
    let versions = (decode_exact(&base?), decode_exact(&yours?), decode_exact(&theirs?));
    let inexact =
        "The app cannot keep the content of this file exactly. Accept one side, or edit it in another program.";
    let (Some(base), Some(yours), Some(theirs)) = versions else { return notice(inexact) };
    // A text with only ASCII characters is the same in UTF-8 and in each code page.
    let encodings: Vec<Encoding> = [&yours, &theirs]
        .into_iter()
        .filter(|(text, encoding)| *encoding != Encoding::Utf8 || !text.is_ascii())
        .map(|(_, encoding)| *encoding)
        .collect();
    let encoding = encodings.first().copied().unwrap_or(Encoding::Utf8);
    if encodings.iter().any(|other| *other != encoding) {
        return notice(inexact);
    }

    let texts = [&*yours.0, &*base.0, &*theirs.0];
    // The editor starts a new line after a single CR, but Git does not. The line numbers would differ.
    if texts.iter().any(|text| text.replace("\r\n", "").contains('\r')) {
        return notice("This file has unusual line ends. Accept one side, or edit it in another program.");
    }
    // A heading in a text file can look like the marker in the middle. Then all markers must be longer.
    let is_free = |size: &usize| !texts.iter().any(|text| text.lines().any(|line| line == "=".repeat(*size)));
    let size = format!("--marker-size={}", (7..).find(is_free).unwrap());
    let result = with_files(git, &texts, |files| {
        let labels = ["-L", "yours", "-L", "base", "-L", "theirs"];
        // The exit code is the number of conflicts.
        git.run_codes(&[&["merge-file", "-p", "--diff3", &size], &labels[..], files].concat(), 0..=127)
    })?;
    let result = String::from_utf8_lossy(&result).into_owned();
    let id = format!("{yours_stage}{entries}");
    Ok(Loaded::Merge(Merge { id, yours: yours.0, theirs: theirs.0, result, encoding }))
}

/// Writes texts to temporary files, because Git compares only files.
fn with_files<T>(git: &Git, texts: &[&str], job: impl FnOnce(&[&str]) -> Result<T, GitError>) -> Result<T, GitError> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let name = format!("lite-merge-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
    let folder = git.git_path(&name);
    let files: Vec<String> = (0..texts.len()).map(|i| folder.join(i.to_string()).to_string_lossy().into()).collect();
    let written = fs::create_dir(&folder)
        .and_then(|()| files.iter().zip(texts).try_for_each(|(file, text)| fs::write(file, text)))
        .map_err(|error| GitError { command: format!("write {name}"), output: error.to_string() });
    let result = written.and_then(|()| job(&files.iter().map(String::as_str).collect::<Vec<_>>()));
    let _ = fs::remove_dir_all(&folder);
    result
}

/// Finds the conflict blocks that `load` made, and that are still complete.
pub fn blocks(text: &str) -> Vec<Block> {
    let (mut blocks, mut found, mut expected) = (vec![], vec![], markers(7));
    for (i, line) in text.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let size = line.bytes().take_while(|byte| *byte == b'<').count();
        if size >= 7 && line[size..] == *" yours" {
            found = vec![i];
            expected = markers(size);
        } else if !found.is_empty() && line == expected[found.len()] {
            found.push(i);
        }
        if let [start, base, middle, end] = found[..] {
            blocks.push(Block { start, base, middle, end });
            found.clear();
        }
    }
    blocks
}

impl Block {
    /// The lines that have a button, and what each button takes.
    pub fn buttons(&self) -> [(usize, Take); 3] {
        [(self.start, Take::Yours), (self.middle, Take::Both), (self.end, Take::Theirs)]
    }
}

/// Finds the block and the button on a line.
pub fn button_at(text: &str, line: usize) -> Option<(Block, Take)> {
    blocks(text).into_iter().find_map(|block| {
        let (_, take) = block.buttons().into_iter().find(|button| button.0 == line)?;
        Some((block, take))
    })
}

/// Returns the byte range to replace in `text`, and the new text for it.
pub fn take(merge: &Merge, text: &str, block: &Block, take: Take) -> (Range<usize>, String) {
    // The position of the start of each line, and the end of the text.
    let starts: Vec<usize> =
        [0].into_iter().chain(text.match_indices('\n').map(|(i, _)| i + 1)).chain([text.len()]).collect();
    let yours = &text[starts[block.start + 1]..starts[block.base]];
    let theirs = &text[starts[block.middle + 1]..starts[block.end]];
    let range = starts[block.start]..starts[block.end + 1];
    let mut new = match take {
        Take::Yours => yours.to_string(),
        Take::Theirs => theirs.to_string(),
        Take::Both => [yours, theirs].concat(),
    };
    // Git adds a line end before a marker, also if the version has none at its end.
    let last = if take == Take::Yours || theirs.is_empty() { &merge.yours } else { &merge.theirs };
    if range.end == text.len() && !last.ends_with('\n') {
        new.truncate(new.trim_end_matches(['\r', '\n']).len());
    }
    (range, new)
}

/// Lines up the three panes, and colors them.
pub fn sides(git: &Git, yours: &str, result: &str, theirs: &str) -> Result<[Side; 3], GitError> {
    let mut sides = with_files(git, &[yours, result, theirs], |files| {
        let compare = |old: &str| {
            let options = ["diff", "--no-index", "-U0", "--text", "--no-color", "--no-ext-diff", "--no-textconv"];
            git.run_codes(&[&options[..], &[old, files[1]]].concat(), 0..=1).map(|diff| parse_hunks(&diff))
        };
        thread::scope(|scope| {
            let yours = scope.spawn(|| compare(files[0]));
            let theirs = compare(files[2]);
            Ok(align(&yours.join().unwrap()?, &theirs?))
        })
    })?;
    let mut marks: BTreeMap<usize, Mark> = sides[1].marks.drain(..).collect();
    marks.extend(blocks(result).iter().flat_map(|block| block.start..=block.end).map(|line| (line, Mark::Conflict)));
    sides[1].marks = marks.into_iter().collect();
    Ok(sides)
}

/// Computes the gaps of the panes from the changes of each side to the result.
fn align(yours: &[Hunk], theirs: &[Hunk]) -> [Side; 3] {
    // The number of lines up to the end of a range. For an empty range, Git gives the line before it.
    let end = |start: usize, lines: usize| if lines == 0 { start } else { start - 1 + lines };
    let old_end = |hunk: &Hunk| end(hunk.old_start, hunk.old_lines);
    let new_end = |hunk: &Hunk| end(hunk.new_start, hunk.new_lines);
    let extra = |hunks: &[Hunk], line: usize| {
        let hunk = hunks.iter().find(|hunk| new_end(hunk) == line);
        hunk.map_or(0, |hunk| hunk.old_lines as isize - hunk.new_lines as isize)
    };
    let mut gaps: [BTreeMap<usize, usize>; 3] = Default::default();
    // The editor cannot show a gap above line 1, so that gap goes below it.
    let mut add = |pane: usize, line: usize, size: isize| {
        if size > 0 {
            *gaps[pane].entry(line.max(1)).or_default() += size as usize;
        }
    };
    let ends: BTreeSet<usize> = yours.iter().chain(theirs).map(new_end).collect();
    for line in ends {
        let gap = extra(yours, line).max(extra(theirs, line)).max(0);
        add(1, line, gap);
        for (pane, hunks) in [(0, yours), (2, theirs)] {
            // Find the same place in this side. Inside a change, it is the end of the change.
            let place = match hunks.iter().rfind(|hunk| new_end(hunk) - hunk.new_lines < line || new_end(hunk) == line)
            {
                Some(hunk) => old_end(hunk) + line.saturating_sub(new_end(hunk)),
                None => line,
            };
            add(pane, place, gap - extra(hunks, line));
        }
    }
    let ((yours, first), (theirs, second)) = (diff::sides(yours), diff::sides(theirs));
    let marks = [yours.marks, [first.marks, second.marks].concat(), theirs.marks];
    let mut gaps = gaps.into_iter();
    marks.map(|marks| Side { marks, gaps: gaps.next().unwrap().into_iter().collect(), words: vec![] })
}

/// Tells if the file on disk is not the one that the merge wrote. If Git does not know it, this returns true.
pub fn edited_outside(git: &Git, path: &str) -> bool {
    git.run(&["diff", "--quiet", "AUTO_MERGE", "--", path]).is_err()
}

/// Tells if one side already has conflict markers. Git writes them there if both branches renamed the file.
pub fn side_has_markers(git: &Git, path: &str, take: Take) -> bool {
    let (yours, theirs) = stages(git);
    let stage = if take == Take::Yours { yours } else { theirs };
    git.run(&["cat-file", "blob", &format!(":{stage}:{path}")]).is_ok_and(|content| has_conflict_markers(&content))
}

/// Replaces the file with your version or their version, and marks it as resolved.
pub fn accept(git: &Git, path: &str, take: Take) -> Result<(), GitError> {
    let (yours, theirs) = stages(git);
    let stage = match take {
        Take::Yours => yours,
        Take::Theirs => theirs,
        Take::Both => unreachable!("A file has only two sides"),
    };
    let option = if stage == 2 { "--ours" } else { "--theirs" };
    let entries = entries(git, path)?;
    let error = |output: &str| Err(GitError { command: format!("accept {path}"), output: output.into() });
    if entries.is_empty() {
        // Without this, a second click removes the file, because a solved file has no stages.
        return error("This file has no conflict anymore.");
    }
    if has_submodule(&entries) {
        return match submodule_sides(git, &entries) {
            Some(sides) => accept_submodule(git, path, &sides, take),
            None => error(NO_SUBMODULE),
        };
    }
    if !has_stage(&entries, stage) {
        return git.run_paths(&["rm", "--quiet", "--force"], &[path]).map(drop);
    }
    git.run_paths(&["checkout", "--quiet", option], &[path])?;
    mark_resolved(git, path)
}

/// Writes the result to disk, and marks the file as resolved.
pub fn apply(git: &Git, path: &str, text: &str, encoding: Encoding) -> Result<(), GitError> {
    let error = |output: String| GitError { command: format!("write {path}"), output };
    let bytes = encode(text, encoding)
        .ok_or_else(|| error("The encoding of this file cannot store all characters of the result.".into()))?;
    fs::write(git.root().join(path), bytes).map_err(|e| error(e.to_string()))?;
    mark_resolved(git, path)
}
