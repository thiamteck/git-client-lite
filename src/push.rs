//! Finds the commits and the target of a push, and does the push.

use crate::branches::{CHANGED, push_remote, remotes, run_remote};
use crate::git::{Cancel, Git, GitError};
use crate::log::{self, Commit, Filter, Scope};
use crate::notes;

/// Everything that the user sees before a push.
#[derive(Clone, Debug)]
pub struct Outgoing {
    pub branch: String,
    /// The hash of the last commit.
    pub head: String,
    pub remote: String,
    /// The full name on the remote, such as `refs/heads/main`.
    pub target: String,
    /// The last commit of the target that this repository knows. A new branch has none.
    pub known: Option<String>,
    /// The branch has no upstream branch yet.
    pub first: bool,
    pub commits: Vec<Commit>,
    /// The commits that a force push removes from the target.
    pub removed: Vec<Commit>,
    /// Nobody can replace the commits of the target.
    pub protected: bool,
}

fn error<T>(output: impl Into<String>) -> Result<T, GitError> {
    Err(GitError { command: "git push".into(), output: output.into() })
}

impl Outgoing {
    fn name(&self) -> &str {
        self.target.strip_prefix("refs/heads/").unwrap_or(&self.target)
    }

    /// The target for texts, such as `origin/main`.
    pub fn target_label(&self) -> String {
        format!("{}/{}", self.remote, self.name())
    }

    pub fn label(&self) -> String {
        let new = if self.known.is_none() { " (new branch)" } else { "" };
        format!("{} → {}{new}", self.branch, self.target_label())
    }

    /// The local copy of the target.
    pub fn tracking(&self) -> String {
        format!("refs/remotes/{}/{}", self.remote, self.name())
    }
}

/// Other people normally use these branches, so nobody can replace their commits. A `;` separates the patterns.
pub fn is_protected(name: &str, patterns: &str) -> bool {
    let (name, patterns) = (name.to_lowercase(), patterns.to_lowercase());
    patterns.split(';').map(str::trim).any(|pattern| !pattern.is_empty() && fits(&name, pattern))
}

/// Tells if a name fits a pattern, in which `*` stands for any text.
fn fits(name: &str, pattern: &str) -> bool {
    let Some((start, rest)) = pattern.split_once('*') else { return name == pattern };
    let Some(name) = name.strip_prefix(start) else { return false };
    let Some((middle, end)) = rest.rsplit_once('*') else { return name.ends_with(rest) };
    let Some(mut name) = name.strip_suffix(end) else { return false };
    middle.split('*').all(|part| {
        let found = name.split_once(part);
        name = found.map_or(name, |(_, rest)| rest);
        found.is_some()
    })
}

/// Returns the remote and the full name to push to.
fn target(git: &Git, branch: &str) -> Result<(String, String), GitError> {
    let full = format!("refs/heads/{branch}");
    let format = "--format=%(push:remotename)%00%(push:remoteref)%00%(upstream:remotename)%00%(upstream:remoteref)";
    // On Windows, the branch can have other upper or lower case letters than `HEAD`.
    let text = git.text(&["for-each-ref", "--ignore-case", "--count=1", format, &full])?;
    let mut fields = text.split('\0');
    let mut next = || fields.next().unwrap_or_default();
    let (remote, rule, upstream_remote, upstream) = (next(), next(), next(), next());

    // The value `.` means a local branch.
    let remote = match remote {
        "" | "." => push_remote(git)?,
        name if remotes(git)?.iter().any(|remote| remote == name) => name.into(),
        address => return error(format!("The target {address} is not a named remote. Push in a terminal.")),
    };
    if !rule.is_empty() {
        return Ok((remote, rule.into()));
    }
    if git.run(&["config", "--get-all", &format!("remote.{remote}.push")]).is_ok() {
        return error(format!("The app cannot use the push rule of {remote}. Push in a terminal."));
    }
    let is_gone = || git.run(&["rev-parse", "--verify", "--quiet", "@{upstream}"]).is_err();
    if upstream_remote != remote || upstream.is_empty() || upstream == full || is_gone() {
        return Ok((remote, full));
    }
    match git.text(&["config", "--get", "push.default"]).unwrap_or_default().as_str() {
        "upstream" | "tracking" => Ok((remote, upstream.into())),
        "current" | "matching" => Ok((remote, full)),
        _ => {
            let name = upstream.trim_start_matches("refs/heads/");
            error(format!(
                "This branch follows {remote}/{name}, which has another name. \
                 Git does not push it without the option push.default."
            ))
        }
    }
}

fn head(git: &Git) -> Result<(String, String), GitError> {
    // The short name is different if a tag has the same name.
    let Ok(branch) = git.text(&["symbolic-ref", "--quiet", "HEAD"]) else {
        return error("Switch to a branch before you push.");
    };
    match git.text(&["rev-parse", "--verify", "--quiet", "HEAD"]) {
        Ok(head) => Ok((branch.trim_start_matches("refs/heads/").into(), head)),
        Err(_) => error("This branch has no commit yet."),
    }
}

pub fn outgoing(git: &Git) -> Result<Outgoing, GitError> {
    let (branch, head) = head(git)?;
    let (remote, target) = target(git, &branch)?;
    let first = git.run(&["rev-parse", "--verify", "--quiet", "@{upstream}"]).is_err();
    let (commits, removed) = (vec![], vec![]);
    let mut outgoing =
        Outgoing { branch, head, remote, target, known: None, first, commits, removed, protected: false };
    outgoing.protected = is_protected(outgoing.name(), notes::load(git)?.protected());
    outgoing.known = git.text(&["rev-parse", "--verify", "--quiet", &outgoing.tracking()]).ok();
    let load = |scope| log::load(git, &scope, &Filter::default(), 0);
    match &outgoing.known {
        Some(known) => {
            outgoing.commits = load(Scope::Ref(format!("{known}..{}", outgoing.head)))?;
            outgoing.removed = load(Scope::Ref(format!("{}..{known}", outgoing.head)))?;
        }
        None => outgoing.commits = load(Scope::Unpushed(outgoing.remote.clone()))?,
    }
    Ok(outgoing)
}

/// Pushes what the user saw. A force push replaces the target only if it still has the known commit.
pub fn push(git: &Git, outgoing: &Outgoing, force: bool, cancel: &Cancel) -> Result<(), GitError> {
    if head(git)? != (outgoing.branch.clone(), outgoing.head.clone()) {
        return error(CHANGED);
    }
    let (rule, lease) = (
        format!("HEAD:{}", outgoing.target),
        format!("--force-with-lease={}:{}", outgoing.target, outgoing.known.as_deref().unwrap_or_default()),
    );
    let mut args = vec!["push"];
    if outgoing.first {
        args.push("--set-upstream");
    }
    if force {
        args.push(&lease);
    }
    args.extend([outgoing.remote.as_str(), &rule]);
    run_remote(git, &args, cancel)
}

/// Pushes to the same target after the branch got the new commits of the remote. `head` is the result of that update.
pub fn push_again(git: &Git, old: &Outgoing, head: &str, cancel: &Cancel) -> Result<(), GitError> {
    let now = outgoing(git)?;
    if (&now.branch, now.target_label(), now.head.as_str()) != (&old.branch, old.target_label(), head) {
        return error(CHANGED);
    }
    push(git, &now, false, cancel)
}

/// Tells if the remote branch has commits that the pushed branch does not have.
pub fn is_rejected(error: &GitError) -> bool {
    ["(fetch first)", "(non-fast-forward)"].iter().any(|reason| error.output.contains(reason))
}
