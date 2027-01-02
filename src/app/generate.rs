//! Commit messages from Claude Code.

use super::{App, Slot, background};
use crate::agent;
use crate::git::{CANCELED, Cancel, GitError};
use slint::SharedString;
use std::env;
use std::rc::Rc;
use std::time::Duration;

const TITLE: &str = "Generate Commit Message";
const LIMIT: Duration = Duration::from_secs(60);

impl App {
    /// Shows the button if this computer has Claude Code.
    pub async fn find_agent(self: Rc<Self>) {
        // A folder in PATH can be on a slow network drive.
        let program = background(|| agent::find(&env::var_os("PATH").unwrap_or_default())).await;
        self.ui.set_has_agent(program.is_some());
        *self.agent.borrow_mut() = program;
    }

    /// Puts a message for the checked changes into the message box. The user can work during the run.
    pub async fn generate(self: Rc<Self>) {
        let Some(program) = self.agent.borrow().clone() else { return };
        if self.generating.borrow().is_some() {
            return;
        }
        self.read_shared();
        if !self.state.borrow().agent_consent {
            let text = "Claude Code sends the checked changes, the branch name, and the last commit messages to its AI \
                        provider. With Amend, it also sends the changes of the last commit. This uses your own plan. \
                        The app asks this only once.";
            if !self.ask("Send the changes to Claude Code?", text, "Continue").await {
                return;
            }
            self.read_shared();
            self.state.borrow_mut().agent_consent = true;
            self.save_state();
        }
        let text = "The new message replaces the text in the message box.";
        if !self.ui.get_message().trim().is_empty() && !self.ask("Replace the message?", text, "Replace").await {
            return;
        }
        // The question needs the blocks after the edit.
        while self.is_stale() {
            if self.writing.borrow().is_some() || !self.settle_edit().await {
                return;
            }
            self.clone().load_status().await;
        }
        if self.generating.borrow().is_some() {
            return;
        }
        let (entries, parts) = self.commit.borrow().for_commit();
        let typed = || -> (SharedString, bool) { (self.ui.get_message(), self.ui.get_amend()) };
        let (before, way) = (typed(), self.state.borrow().changes);
        let (amend, cancel) = (before.1, Cancel::default());
        *self.generating.borrow_mut() = Some(cancel.clone());
        self.ui.set_generating(true);
        let job = move |git: &_| {
            let request = agent::collect(git, &entries, &parts, amend)?;
            if request.files.is_empty() {
                return Err(GitError { command: "git diff".into(), output: "There are no changes.".into() });
            }
            agent::ask(&program, &request, way, LIMIT, &cancel)
        };
        let result = self.read(Slot::Generate, job).await;
        *self.generating.borrow_mut() = None;
        self.ui.set_generating(false);
        match result {
            Some(Ok(message)) if typed() == before => self.ui.set_message(message.into()),
            Some(Err(error)) if error.output != CANCELED => {
                self.error(&format!("{TITLE} failed"), &error.to_string()).await;
            }
            _ => {}
        }
    }

    /// Stops the program. Its answer does not arrive.
    pub fn stop_generate(&self) {
        if let Some(cancel) = self.generating.borrow().clone() {
            let read = &self.reads[Slot::Generate as usize];
            read.set(read.get() + 1);
            // This waits for `taskkill`.
            std::thread::spawn(move || cancel.cancel());
        }
    }

    /// Stops the program at the end of the app. Its worker thread deletes the folder.
    pub fn end_generate(&self) {
        self.stop_generate();
        for _ in 0..60 {
            if !agent::folder().exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
