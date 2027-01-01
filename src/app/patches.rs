//! Makes and applies patches, with a file or the clipboard.

use super::{App, background, display, spawn};
use crate::git::{Git, GitError};
use crate::patch;
use crate::status::{Kind, Status};
use crate::win;
use slint::ComponentHandle;
use std::fs;
use std::rc::Rc;

pub const CREATE: &str = "Create Patch...";
pub const COPY: &str = "Copy as Patch to Clipboard";

pub const APPLY: &str = "Apply Patch...";
pub const APPLY_CLIPBOARD: &str = "Apply Patch from Clipboard";

/// What a patch contains.
pub enum Source {
    /// The changes that a commit takes now.
    Checked,
    /// The keys of files, each with its list.
    Files(Vec<(String, String)>),
    Commit(String),
}

/// Tells if the changes of this repository can be a patch.
pub fn can_create(status: &Status) -> bool {
    status.has_commits && !status.is_open()
}

impl App {
    /// Tells if the checked changes can be a patch.
    pub fn can_create_checked(&self) -> bool {
        let tab = self.commit.borrow();
        let checked = tab.checked();
        can_create(&tab.status) && !checked.is_empty() && checked.iter().all(|entry| entry.kind != Kind::Conflicted)
    }

    pub async fn apply_patch(self: Rc<Self>) {
        let dialog = rfd::AsyncFileDialog::new().set_parent(&self.ui.window().window_handle());
        let dialog = dialog.add_filter("Patch", &["patch", "diff"]).add_filter("All files", &["*"]);
        let Some(file) = dialog.pick_file().await else { return };
        let path = file.path().to_path_buf();
        let job = move |git: &Git, _: &_| {
            let bytes = fs::read(&path)
                .map_err(|error| GitError { command: format!("Read {}", display(&path)), output: error.to_string() })?;
            patch::apply(git, bytes)
        };
        self.write("Apply Patch", job).await;
    }

    pub async fn apply_clipboard(self: Rc<Self>) {
        let Some(text) = win::clipboard_text() else {
            return self.error("No patch", "The clipboard has no patch.").await;
        };
        self.write("Apply Patch", move |git, _| patch::apply(git, text.into_bytes())).await;
    }

    /// Makes a patch. `name` is the start of the suggested file name.
    pub fn make_patch(self: &Rc<Self>, source: Source, name: String, command: &'static str) {
        spawn(self.clone().make_patch_now(source, name, command != COPY));
    }

    async fn make_patch_now(self: Rc<Self>, source: Source, name: String, to_file: bool) {
        // The patch needs the blocks after the edit.
        while self.is_stale() && !matches!(source, Source::Commit(_)) {
            if self.writing.borrow().is_some() || !self.settle_edit().await {
                return;
            }
            self.clone().load_status().await;
        }
        const TITLE: &str = "Create Patch";
        let changes = match &source {
            Source::Checked => Ok(self.commit.borrow().for_commit()),
            Source::Files(files) => self.commit.borrow().of_rows(files),
            Source::Commit(_) => Ok(Default::default()),
        };
        let (entries, parts) = match changes {
            Ok(changes) => changes,
            Err(text) => return self.error("Create Patch failed", &text).await,
        };
        let job = move |git: &Git, _: &_| match source {
            Source::Commit(hash) => patch::of_commit(git, &hash),
            _ => patch::of_changes(git, &entries, &parts),
        };
        let bytes = match self.run_write(TITLE, job).await {
            Some(Ok(bytes)) => bytes,
            result => {
                self.report(TITLE, result.map(|result| result.map(drop))).await;
                return;
            }
        };
        if bytes.is_empty() {
            return self.error("No patch", "Git finds no change here.").await;
        }
        if !to_file {
            // A text on the clipboard ends at a NUL.
            let text = String::from_utf8(bytes).ok().filter(|text| !text.contains('\0'));
            let Some(text) = text else {
                let text =
                    format!("The patch has text that is not UTF-8. The clipboard can change it. Use \"{CREATE}\".");
                return self.error("No patch on the clipboard", &text).await;
            };
            if let Some(editor) = &*self.editor.borrow() {
                editor.copy_text(&text);
            }
            if win::clipboard_text().as_ref() != Some(&text) {
                return self.error("No patch on the clipboard", "Another program uses the clipboard. Try again.").await;
            }
            return;
        }
        let dialog = rfd::AsyncFileDialog::new().set_parent(&self.ui.window().window_handle());
        let dialog = dialog.set_file_name(patch::file_name(&name)).add_filter("Patch", &["patch", "diff"]);
        let Some(file) = dialog.save_file().await else { return };
        let path = file.path().to_path_buf();
        let result: Result<(), GitError> = background(move || {
            fs::write(&path, bytes)
                .map_err(|error| GitError { command: format!("Save {}", display(&path)), output: error.to_string() })
        })
        .await;
        self.report(TITLE, Some(result)).await;
        // The new file can be in the repository.
        self.refresh();
    }
}
