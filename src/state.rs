use std::path::{Path, PathBuf};
use std::{env, fs};

/// What a pull does if both sides have new commits.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Combine {
    #[default]
    Ask,
    Merge,
    Rebase,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Theme {
    #[default]
    Dark,
    Light,
    /// The same as Windows uses for apps.
    Windows,
}

/// How a coding agent gets the changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Changes {
    /// The question contains the diff.
    Diff,
    /// The question contains the list of files, and the agent reads the diffs that it needs.
    Files,
}

/// What the app remembers between two starts.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub recent: Vec<PathBuf>,
    pub width: f32,
    pub height: f32,
    pub left_width: f32,
    pub log_height: f32,
    pub log_open: bool,
    pub folder_tree: bool,
    pub ignore_spaces: bool,
    /// Shows a diff in one column, with the old lines above the new ones.
    pub one_column: bool,
    pub combine: Combine,
    pub theme: Theme,
    pub changes: Changes,
    /// The user knows what the coding agent gets.
    pub agent_consent: bool,
}

impl Default for State {
    fn default() -> State {
        State {
            recent: vec![],
            width: 1280.0,
            height: 800.0,
            left_width: 340.0,
            log_height: 220.0,
            log_open: true,
            folder_tree: true,
            ignore_spaces: false,
            one_column: false,
            combine: Combine::Ask,
            theme: Theme::Dark,
            changes: Changes::Diff,
            agent_consent: false,
        }
    }
}

impl State {
    pub fn add_recent(&mut self, folder: &Path) {
        let name = |path: &Path| path.to_string_lossy().to_lowercase();
        self.recent.retain(|other| name(other) != name(folder));
        self.recent.insert(0, folder.to_path_buf());
        self.recent.truncate(10);
    }
}

pub fn parse(text: &str) -> State {
    let mut state = State::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let number = value.parse::<f32>().ok().filter(|number| number.is_finite() && *number > 0.0);
        match (key, number) {
            ("recent", _) => state.recent.push(value.into()),
            ("log_open", _) => state.log_open = value == "true",
            ("folder_tree", _) => state.folder_tree = value == "true",
            ("ignore_spaces", _) => state.ignore_spaces = value == "true",
            ("one_column", _) => state.one_column = value == "true",
            ("combine", _) => {
                state.combine = match value {
                    "merge" => Combine::Merge,
                    "rebase" => Combine::Rebase,
                    _ => Combine::Ask,
                }
            }
            ("theme", _) => {
                state.theme = match value {
                    "light" => Theme::Light,
                    "windows" => Theme::Windows,
                    _ => Theme::Dark,
                }
            }
            ("changes", _) => state.changes = if value == "files" { Changes::Files } else { Changes::Diff },
            ("agent_consent", _) => state.agent_consent = value == "true",
            ("width", Some(number)) => state.width = number,
            ("height", Some(number)) => state.height = number,
            ("left_width", Some(number)) => state.left_width = number,
            ("log_height", Some(number)) => state.log_height = number,
            _ => {}
        }
    }
    state
}

pub fn format(state: &State) -> String {
    let State { recent, width, height, left_width, log_height, log_open, folder_tree, .. } = state;
    let State { ignore_spaces, one_column, combine, theme, changes, agent_consent, .. } = state;
    let combine = format!("{combine:?}").to_lowercase();
    let theme = format!("{theme:?}").to_lowercase();
    let changes = format!("{changes:?}").to_lowercase();
    let mut text = format!(
        "width={width}\nheight={height}\nleft_width={left_width}\nlog_height={log_height}\nlog_open={log_open}\n\
         folder_tree={folder_tree}\nignore_spaces={ignore_spaces}\none_column={one_column}\ncombine={combine}\n\
         theme={theme}\nchanges={changes}\nagent_consent={agent_consent}\n"
    );
    for folder in recent {
        text += &format!("recent={}\n", folder.display());
    }
    text
}

fn file() -> Option<PathBuf> {
    Some(PathBuf::from(env::var_os("APPDATA")?).join("git-client-lite").join("state.txt"))
}

pub fn load() -> State {
    file().and_then(|file| fs::read_to_string(file).ok()).map_or_else(State::default, |text| parse(&text))
}

/// Saves the state. A failure is ignored, because losing the layout is harmless.
pub fn save(state: &State) {
    if let Some(file) = file() {
        let _ = fs::create_dir_all(file.parent().unwrap());
        let _ = fs::write(file, format(state));
    }
}
