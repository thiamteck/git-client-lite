//! Changelists: named groups of changed files. A file can also have its blocks in different lists.

use crate::diff::Block;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The name of the first list. The user can change it.
pub const DEFAULT: &str = "Changes";
/// The names of the other groups in the "Commit" tab.
pub const CONFLICTS: &str = "Conflicts";
pub const UNVERSIONED: &str = "Unversioned Files";

/// What the app remembers about a block. A range has the number of lines above the block, and at its end.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub old: (usize, usize),
    pub new: (usize, usize),
    pub hash: u64,
    pub list: usize,
}

impl Spot {
    fn new(block: &Block, list: usize) -> Spot {
        Spot { old: block.hunk.old_range(), new: block.hunk.new_range(), hash: hash(&block.lines), list }
    }
}

/// A file with blocks in more than one list. `base` is the ID of the committed file.
#[derive(Clone, Debug, PartialEq)]
pub struct Split {
    pub base: String,
    pub spots: Vec<Spot>,
}

/// Where a block belongs after a change of the file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    List(usize),
    /// Blocks of several lists became this block.
    Joined,
    New,
}

/// FNV-1a. The hash of the standard library can change with a new version of Rust.
pub fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ *byte as u64).wrapping_mul(0x100_0000_01b3))
}

/// Finds the list of each block of a file that changed on disk, or that has a new commit.
pub fn place(before: &Split, base: &str, now: &[Block]) -> Vec<Place> {
    let now: Vec<Spot> = now.iter().map(|block| Spot::new(block, 0)).collect();
    let mut places = vec![Place::New; now.len()];
    let mut free: Vec<bool> = vec![true; before.spots.len()];
    let mut open: Vec<bool> = vec![true; now.len()];
    let same_base = before.base == base;

    // The same text at the same line. An edit does not move the committed lines, and a commit does not move the lines
    // on the disk, so start with the number that did not move.
    for old_lines in [same_base, !same_base] {
        let line = |spot: &Spot| (spot.hash, if old_lines { spot.old.0 } else { spot.new.0 });
        let mut at: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, spot) in before.spots.iter().enumerate().filter(|(i, _)| free[*i]) {
            at.entry(line(spot)).or_default().push(i);
        }
        for (i, spot) in now.iter().enumerate().filter(|(i, _)| open[*i]).collect::<Vec<_>>() {
            if let Some(&[found]) = at.get(&line(spot)).map(Vec::as_slice).filter(|found| free[found[0]]) {
                places[i] = Place::List(before.spots[found].list);
                (free[found], open[i]) = (false, false);
            }
        }
    }

    // The same text at other lines. Only with the same number of equal blocks does their order tell which one it is.
    let by_text = |spots: &[Spot], left: &[bool]| {
        let mut found: HashMap<u64, Vec<usize>> = HashMap::new();
        for (i, spot) in spots.iter().enumerate().filter(|(i, _)| left[*i]) {
            found.entry(spot.hash).or_default().push(i);
        }
        found
    };
    let old = by_text(&before.spots, &free);
    for (text, now) in by_text(&now, &open) {
        if let Some(old) = old.get(&text).filter(|old| old.len() == now.len()) {
            for (old, now) in old.iter().zip(now) {
                places[now] = Place::List(before.spots[*old].list);
                (free[*old], open[now]) = (false, false);
            }
        }
    }

    // Another text in the place of earlier blocks. After a commit, each block is a part of an earlier one, because the
    // file on the disk is the same. If both files changed, the lines tell nothing.
    let has = |old: &Spot, now: &Spot| old.new.0 <= now.new.0 && now.new.1 <= old.new.1;
    let same_disk = !same_base && now.iter().all(|now| before.spots.iter().any(|old| has(old, now)));
    for (i, now) in now.iter().enumerate().filter(|(i, _)| (same_base || same_disk) && open[*i]) {
        let old = before.spots.iter().enumerate().filter(|(i, _)| free[*i]).map(|(_, spot)| spot);
        let touches = |old: &&Spot| match same_base {
            true => old.old.0 <= now.old.1 && old.old.1 >= now.old.0,
            false => has(old, now),
        };
        let lists: HashSet<usize> = old.filter(touches).map(|old| old.list).collect();
        places[i] = match lists.len() {
            0 => Place::New,
            1 => Place::List(lists.into_iter().next().unwrap_or(0)),
            _ => Place::Joined,
        };
    }
    places
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lists {
    /// The first one is the default list.
    names: Vec<String>,
    active: usize,
    files: BTreeMap<String, usize>,
    splits: BTreeMap<String, Split>,
}

