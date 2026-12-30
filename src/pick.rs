//! Takes a commit from another branch, or takes a commit back.

use crate::git::{Git, GitError};
use crate::status::Operation;

/// Goes back to the state before the operation. Other open changes stay.
pub fn abort(git: &Git, operation: Operation) -> Result<(), GitError> {
    let command = match operation {
        Operation::Merge => "merge",
        Operation::CherryPick => "cherry-pick",
        Operation::Revert => "revert",
        Operation::None | Operation::Rebase => unreachable!("The app offers no abort here"),
    };
    git.run(&[command, "--abort"]).map(drop)
}
