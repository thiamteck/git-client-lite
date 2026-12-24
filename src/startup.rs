use std::path::PathBuf;

/// Returns the folder from the program arguments (without the program name).
pub fn folder_argument(args: &[String]) -> Option<PathBuf> {
    let arg = args.first()?;
    // The registry command "%V" becomes "C:\" for a drive root, and the backslash escapes the quote.
    Some(match arg.strip_suffix('"') {
        Some(drive) => PathBuf::from(format!("{drive}\\")),
        None => PathBuf::from(arg),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn drive_root_from_the_registry_entry() {
        // Windows turns "C:\" from the registry command into the text C:"
        assert_eq!(folder_argument(&["C:\"".into()]), Some(PathBuf::from("C:\\")));
    }

    #[test]
    fn plain_folder() {
        assert_eq!(folder_argument(&["C:\\a b".into()]), Some(PathBuf::from("C:\\a b")));
    }

    #[test]
    fn no_argument() {
        assert_eq!(folder_argument(&[]), None);
    }
}
