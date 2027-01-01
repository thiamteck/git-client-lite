//! The text of the Git commands that the console shows.

use crate::git::Record;
use crate::remotes::hide_passwords;

/// The console shows at most this many characters of the output of one command.
pub const MAX_OUTPUT: usize = 20_000;
/// The console keeps this many actions.
pub const MAX_ACTIONS: usize = 200;
const MAX_NAMES: usize = 10;

fn quoted(arg: &str) -> String {
    let plain = !arg.is_empty() && !arg.contains(|c: char| c.is_whitespace() || c == '"');
    if plain { arg.into() } else { format!("\"{}\"", arg.replace('"', "\\\"")) }
}

/// Shows a command, a short form of its input, and its output. This has no password.
pub fn text(record: &Record) -> String {
    let args: Vec<String> = record.args.iter().map(|arg| quoted(arg)).collect();
    let mut text = format!("git {}", args.join(" "));
    if record.args.iter().any(|arg| arg == "--pathspec-from-file=-") {
        let input = String::from_utf8_lossy(&record.input);
        let names: Vec<&str> = input.split('\0').collect();
        names.iter().take(MAX_NAMES).for_each(|name| text += &format!("\n  {name}"));
        if names.len() > MAX_NAMES {
            text += &format!("\n  and {} more", names.len() - MAX_NAMES);
        }
    } else if !record.input.is_empty() {
        text += if record.args.iter().any(|arg| arg == "apply") { "\n  (patch)" } else { "\n  (data)" };
    }
    let mut text = hide_passwords(&text);
    // A cut inside a URL hides its end, so find the passwords before it.
    let output = hide_passwords(record.output.trim_end());
    if !output.is_empty() {
        text += "\n";
        match output.char_indices().nth(MAX_OUTPUT) {
            Some((end, _)) => text += &format!("{}\n...", &output[..end]),
            None => text += &output,
        }
    }
    text
}
