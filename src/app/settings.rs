//! The settings window.

use super::{App, SettingsWindow};
use crate::notes;
use crate::state::{Changes, Theme};
use std::rc::Rc;

impl App {
    pub async fn settings(self: Rc<Self>) {
        let (root, git) = (self.root(), self.git.borrow().clone());
        let notes = match git.as_ref().map(notes::load).transpose() {
            Ok(notes) => notes.unwrap_or_default(),
            Err(error) => return self.error("The app cannot read the settings", &error.to_string()).await,
        };
        let window = SettingsWindow::new().unwrap();
        self.read_shared();
        let (themes, theme) = ([Theme::Dark, Theme::Light, Theme::Windows], self.state.borrow().theme);
        window.set_theme(themes.iter().position(|other| *other == theme).unwrap() as i32);
        let changes = self.state.borrow().changes;
        window.set_file_list(changes == Changes::Files);
        let name = root.as_ref().and_then(|root| root.file_name()).unwrap_or_default();
        window.set_repository(name.to_string_lossy().as_ref().into());
        window.set_protected(notes.protected().into());
        let accepted = self.modal(&window, false, |window, reply| window.on_done(move |accepted| reply.send(accepted)));
        if !accepted.await {
            return;
        }
        let chosen =
            (themes[window.get_theme() as usize], if window.get_file_list() { Changes::Files } else { Changes::Diff });
        if chosen != (theme, changes) {
            self.read_shared();
            {
                let mut state = self.state.borrow_mut();
                (state.theme, state.changes) = chosen;
            }
            self.save_state();
        }
        // Another window of the app can have changed the theme in the file.
        self.apply_theme();
        let protected = window.get_protected();
        if protected != notes.protected() && self.root() == root {
            self.change_notes(|notes| notes.protected = Some(protected.trim().into())).await;
        }
    }
}