impl Default for Lists {
    fn default() -> Self {
        Lists { names: vec![DEFAULT.into()], active: 0, files: BTreeMap::new(), splits: BTreeMap::new() }
    }
}

impl Lists {
    /// Tells if the user has no other list than the default one.
    pub fn is_single(&self) -> bool {
        self.names.len() == 1
    }

    /// Returns the active list, and then the others by name.
    pub fn names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.names.iter().map(String::as_str).collect();
        let active = names.remove(self.active);
        names.sort_by_key(|name| name.to_lowercase());
        names.insert(0, active);
        names
    }

    pub fn active(&self) -> &str {
        &self.names[self.active]
    }

    /// The user cannot delete the default list.
    pub fn is_default(&self, name: &str) -> bool {
        self.names[0] == name
    }

    /// Another window can rename or delete a list at any time.
    fn find(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|other| other == name)
    }

    /// Returns the reason why a list cannot have this name. A rename gives the old name too.
    pub fn refuses(&self, name: &str, old: Option<&str>) -> Option<&'static str> {
        let same = |other: &str| other.to_lowercase() == name.to_lowercase();
        if name.trim().is_empty() || name.contains(['\n', '\r']) {
            Some("Type a name.")
        } else if same(CONFLICTS) || same(UNVERSIONED) {
            Some("The app uses this name for another group.")
        } else if self.names.iter().any(|other| Some(other.as_str()) != old && same(other)) {
            Some("A changelist with this name exists.")
        } else {
            None
        }
    }

    pub fn add(&mut self, name: &str) {
        self.names.push(name.into());
    }

    pub fn rename(&mut self, old: &str, new: &str) {
        if let Some(i) = self.find(old) {
            self.names[i] = new.into();
        }
    }

    /// Deletes a list. Its changes go to the default list.
    pub fn remove(&mut self, name: &str) {
        let Some(gone) = self.find(name).filter(|gone| *gone > 0) else { return };
        self.names.remove(gone);
        let spots = self.splits.values_mut().flat_map(|split| &mut split.spots).map(|spot| &mut spot.list);
        for list in self.files.values_mut().chain(spots).chain([&mut self.active]) {
            *list = if *list == gone { 0 } else { *list - (*list > gone) as usize };
        }
        self.unify();
    }

    /// New changes go into this list. An old active list without changes disappears.
    pub fn activate(&mut self, name: &str) {
        let old = self.active().to_string();
        self.active = self.find(name).unwrap_or(self.active);
        if self.active() != old && self.is_empty(&old) {
            self.remove(&old);
        }
    }

    pub fn is_empty(&self, name: &str) -> bool {
        let Some(list) = self.find(name) else { return true };
        !self.files.values().any(|file| *file == list)
            && !self.splits.values().any(|split| split.spots.iter().any(|spot| spot.list == list))
    }

    /// Deletes the lists that a commit emptied. `before` has the lists at the start of the commit.
    pub fn drop_emptied(&mut self, before: &Lists) {
        for name in before.names.iter().filter(|name| !before.is_empty(name)) {
            if self.names.contains(name) && self.is_empty(name) && self.active() != name {
                self.remove(name);
            }
        }
    }

    /// Puts new changes into the active list, and forgets files that are not changed anymore.
    pub fn update<'a>(&mut self, changed: impl Iterator<Item = &'a str>) {
        if self.is_single() {
            self.files.clear();
            self.splits.clear();
            return;
        }
        let changed: HashSet<&str> = changed.collect();
        self.files.retain(|path, _| changed.contains(path.as_str()));
        self.splits.retain(|path, _| changed.contains(path.as_str()));
        for path in changed {
            if !self.knows(path) {
                self.files.insert(path.into(), self.active);
            }
        }
    }

    pub fn knows(&self, path: &str) -> bool {
        self.files.contains_key(path) || self.splits.contains_key(path)
    }

    pub fn is_split(&self, path: &str) -> bool {
        self.splits.contains_key(path)
    }

    /// Returns the lists of a file. A file that the app does not know yet is a new change.
    pub fn lists_of(&self, path: &str) -> Vec<&str> {
        let lists = match self.splits.get(path) {
            Some(split) => split.spots.iter().map(|spot| spot.list).collect(),
            None => vec![self.files.get(path).copied().unwrap_or(self.active)],
        };
        (0..self.names.len()).filter(|list| lists.contains(list)).map(|list| self.names[list].as_str()).collect()
    }

    /// Returns the list of each block. The blocks can be a little older or newer than the ones of the last update.
    pub fn block_lists<'a>(&'a self, path: &str, blocks: &[Block]) -> Vec<&'a str> {
        let Some(split) = self.splits.get(path) else { return vec![self.lists_of(path)[0]; blocks.len()] };
        let list = |place| if let Place::List(list) = place { list } else { self.active };
        place(split, &split.base, blocks).into_iter().map(|place| self.names[list(place)].as_str()).collect()
    }

    /// Takes the new blocks of a split file. Returns the blocks that came from several lists.
    pub fn update_blocks(&mut self, path: &str, base: &str, blocks: &[Block]) -> Vec<usize> {
        let Some(split) = self.splits.get_mut(path) else { return vec![] };
        let places = place(split, base, blocks);
        let list = |place: &Place| if let Place::List(list) = place { *list } else { self.active };
        let spots = blocks.iter().zip(&places).map(|(block, place)| Spot::new(block, list(place))).collect();
        *split = Split { base: base.into(), spots };
        self.unify();
        (0..places.len()).filter(|i| places[*i] == Place::Joined).collect()
    }

    /// Puts a file into the active list that has no blocks anymore.
    pub fn join(&mut self, path: &str) {
        self.splits.remove(path);
        self.files.insert(path.into(), self.active);
    }

    /// Moves a file, or its blocks that are in the list `from`.
    pub fn move_file(&mut self, path: &str, from: &str, to: &str) {
        let (from, to) = (self.find(from), self.find(to).unwrap_or(0));
        match self.splits.get_mut(path) {
            Some(split) => {
                split.spots.iter_mut().filter(|spot| Some(spot.list) == from).for_each(|spot| spot.list = to)
            }
            None => drop(self.files.insert(path.into(), to)),
        }
        self.unify();
    }

    /// Moves some blocks of a file.
    pub fn move_blocks(&mut self, path: &str, base: &str, blocks: &[Block], chosen: &[usize], to: &str) {
        let (lists, to) = (self.block_lists(path, blocks), self.find(to).unwrap_or(0));
        let list = |i: usize| if chosen.contains(&i) { to } else { self.find(lists[i]).unwrap_or(0) };
        let spots = blocks.iter().enumerate().map(|(i, block)| Spot::new(block, list(i))).collect();
        self.files.remove(path);
        self.splits.insert(path.into(), Split { base: base.into(), spots });
        self.unify();
    }

    /// A file with all blocks in one list is not split.
    fn unify(&mut self) {
        let one_list = |split: &Split| split.spots.windows(2).all(|pair| pair[0].list == pair[1].list);
        let active = self.active;
        self.files.extend(
            self.splits
                .extract_if(.., |_, split| one_list(split))
                .map(|(path, split)| (path, split.spots.first().map_or(active, |spot| spot.list))),
        );
    }

    /// Writes one line for each fact. Without another list, this is empty.
    pub fn format(&self) -> String {
        let mut text = String::new();
        if *self == Lists::default() {
            return text;
        }
        for (i, name) in self.names.iter().enumerate() {
            text += &format!("list={i} {name}\n");
        }
        text += &format!("active={}\n", self.active);
        for (path, list) in &self.files {
            text += &format!("file={list} {path}\n");
        }
        for (path, split) in &self.splits {
            text += &format!("split={} {path}\n", split.base);
            for Spot { old, new, hash, list } in &split.spots {
                text += &format!("block={list} {} {} {} {} {hash}\n", old.0, old.1, new.0, new.1);
            }
        }
        text
    }

    /// Reads the lines of `format`. Ignores a damaged line. A change without a correct list goes to the default list.
    pub fn parse<'a>(lines: impl Iterator<Item = (&'a str, &'a str)>) -> Lists {
        let mut lists = Lists::default();
        // The numbers in the file, because the line of a list can be missing.
        let (mut numbers, mut active, mut split) = (HashMap::from([(0, 0)]), 0, None);
        for (key, value) in lines {
            if key != "block" {
                split = None;
            }
            let pair = value.split_once(' ').filter(|(_, text)| !text.is_empty());
            let numbered = pair.and_then(|(number, text)| Some((number.parse::<usize>().ok()?, text)));
            match (key, numbered) {
                ("list", Some((0, name))) if lists.refuses(name, Some(DEFAULT)).is_none() => {
                    lists.names[0] = name.into()
                }
                ("list", Some((number, name))) if number > 0 && lists.refuses(name, None).is_none() => {
                    numbers.insert(number, lists.names.len());
                    lists.add(name);
                }
                ("active", _) => active = value.parse().unwrap_or(0),
                ("file", Some((number, path))) => drop(lists.files.insert(path.into(), number)),
                ("split", _) => {
                    if let Some((base, path)) = pair {
                        split = Some(path);
                        lists.splits.insert(path.into(), Split { base: base.into(), spots: vec![] });
                    }
                }
                ("block", _) => {
                    let numbers: Option<Vec<u64>> = value.split(' ').map(|number| number.parse().ok()).collect();
                    if let (Some(path), Some(&[list, a, b, c, d, hash])) = (split, numbers.as_deref())
                        && let Some(split) = lists.splits.get_mut(path)
                    {
                        let (old, new) = ((a as usize, b as usize), (c as usize, d as usize));
                        split.spots.push(Spot { old, new, hash, list: list as usize });
                    } else if let Some(path) = split.take() {
                        lists.splits.remove(path);
                        lists.files.insert(path.into(), 0);
                    }
                }
                _ => {}
            }
        }
        let list = |number: &usize| numbers.get(number).copied().unwrap_or(0);
        lists.active = list(&active);
        lists.files.values_mut().for_each(|file| *file = list(file));
        lists.splits.values_mut().flat_map(|split| &mut split.spots).for_each(|spot| spot.list = list(&spot.list));
        lists.unify();
        lists
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::Hunk;

    fn lists(files: &[(&str, &str)]) -> Lists {
        let mut lists = Lists::default();
        lists.add("Fix");
        lists.add("idea");
        lists.update(files.iter().map(|(path, _)| *path));
        files.iter().for_each(|(path, list)| lists.move_file(path, DEFAULT, list));
        lists
    }

    fn text(lists: &Lists) -> String {
        let file = |path: &String| format!("{path}:{}", lists.lists_of(path).join("+"));
        lists.files.keys().chain(lists.splits.keys()).map(file).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_new_change_goes_to_the_active_list() {
        let mut lists = lists(&[("a", "Fix")]);
        lists.activate("idea");
        lists.update(["a", "b"].into_iter());
        assert_eq!(text(&lists), "a:Fix b:idea");
        assert_eq!(lists.names(), ["idea", "Changes", "Fix"]);
    }

    #[test]
    fn a_change_that_is_gone_is_forgotten() {
        let mut lists = lists(&[("a", "Fix"), ("b", "Fix")]);
        lists.update(["b"].into_iter());
        lists.update(["a", "b"].into_iter());
        assert_eq!(text(&lists), "a:Changes b:Fix");
    }

    #[test]
    fn a_commit_removes_only_an_empty_list_that_is_not_active() {
        let before = lists(&[("a", "Fix")]);
        let mut after = before.clone();
        after.update([].into_iter());
        let mut active = after.clone();
        // "idea" was empty before the commit, so it stays.
        after.drop_emptied(&before);
        assert_eq!(after.names(), ["Changes", "idea"]);
        active.activate("Fix");
        active.drop_emptied(&before);
        assert_eq!(active.names(), ["Fix", "Changes", "idea"]);
        // An empty list disappears when another one becomes active.
        active.activate("idea");
        assert_eq!(active.names(), ["idea", "Changes"]);
    }

    #[test]
    fn a_removed_list_gives_its_files_to_the_default() {
        let mut lists = lists(&[("a", "Fix"), ("b", "idea"), ("c", "Changes")]);
        lists.activate("idea");
        lists.remove("Fix");
        assert_eq!((text(&lists).as_str(), lists.active()), ("a:Changes b:idea c:Changes", "idea"));
        lists.remove("Changes");
        assert_eq!(lists.names(), ["idea", "Changes"]);
        lists.remove("idea");
        assert_eq!((text(&lists).as_str(), lists.active()), ("a:Changes b:Changes c:Changes", "Changes"));
    }

    #[test]
    fn names_are_different_without_upper_and_lower_case() {
        let lists = lists(&[]);
        for name in ["", "  ", "a\nb", "fix", "changes", "conflicts", "Unversioned files"] {
            assert!(lists.refuses(name, None).is_some(), "{name:?}");
        }
        assert!(lists.refuses("FIX", Some("Fix")).is_none());
        assert!(lists.refuses("IDEA", Some("Fix")).is_some());
    }

    /// The first committed line, the number of old lines, the first new line, the number of new lines, and a text.
    fn block((old_start, old_lines, new_start, new_lines, text): (usize, usize, usize, usize, &str)) -> Block {
        Block { hunk: Hunk { old_start, old_lines, new_start, new_lines }, lines: text.into() }
    }

    type Place5<'a> = (usize, usize, usize, usize, &'a str);

    fn find(before: &[(Place5, usize)], base: &str, now: &[Place5]) -> Vec<Place> {
        let spots = before.iter().map(|(place, list)| Spot::new(&block(*place), *list)).collect();
        let now: Vec<Block> = now.iter().map(|place| block(*place)).collect();
        place(&Split { base: "b".into(), spots }, base, &now)
    }

    #[test]
    fn finds_a_block_at_one_of_its_lines() {
        // Two equal blocks. After the commit of the first one, the second one keeps its line on the disk.
        let before = [((10, 0, 11, 1, "x"), 1), ((20, 0, 22, 1, "x"), 2)];
        assert_eq!(find(&before, "c", &[(21, 0, 22, 1, "x")]), [Place::List(2)]);
        // Without the first one on the disk, it keeps its committed line.
        assert_eq!(find(&before, "b", &[(20, 0, 21, 1, "x")]), [Place::List(2)]);
    }

    #[test]
    fn finds_equal_blocks_by_their_order() {
        let before = [((10, 0, 11, 1, "x"), 1), ((20, 0, 22, 1, "x"), 2)];
        let places = find(&before, "c", &[(15, 0, 18, 1, "x"), (25, 0, 29, 1, "x")]);
        assert_eq!(places, [Place::List(1), Place::List(2)]);
        // With three of them, nobody knows.
        let places = find(&before, "c", &[(15, 0, 18, 1, "x"), (25, 0, 29, 1, "x"), (35, 0, 40, 1, "x")]);
        assert_eq!(places, [Place::New; 3]);
    }

    #[test]
    fn a_changed_block_stays_in_its_list() {
        let before = [((10, 2, 10, 2, "x"), 1), ((20, 1, 20, 1, "y"), 2)];
        let now = [(10, 2, 10, 3, "z"), (20, 1, 21, 1, "y")];
        assert_eq!(find(&before, "b", &now), [Place::List(1), Place::List(2)]);
        assert_eq!(find(&before, "c", &now), [Place::New, Place::List(2)]);
        // One block becomes two.
        let now = [(10, 1, 10, 1, "p"), (11, 1, 11, 1, "q"), (30, 1, 30, 1, "r")];
        assert_eq!(find(&before, "b", &now), [Place::List(1), Place::List(1), Place::New]);
    }

    #[test]
    fn the_rest_of_a_committed_block_stays_in_its_list() {
        let before = [((5, 0, 6, 1, "a"), 1), ((12, 0, 14, 2, "b c"), 2)];
        // A commit of one line does not move the lines on the disk.
        assert_eq!(find(&before, "c", &[(5, 0, 6, 1, "a"), (13, 0, 15, 1, "c")]), [Place::List(1), Place::List(2)]);
        assert_eq!(find(&before, "c", &[(6, 0, 14, 1, "b")]), [Place::List(2)]);
        // A new block on the disk means that the lines tell nothing.
        assert_eq!(find(&before, "c", &[(13, 0, 15, 1, "c"), (30, 0, 33, 1, "d")]), [Place::New; 2]);
    }

    #[test]
    fn an_unknown_name_changes_nothing() {
        let before = lists(&[("a", "Fix")]);
        let mut after = before.clone();
        after.rename("gone", "New");
        after.activate("gone");
        after.remove("gone");
        assert!(after == before && after.is_empty("gone"));
    }

    #[test]
    fn blocks_that_join_need_one_list() {
        let now = [(10, 5, 10, 5, "z")];
        let before = |list| [((10, 1, 10, 1, "x"), 1), ((14, 1, 14, 1, "y"), list)];
        assert_eq!(find(&before(1), "b", &now), [Place::List(1)]);
        assert_eq!(find(&before(2), "b", &now), [Place::Joined]);
    }

    #[test]
    fn a_file_with_all_blocks_in_one_list_is_complete() {
        let blocks: Vec<Block> = [(10, 1, 10, 1, "x"), (14, 1, 14, 1, "y")].map(block).into();
        let mut lists = lists(&[("a", "Fix")]);
        lists.move_blocks("a", "b", &blocks, &[1], "idea");
        assert_eq!((text(&lists).as_str(), lists.block_lists("a", &blocks)), ("a:Fix+idea", vec!["Fix", "idea"]));
        let mut one = lists.clone();
        one.move_file("a", "idea", "Fix");
        assert_eq!((text(&one).as_str(), one.is_split("a")), ("a:Fix", false));
        // The commit of one list leaves the block of the other one.
        assert!(lists.update_blocks("a", "c", &[block((14, 1, 14, 1, "y"))]).is_empty());
        assert_eq!(text(&lists), "a:idea");
    }

    #[test]
    fn blocks_of_two_lists_that_join_go_to_the_active_list() {
        let blocks: Vec<Block> = [(10, 1, 10, 1, "x"), (14, 1, 14, 1, "y"), (30, 1, 30, 1, "z")].map(block).into();
        let mut lists = lists(&[("a", "Fix")]);
        lists.move_blocks("a", "b", &blocks, &[1], "idea");
        let joined = lists.update_blocks("a", "b", &[block((10, 5, 10, 5, "xy")), blocks[2].clone()]);
        assert_eq!((joined, text(&lists).as_str()), (vec![0], "a:Changes+Fix"));
    }
}
