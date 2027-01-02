use git_client_lite::state::{Changes, Combine, State, Theme, format, parse};
use std::path::{Path, PathBuf};

#[test]
fn keeps_all_values() {
    let state = State {
        recent: vec!["C:\\a = b".into(), "D:\\文".into()],
        width: 900.5,
        height: 700.0,
        left_width: 200.0,
        log_height: 150.0,
        log_open: false,
        folder_tree: false,
        ignore_spaces: true,
        one_column: true,
        combine: Combine::Rebase,
        theme: Theme::Windows,
        changes: Changes::Files,
        agent_consent: true,
    };
    assert_eq!(parse(&format(&state)), state);
    assert!(State::default().folder_tree && !State::default().ignore_spaces);
    // The default is two columns, also for a file of an older version.
    assert!(!parse("ignore_spaces=true").one_column);
}

#[test]
fn remembers_merge_or_rebase() {
    let combine = |text: &str| parse(text).combine;
    assert_eq!([combine("combine=merge"), combine("combine=rebase")], [Combine::Merge, Combine::Rebase]);
    // A file of an older version has no such line.
    assert_eq!([combine("combine=ask"), combine("combine=x"), combine("width=900")], [Combine::Ask; 3]);
}

#[test]
fn remembers_the_theme() {
    let theme = |text: &str| parse(text).theme;
    assert_eq!([theme("theme=light"), theme("theme=windows")], [Theme::Light, Theme::Windows]);
    assert_eq!([theme("theme=dark"), theme("theme=blue"), theme("width=900")], [Theme::Dark; 3]);
}

#[test]
fn remembers_how_the_agent_gets_the_changes() {
    let changes = |text: &str| parse(text).changes;
    assert_eq!(changes("changes=files"), Changes::Files);
    assert_eq!([changes("changes=diff"), changes("changes=x"), changes("width=900")], [Changes::Diff; 3]);
    // Without a clear yes, the app asks again.
    assert!(!parse("agent_consent=yes").agent_consent && !parse("width=900").agent_consent);
}

#[test]
fn bad_lines_give_the_default() {
    assert_eq!(parse("width=abc\nheight=NaN\nleft_width=-5\nnoise\n\n"), State::default());
}

#[test]
fn recent_folders() {
    let mut state = State::default();
    for i in 0..12 {
        state.add_recent(Path::new(&std::format!("C:\\repo{i}")));
    }
    assert_eq!(state.recent.len(), 10);
    state.add_recent(Path::new("c:\\REPO5"));
    assert_eq!(state.recent.len(), 10);
    assert_eq!(state.recent[..2], [PathBuf::from("c:\\REPO5"), PathBuf::from("C:\\repo11")]);
}
