//! Finds the commit that changed each line of a file.

use crate::git::{Git, GitError};
use std::collections::HashMap;

/// The last change of one line.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Without a hash, the line is not committed.
    pub commit: Option<String>,
    pub author: String,
    /// The day in the time zone of the author, such as `2026-12-30`.
    pub date: String,
}

impl Line {
    pub fn label(&self) -> String {
        if self.commit.is_none() {
            return "Not committed".into();
        }
        let author: String = self.author.chars().take(20).collect();
        format!("{} {author}", self.date)
    }
}

/// Reads the file in a commit, or the file on disk.
pub fn load(git: &Git, commit: Option<&str>, path: &str) -> Result<Vec<Line>, GitError> {
    let out = git.run(&[&["blame", "--porcelain", "--no-textconv"], commit.as_slice(), &["--", path]].concat())?;
    let out = String::from_utf8_lossy(&out);
    let mut lines = vec![];
    // Git gives the author only for the first line of each commit.
    let mut commits: HashMap<&str, Line> = HashMap::new();
    let mut header = None;
    let mut seconds = 0;
    for text in out.split('\n') {
        let Some(hash) = header else {
            header = text.split(' ').next().filter(|hash| !hash.is_empty());
            continue;
        };
        // The content of the line ends the entry.
        if text.starts_with('\t') {
            lines.extend(commits.get(hash).cloned());
            header = None;
            continue;
        }
        let commit = hash.bytes().any(|digit| digit != b'0').then(|| hash.to_string());
        let line = commits.entry(hash).or_insert(Line { commit, author: String::new(), date: String::new() });
        match text.split_once(' ') {
            Some(("author", author)) => line.author = author.into(),
            Some(("author-time", time)) => seconds = time.parse().unwrap_or(0),
            Some(("author-tz", zone)) => {
                // Hours and minutes, such as +0530.
                let zone: i64 = zone.parse().unwrap_or(0);
                line.date = date(seconds + (zone / 100 * 60 + zone % 100) * 60);
            }
            _ => {}
        }
    }
    Ok(lines)
}

/// Turns seconds since 1970 into a date. See "days_from_civil" by Howard Hinnant.
fn date(seconds: i64) -> String {
    let days = seconds.div_euclid(86400) + 719468;
    let (era, day_of_era) = (days.div_euclid(146097), days.rem_euclid(146097));
    let year = (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    let day_of_year = day_of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    let year = year + era * 400 + (month <= 2) as i64;
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!([-1, 0, 951_782_400].map(date), ["1969-12-31", "1970-01-01", "2000-02-29"]);
    }
}
