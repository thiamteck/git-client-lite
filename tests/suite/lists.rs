use crate::common::TestRepo;
use git_client_lite::diff::{Block, based_blocks};
use git_client_lite::lists::{DEFAULT, Lists};
use git_client_lite::status::{Entry, Kind};

/// Simple random numbers, the same in each run.
struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % end
    }
}

/// A change: the line above it, the number of old lines, the new text, and its list.
struct Change {
    above: usize,
    old: usize,
    text: String,
    list: &'static str,
}

fn apply<'a>(lines: usize, changes: impl Iterator<Item = &'a Change>) -> String {
    let mut text = String::new();
    let mut next = 0;
    for change in changes {
        (next..change.above).for_each(|line| text += &format!("line {line}\n"));
        text += &change.text;
        next = change.above + change.old;
    }
    (next..lines).for_each(|line| text += &format!("line {line}\n"));
    text
}

fn blocks(repo: &TestRepo, file: usize) -> (String, Vec<Block>) {
    based_blocks(&repo.git, &Entry { path: format!("f{file}"), kind: Kind::Modified, on_disk: true }).unwrap()
}

#[test]
fn a_block_stays_in_its_list() {
    const FILES: usize = 100;
    let (repo, mut random, mut files) = (TestRepo::new(), Random(7), vec![]);
    for file in 0..FILES {
        let mut above = 0;
        let changes: Vec<Change> = (0..3 + random.below(10))
            .map(|i| {
                above += 6 + random.below(4);
                let (old, new) = [(0, 1), (1, 0), (1, 1), (2, 1), (0, 3)][random.below(5)];
                // Many blocks have the same text.
                let text = ["same\n", "other\n"][random.below(2)].repeat(new);
                let list = if i == 0 || i > 1 && random.below(2) == 0 { DEFAULT } else { "Fix" };
                Change { above, old, text, list }
            })
            .collect();
        repo.write(&format!("f{file}"), &apply(above + 6, [].into_iter()));
        files.push((above + 6, changes));
    }
    repo.commit_all("base");
    let write = |list: Option<&str>| {
        for (file, (lines, changes)) in files.iter().enumerate() {
            let chosen = changes.iter().filter(|change| list.is_none_or(|list| change.list == list));
            repo.write(&format!("f{file}"), &apply(*lines, chosen));
        }
    };
    // Checks all files. `check` gets the lists, the changes, and the blocks of a file.
    let each = |check: &(dyn Fn(usize, &[Change]) + Sync)| {
        std::thread::scope(|scope| {
            for part in 0..10 {
                let files = &files;
                scope.spawn(move || (part..FILES).step_by(10).for_each(|file| check(file, &files[file].1)));
            }
        });
    };
    let lists: Vec<std::sync::Mutex<Lists>> = (0..FILES).map(|_| Lists::default().into()).collect();

    write(None);
    each(&|file, changes| {
        let (base, blocks) = blocks(&repo, file);
        assert_eq!(blocks.len(), changes.len());
        let moved: Vec<usize> = (0..blocks.len()).filter(|i| changes[*i].list == "Fix").collect();
        let mut lists = lists[file].lock().unwrap();
        lists.add("Fix");
        lists.move_blocks(&format!("f{file}"), &base, &blocks, &moved, "Fix");
        lists.activate("Fix");
    });

    // New lines between the blocks go to the active list. All other blocks stay.
    for (file, (lines, changes)) in files.iter().enumerate() {
        let text = apply(*lines, changes.iter());
        let mut number = 0;
        let more = text.split_inclusive('\n').map(|line| {
            number += 1;
            // Above the first block, and in each gap. A gap has at least four lines.
            let middle = changes.iter().any(|change| line == format!("line {}\n", change.above + change.old + 1));
            if number == 2 || middle { format!("{line}new {number}\n") } else { line.into() }
        });
        repo.write(&format!("f{file}"), &more.collect::<String>());
    }
    each(&|file, changes| {
        let (base, blocks) = blocks(&repo, file);
        let mut lists = lists[file].lock().unwrap();
        assert!(lists.update_blocks(&format!("f{file}"), &base, &blocks).is_empty());
        let found = lists.block_lists(&format!("f{file}"), &blocks);
        let is_new = |block: &Block| String::from_utf8_lossy(&block.lines).contains("+new ");
        let (new, old): (Vec<_>, Vec<_>) = blocks.iter().zip(found).partition(|(block, _)| is_new(block));
        assert!(!new.is_empty() && new.iter().all(|(_, list)| *list == "Fix"));
        let old: Vec<_> = old.iter().map(|(_, list)| *list).collect();
        assert_eq!(old, changes.iter().map(|change| change.list).collect::<Vec<_>>(), "file {file}");
    });

    // The new lines are gone again, and a commit takes the blocks of one list.
    write(None);
    each(&|file, _| {
        let (base, blocks) = blocks(&repo, file);
        lists[file].lock().unwrap().update_blocks(&format!("f{file}"), &base, &blocks);
    });
    write(Some("Fix"));
    repo.commit_all("fix");
    write(None);
    each(&|file, changes| {
        let (base, blocks) = blocks(&repo, file);
        let mut lists = lists[file].lock().unwrap();
        let path = format!("f{file}");
        assert_eq!(blocks.len(), changes.iter().filter(|change| change.list == DEFAULT).count());
        lists.update_blocks(&path, &base, &blocks);
        // All blocks that are left are in one list, so the file is complete in it.
        assert_eq!((lists.is_split(&path), lists.lists_of(&path)), (false, vec![DEFAULT]), "file {file}");
    });
}
