//! Connects the window to the Git logic. All `App` code runs on the UI thread, and Git runs on worker threads.

mod branch_menu;
mod commit_tab;
mod console_panel;
mod edit_view;
mod files_tab;
mod generate;
mod history;
mod lists;
mod log_panel;
mod merge_view;
mod options;
mod patches;
mod ref_actions;
mod repositories;
mod settings;
mod stash_tab;
mod sync;
mod view;
mod worktrees;

use crate::blame;
use crate::diff::{FileBlocks, FileDiff, OldLines, Side, file_blocks};
use crate::editor::{Editor, EditorEvent, EditorKey, Pane};
use crate::git::{CANCELED, Cancel, Git, GitError, OpenError};
use crate::notes;
use crate::state::{self, State};
use crate::status;
use crate::text::Content;
use crate::theme::{Colors, is_light};
use crate::win::{self, WindowEvents};
use commit_tab::CommitTab;
use console_panel::ConsolePanel;
use edit_view::Edit;
use files_tab::FilesTab;
use log_panel::LogPanel;
use merge_view::Draft;
use slint::language::ColorScheme;
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::{self, platform::windows::WindowAttributesExtWindows};
use slint::{ComponentHandle, LogicalSize, Model, ModelRc, PhysicalPosition, SharedString, VecModel};
use stash_tab::StashTab;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};
use std::time::Duration;
use view::View;

slint::include_modules!();

/// The commands of the repository menu.
const OPEN: &str = "Open...";
const CLONE: &str = "Clone...";
const CREATE: &str = "Create Repository...";
const REMOTES: &str = "Manage Remotes...";
const SETTINGS: &str = "Settings...";
const CREATE_CHECKED: &str = "Create Patch from Checked Changes...";

thread_local! {
    /// The main window. All later windows belong to it, so they stay in front and out of the taskbar.
    static OWNER: Cell<Option<isize>> = const { Cell::new(None) };
}

/// Changes the theme of one window, if it gets one. Returns false if the window does not exist anymore.
type Painter = Box<dyn Fn(Option<bool>) -> bool>;

thread_local! {
    static LIGHT: Cell<bool> = const { Cell::new(false) };
    static PAINTERS: RefCell<Vec<Painter>> = const { RefCell::new(vec![]) };
}

/// A window with its own copy of the theme.
trait Themed: ComponentHandle + Sized + 'static {
    fn set_light(&self, light: bool);

    /// Gives the window the theme of the app, now and after each change.
    fn follow_theme(&self) {
        let window = self.as_weak();
        let paint = move |light: Option<bool>| {
            let Some(window) = window.upgrade() else { return false };
            if let Some(light) = light {
                window.set_light(light);
                window.window().with_winit_window(|window| window.set_theme(Some(title_bar(light))));
            }
            true
        };
        paint(Some(LIGHT.get()));
        PAINTERS.with_borrow_mut(|painters| {
            painters.retain(|paint| paint(None));
            painters.push(Box::new(paint));
        });
    }
}

fn title_bar(light: bool) -> winit::window::Theme {
    if light { winit::window::Theme::Light } else { winit::window::Theme::Dark }
}

macro_rules! themed {
    ($($window:ident),*) => {$(
        impl Themed for $window {
            fn set_light(&self, light: bool) {
                self.global::<Theme>().set_light(light);
                let scheme = if light { ColorScheme::Light } else { ColorScheme::Dark };
                self.global::<Palette>().set_color_scheme(scheme);
            }
        }
    )*};
}
themed!(Main, MenuWindow);

/// A window that `modal` can show.
trait Modal: Themed {
    fn start_size(&self) -> (f32, f32);
    /// Gives the keyboard to the first field.
    fn start(&self);
}

macro_rules! modal {
    ($($window:ident),*) => {$(
        themed!($window);
        impl Modal for $window {
            fn start_size(&self) -> (f32, f32) {
                (self.get_start_width(), self.get_start_height())
            }

            fn start(&self) {
                self.invoke_start();
            }
        }
    )*};
}
modal!(
    AboutWindow,
    CloneWindow,
    CommitOptionsWindow,
    DialogWindow,
    MessageWindow,
    NewWorktreeWindow,
    PushWindow,
    RemoteWindow,
    RemotesWindow,
    ResetWindow,
    SettingsWindow,
    WorktreesWindow
);

/// A value that arrives later, also from another thread.
struct Reply<T>(Arc<Mutex<(Option<T>, Option<Waker>)>>);

impl<T> Clone for Reply<T> {
    fn clone(&self) -> Self {
        Reply(self.0.clone())
    }
}

impl<T> Reply<T> {
    fn new() -> Self {
        Reply(Arc::new(Mutex::new((None, None))))
    }

    fn send(&self, value: T) {
        let mut state = self.0.lock().unwrap();
        state.0 = Some(value);
        if let Some(waker) = state.1.take() {
            waker.wake();
        }
    }

    async fn receive(&self) -> T {
        std::future::poll_fn(|context| {
            let mut state = self.0.lock().unwrap();
            state.1 = Some(context.waker().clone());
            state.0.take().map_or(Poll::Pending, Poll::Ready)
        })
        .await
    }
}

/// Runs a job on a new thread, and waits for it without blocking the window.
async fn background<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> T {
    let reply = Reply::new();
    let sender = reply.clone();
    std::thread::spawn(move || sender.send(job()));
    reply.receive().await
}

/// Waits until a window exists, and returns its handle.
async fn shown(window: &impl ComponentHandle) -> isize {
    loop {
        if let Some(handle) = win::handle(window.window()) {
            return handle;
        }
        background(|| std::thread::sleep(Duration::from_millis(5))).await;
    }
}

fn spawn(task: impl Future<Output = ()> + 'static) {
    slint::spawn_local(task).unwrap();
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    Rc::new(VecModel::from(items)).into()
}

/// Replaces the rows of a list that started with `model`. The list keeps its scroll position.
fn set_rows<T: Clone + 'static>(list: &ModelRc<T>, rows: Vec<T>) {
    list.as_any().downcast_ref::<VecModel<T>>().unwrap().set_vec(rows);
}

/// The kinds of data that the app reads. A newer read replaces an older read of the same kind.
#[derive(Clone, Copy)]
pub enum Slot {
    Status,
    View,
    Message,
    MessageHistory,
    Authors,
    Remotes,
    Files,
    Log,
    Details,
    Branches,
    Align,
    Blame,
    Lines,
    Stashes,
    StashFiles,
    Push,
    Worktrees,
    Generate,
}

pub struct App {
    ui: Main,
    editor: RefCell<Option<Editor>>,
    state: RefCell<State>,
    git: RefCell<Option<Git>>,
    reads: [Cell<u64>; 18],
    /// Set while a command that changes the repository runs.
    writing: RefCell<Option<Cancel>>,
    /// The program that writes commit messages.
    agent: RefCell<Option<PathBuf>>,
    /// Set while this program runs.
    generating: RefCell<Option<Cancel>>,
    menu: RefCell<Option<MenuWindow>>,
    /// A hash of what the editor shows, so that a refresh without a change does not scroll.
    shown: Cell<u64>,
    view: RefCell<Option<View>>,
    edit: RefCell<Option<Edit>>,
    /// Set while the app writes the edit to disk, or asks about it.
    saving: Cell<bool>,
    save_timer: slint::Timer,
    /// The path and the blocks of the diff in the editor, if the user can choose blocks.
    shown_blocks: RefCell<Option<FileBlocks>>,
    commit: RefCell<CommitTab>,
    /// The typed commit message of each repository that was open before.
    drafts: RefCell<HashMap<PathBuf, String>>,
    files: RefCell<FilesTab>,
    log: RefCell<LogPanel>,
    console: ConsolePanel,
    stashes: RefCell<StashTab>,
    merges: RefCell<HashMap<merge_view::Key, Draft>>,
    /// The file with conflicts that the view area shows.
    merging: RefCell<Option<merge_view::Key>>,
    align_timer: slint::Timer,
    /// The last change of each line, while the editor shows it.
    blame: RefCell<Vec<blame::Line>>,
    /// The user asked for the annotations, and did not get them yet.
    blame_asked: Cell<bool>,
}

pub fn run(folder: Option<PathBuf>) {
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(|attributes| {
            let attributes = attributes.with_theme(Some(title_bar(LIGHT.get())));
            match OWNER.get() {
                Some(owner) => attributes.with_owner_window(owner).with_skip_taskbar(true),
                None => attributes,
            }
        })
        .select()
        .unwrap();
    let app = App::new();
    let folder = folder.or_else(|| app.state.borrow().recent.first().cloned());
    app.ui.show().unwrap();
    spawn(app.clone().find_agent());
    spawn({
        let app = app.clone();
        async move {
            let window = shown(&app.ui).await;
            app.connect_editor(window);
            if !win::fits_on_screen(window) {
                app.ui.window().set_maximized(true);
            }
            match folder {
                Some(folder) => app.open(&folder).await,
                None => app.ui.set_notice("Open a folder that is in a Git repository, or clone one.".into()),
            }
        }
    });
    slint::run_event_loop().unwrap();
    app.end_generate();
    app.read_shared();
    app.save_state();
}

impl App {
    fn new() -> Rc<App> {
        let state = state::load();
        // The title bar needs this before the window exists.
        LIGHT.set(is_light(state.theme));
        let app = Rc::new(App {
            ui: Main::new().unwrap(),
            editor: RefCell::default(),
            state: RefCell::new(state),
            git: RefCell::default(),
            reads: Default::default(),
            writing: RefCell::default(),
            agent: RefCell::default(),
            generating: RefCell::default(),
            menu: RefCell::default(),
            shown: Cell::default(),
            view: RefCell::default(),
            edit: RefCell::default(),
            saving: Cell::default(),
            save_timer: slint::Timer::default(),
            shown_blocks: RefCell::default(),
            commit: RefCell::default(),
            drafts: RefCell::default(),
            files: RefCell::default(),
            log: RefCell::default(),
            console: ConsolePanel::default(),
            stashes: RefCell::default(),
            merges: RefCell::default(),
            merging: RefCell::default(),
            align_timer: slint::Timer::default(),
            blame: RefCell::default(),
            blame_asked: Cell::default(),
        });
        let ui = &app.ui;
        let state = app.state.borrow();
        ui.set_window_title("Git Client Lite".into());
        ui.window().set_size(LogicalSize::new(state.width, state.height));
        ui.set_left_width(state.left_width);
        ui.set_log_height(state.log_height);
        ui.set_log_open(state.log_open);
        ui.set_folder_tree(state.folder_tree);
        ui.set_ignore_spaces(state.ignore_spaces);
        ui.set_one_column(state.one_column);
        drop(state);
        ui.follow_theme();
        app.show_recent();
        ui.set_changes(model(vec![]));
        app.connect_commit_tab();
        ui.set_files(model(vec![]));
        app.connect_files_tab();
        ui.set_stashes(model(vec![]));
        app.connect_stash_tab();
        ui.set_branches(model(vec![]));
        ui.set_commit_files(model(vec![]));
        app.connect_log();
        app.connect_branches();
        app.connect_merge_view();
        app.connect_console();
        app.connect_rebase();
        ui.on_next_change(app.handler(|app| app.editor_key(EditorKey::NextChange)));
        ui.on_previous_change(app.handler(|app| app.editor_key(EditorKey::PreviousChange)));
        let this = app.clone();
        ui.on_change_view(move |as_file, ignore_spaces| {
            let app = this.clone();
            spawn(async move {
                if app.settle_edit().await {
                    app.ui.set_view_as_file(as_file);
                    app.ui.set_ignore_spaces(ignore_spaces);
                    app.load_view();
                }
            });
        });
        let this = app.clone();
        ui.on_change_columns(move |one| spawn(this.clone().change_columns(one)));
        ui.on_annotate_changed(app.handler(|app| {
            app.blame_asked.set(true);
            spawn(app.clone().load_blame());
        }));
        ui.on_folder_tree_changed(app.handler(|app| {
            app.update_commit_rows();
            app.update_commit_files();
        }));
        let this = app.clone();
        ui.on_find(move |text, forward| {
            this.editor.borrow().as_ref().is_some_and(|editor| editor.find(&text, forward))
        });

        ui.on_relayout(app.handler(App::place_editor));
        ui.on_refresh(app.handler(App::refresh));
        ui.on_cancel(app.handler(|app| {
            if let Some(cancel) = app.writing.borrow().clone() {
                // This waits for `taskkill`.
                std::thread::spawn(move || cancel.cancel());
            }
        }));
        ui.on_open_folder(app.handler(App::pick_folder));
        ui.on_clone_repository(app.handler(|app| spawn(app.clone().clone_repository())));
        ui.on_create_repository(app.handler(|app| spawn(app.clone().create_repository())));
        let this = app.clone();
        ui.on_open_recent(move |i| this.open_recent(i as usize));
        let this = app.clone();
        ui.on_repo_menu(move |x, y| {
            let idle = this.root().is_some() && this.writing.borrow().is_none();
            let commands = [
                (OPEN, true),
                (CLONE, true),
                (CREATE, true),
                (REMOTES, idle),
                (worktrees::WORKTREES, idle),
                (CREATE_CHECKED, idle && this.can_create_checked()),
                (patches::COPY, idle && this.can_create_checked()),
                (patches::APPLY, idle),
                (patches::APPLY_CLIPBOARD, idle),
                (SETTINGS, true),
            ];
            let mut items: Vec<_> =
                commands.iter().map(|(text, enabled)| MenuItem { enabled: *enabled, ..item(text, "") }).collect();
            items.push(MenuItem { header: true, ..item("Recent", "") });
            let recent = items.len();
            items.extend(this.state.borrow().recent.iter().map(|folder| {
                let name = folder.file_name().unwrap_or(folder.as_os_str());
                item(&name.to_string_lossy(), &display(folder))
            }));
            let about = items.len() + 1;
            items.extend([MenuItem { header: true, ..item("Help", "") }, item("About Git Client Lite", "")]);
            this.menu(x, y, items, false, move |app, i| match commands.get(i) {
                Some((OPEN, _)) => app.pick_folder(),
                Some((CLONE, _)) => spawn(app.clone().clone_repository()),
                Some((CREATE, _)) => spawn(app.clone().create_repository()),
                Some((REMOTES, _)) => spawn(app.clone().manage_remotes()),
                Some((worktrees::WORKTREES, _)) => spawn(app.clone().manage_worktrees()),
                Some((command @ (CREATE_CHECKED | patches::COPY), _)) => {
                    let message = app.ui.get_message();
                    let name = message.lines().next().unwrap_or_default();
                    let name = if name.is_empty() { "changes" } else { name };
                    app.make_patch(patches::Source::Checked, name.into(), command);
                }
                Some((patches::APPLY, _)) => spawn(app.clone().apply_patch()),
                Some((patches::APPLY_CLIPBOARD, _)) => spawn(app.clone().apply_clipboard()),
                Some(_) => spawn(app.clone().settings()),
                None if i == about => spawn(app.clone().about()),
                None => app.open_recent(i - recent),
            });
        });
        app
    }

    /// Makes a callback without parameters.
    fn handler(self: &Rc<Self>, run: impl Fn(&Rc<App>) + 'static) -> impl Fn() + 'static {
        let app = self.clone();
        move || run(&app)
    }

    fn connect_editor(self: &Rc<Self>, window: isize) {
        OWNER.set(Some(window));
        let events = WindowEvents {
            activated: Rc::new(self.handler(App::refresh)),
            deactivated: Rc::new(self.handler(|app| {
                let app = app.clone();
                spawn(async move { app.autosave().await });
            })),
            resized: Rc::new(self.handler(App::place_editor)),
            settings_changed: Rc::new(self.handler(|app| app.apply_theme())),
        };
        win::prepare_main_window(window, events);
        let app = self.clone();
        *self.editor.borrow_mut() = Some(Editor::new(window, Rc::new(move |event| app.editor_event(event))));
        self.color_editor();
        self.place_editor();
    }

    fn editor_event(self: &Rc<Self>, event: EditorEvent) {
        match event {
            EditorEvent::Key(key) => self.editor_key(key),
            EditorEvent::Changed if self.merging.borrow().is_some() => self.result_changed(),
            EditorEvent::Changed => self.edit_changed(),
            EditorEvent::Check { pane, line } => self.choose_block(move |editor| editor.block_at(pane, line)),
            EditorEvent::Menu { pane, x, y } => self.editor_menu(pane, x, y),
            EditorEvent::Revert(line) => spawn(self.clone().revert_block(line)),
            EditorEvent::Button(line) if self.merging.borrow().is_some() => self.block_button(line),
            EditorEvent::Button(line) => {
                let commit = self.blame.borrow().get(line).and_then(|line| line.commit.clone());
                if let Some(commit) = commit {
                    self.show_commit(commit);
                }
            }
        }
    }

    fn editor_key(self: &Rc<Self>, key: EditorKey) {
        // This changes the editor, so do it before the borrow below.
        if key == EditorKey::Space {
            return self.choose_block(Editor::block_at_caret);
        }
        match (key, &*self.editor.borrow()) {
            (EditorKey::Refresh, _) => self.refresh(),
            (EditorKey::Find | EditorKey::Escape, _) => {
                // The keyboard is in the editor, so bring it to the main window first.
                if let Some(owner) = OWNER.get() {
                    win::focus(owner);
                }
                self.ui.invoke_show_find(key == EditorKey::Find);
            }
            (EditorKey::NextChange, Some(editor)) => editor.next_change(),
            (EditorKey::PreviousChange, Some(editor)) => editor.previous_change(),
            (EditorKey::Space, _) | (_, None) => {}
        }
    }

    fn place_editor(self: &Rc<Self>) {
        let ui = &self.ui;
        let real = |value: f32| (value * ui.window().scale_factor()).round() as i32;
        if let Some(editor) = &*self.editor.borrow() {
            let (width, height) = (real(ui.get_area_width()), real(ui.get_area_height()));
            editor.place(real(ui.get_area_x()), real(ui.get_area_y()), width, height);
        }
    }

    /// Changes the colors of all windows, if the theme is another one now.
    fn apply_theme(&self) {
        let light = is_light(self.state.borrow().theme);
        if LIGHT.replace(light) != light {
            PAINTERS.with_borrow_mut(|painters| painters.retain(|paint| paint(Some(light))));
            self.color_editor();
        }
    }

    fn color_editor(&self) {
        if let Some(editor) = &mut *self.editor.borrow_mut() {
            editor.set_colors(Colors::of(LIGHT.get()));
        }
    }

    /// Another window of the app can change these values in the file.
    fn read_shared(&self) {
        let (mut state, file) = (self.state.borrow_mut(), state::load());
        (state.recent, state.combine, state.theme) = (file.recent, file.combine, file.theme);
        (state.changes, state.agent_consent) = (file.changes, file.agent_consent);
    }

    fn open_log(&self) {
        self.ui.set_log_open(true);
        self.ui.set_bottom_tab(0);
    }

    fn save_state(&self) {
        let ui = &self.ui;
        let mut state = self.state.borrow_mut();
        if !ui.window().is_maximized() && !ui.window().is_minimized() {
            let size = ui.window().size().to_logical(ui.window().scale_factor());
            (state.width, state.height) = (size.width, size.height);
        }
        state.left_width = ui.get_left_width();
        state.log_height = ui.get_log_height();
        state.log_open = ui.get_log_open();
        state.folder_tree = ui.get_folder_tree();
        state.ignore_spaces = ui.get_ignore_spaces();
        state.one_column = ui.get_one_column();
        state::save(&state);
    }

    /// The open repository. An action compares it after a question, because another repository can be open then.
    fn root(&self) -> Option<PathBuf> {
        self.git.borrow().as_ref().map(|git| git.root().to_path_buf())
    }

    /// Reads from the repository on a worker thread. Returns nothing if a newer read or repository replaced this one.
    async fn read<T: Send + 'static>(&self, slot: Slot, job: impl FnOnce(&Git) -> T + Send + 'static) -> Option<T> {
        let git = self.git.borrow().clone()?;
        let count = &self.reads[slot as usize];
        count.set(count.get() + 1);
        let current = count.get();
        let result = background(move || job(&git)).await;
        (count.get() == current).then_some(result)
    }

    /// Runs a command that changes the repository, shows its error, and refreshes. Returns true if it succeeded.
    async fn write(
        self: &Rc<Self>,
        title: &str,
        job: impl FnOnce(&Git, &Cancel) -> Result<(), GitError> + Send + 'static,
    ) -> bool {
        let result = self.run_write(title, job).await;
        self.report(title, result).await
    }

    /// Shows the error of `run_write`. Returns true if the command succeeded.
    async fn report(&self, title: &str, result: Option<Result<(), GitError>>) -> bool {
        if let Some(Err(error)) = &result
            && error.output != CANCELED
        {
            self.error(&format!("{title} failed"), &error.to_string()).await;
        }
        matches!(result, Some(Ok(())))
    }

    /// Does the same as `write`, but the caller shows the error. Returns nothing if another command still runs.
    async fn run_write<T: Send + 'static>(
        self: &Rc<Self>,
        title: &str,
        job: impl FnOnce(&Git, &Cancel) -> Result<T, GitError> + Send + 'static,
    ) -> Option<Result<T, GitError>> {
        let git = self.git.borrow().clone()?;
        self.run_in(git, title, job).await
    }

    /// Does the same as `run_write` for another folder, such as the one of a clone.
    async fn run_in<T: Send + 'static>(
        self: &Rc<Self>,
        git: Git,
        title: &str,
        job: impl FnOnce(&Git, &Cancel) -> Result<T, GitError> + Send + 'static,
    ) -> Option<Result<T, GitError>> {
        // The buttons are off during a command, but a menu can still be open.
        if self.writing.borrow().is_some() || !self.settle_edit().await || self.writing.borrow().is_some() {
            return None;
        }
        let cancel = Cancel::default();
        *self.writing.borrow_mut() = Some(cancel.clone());
        self.lock_edit(true);
        // Drop a status that Git reads right now, for the same reason as in `refresh`.
        let status = &self.reads[Slot::Status as usize];
        status.set(status.get() + 1);
        self.ui.set_busy(title.into());
        self.ui.set_can_cancel(matches!(title, "Fetch" | "Pull" | "Push" | "Push Tag" | "Clone" | "Fetch Remote"));
        let (git, running) = self.start_action(&git, title);
        let result = background(move || job(&git, &cancel)).await;
        self.end_action(running, &result);
        *self.writing.borrow_mut() = None;
        self.ui.set_busy("".into());
        // The command can change the file in the editor, so the editor stays locked until the view loads again.
        self.refresh();
        Some(result)
    }

    async fn open(self: &Rc<Self>, folder: &Path) {
        let path = folder.to_path_buf();
        let git = match background(move || Git::open(&path)).await {
            Ok(git) => git,
            Err(error) => {
                let text = match error {
                    OpenError::GitMissing => "Git was not found. Get it from https://git-scm.com/download/win".into(),
                    OpenError::GitTooOld(version) => format!(
                        "Git {version} is too old. This app needs Git 2.34 or later: https://git-scm.com/download/win"
                    ),
                    OpenError::NotARepository(folder) => format!("{} is not in a Git repository.", display(&folder)),
                    OpenError::Refused(output) => format!("Git cannot open {}.\n\n{output}", display(folder)),
                };
                if self.git.borrow().is_some() {
                    self.error("The folder did not open", &text).await;
                } else {
                    self.ui.set_notice(text.into());
                }
                return;
            }
        };
        if !self.settle_edit().await {
            return;
        }
        // A running action must end in the repository where it started.
        if self.writing.borrow().is_some() {
            let text = "A Git command still runs. Open the folder after it ends.";
            return self.error("The folder did not open", text).await;
        }
        self.close_menu();
        self.stop_generate();
        let root = git.root().to_path_buf();
        for read in &self.reads {
            read.set(read.get() + 1);
        }
        if let Some(old) = self.root() {
            self.drafts.borrow_mut().insert(old, self.typed_message());
        }
        let draft = self.drafts.borrow().get(&root).cloned().unwrap_or_default();
        *self.git.borrow_mut() = Some(git);
        self.update_headings();
        self.read_shared();
        self.state.borrow_mut().add_recent(&root);
        self.show_recent();
        self.save_state();
        let name = root.file_name().unwrap_or(root.as_os_str()).to_string_lossy().to_string();
        self.ui.set_window_title(format!("{name} - Git Client Lite").into());
        self.ui.set_repo_name(name.into());
        self.ui.set_has_repo(true);
        *self.view.borrow_mut() = None;
        *self.commit.borrow_mut() = CommitTab::default();
        *self.files.borrow_mut() = FilesTab::default();
        *self.stashes.borrow_mut() = StashTab::default();
        self.update_stash_rows();
        self.ui.set_current_stash(-1);
        self.clear_log();
        self.ui.set_message(draft.into());
        self.ui.set_author("".into());
        self.ui.set_amend(false);
        self.clear_view("Select a file.");
        self.refresh();
    }

    fn open_recent(self: &Rc<Self>, i: usize) {
        let folder = self.state.borrow().recent.get(i).cloned();
        let app = self.clone();
        spawn(async move {
            if let Some(folder) = folder {
                app.open(&folder).await;
            }
        });
    }

    fn pick_folder(self: &Rc<Self>) {
        let app = self.clone();
        spawn(async move {
            let dialog = rfd::AsyncFileDialog::new().set_parent(&app.ui.window().window_handle());
            if let Some(folder) = dialog.pick_folder().await {
                app.open(folder.path()).await;
            }
        });
    }

    fn show_recent(&self) {
        let recent = self.state.borrow().recent.iter().map(|folder| display(folder).into()).collect();
        self.ui.set_recent(model::<SharedString>(recent));
    }

    fn refresh(self: &Rc<Self>) {
        // During a commit, a new file looks like an added file for a moment. A refresh follows each command.
        if self.writing.borrow().is_some() {
            return;
        }
        spawn(self.clone().refresh_files());
        spawn(self.clone().refresh_branches());
        spawn(self.clone().refresh_stashes());
        self.refresh_status();
    }

    /// Saves the edit, and reads the changed files and the view again.
    fn refresh_status(self: &Rc<Self>) {
        spawn(self.clone().load_status());
    }

    async fn load_status(self: Rc<Self>) {
        self.autosave().await;
        // During a commit, a new file looks like an added file for a moment.
        if self.writing.borrow().is_some() {
            return;
        }
        let parts = self.commit.borrow().part_paths();
        let load = move |git: &Git| {
            let status = status::load(git)?;
            // Without a read, the tab keeps its lists. A later write stops with the error.
            let notes = notes::load(git).ok();
            let is_split = |path| notes.as_ref().is_some_and(|notes| notes.lists.is_split(path));
            let is_part = |path| parts.contains(path) || is_split(path);
            let entries = status.entries.iter().filter(|entry| is_part(&entry.path) && entry.kind.has_both_sides());
            // Another program can lock a file. The other files still need their new status.
            let blocks = entries.filter_map(|entry| file_blocks(git, entry).ok());
            let blocks: Vec<_> = blocks.collect();
            Ok::<_, GitError>((status, blocks, notes))
        };
        match self.read(Slot::Status, load).await {
            Some(Ok((status, blocks, notes))) => {
                let notes = notes.unwrap_or_else(|| notes::Notes {
                    sign_off: self.ui.get_sign_off(),
                    lists: self.commit.borrow().lists.clone(),
                    ..Default::default()
                });
                self.ui.set_sign_off(notes.sign_off);
                self.ui.set_branch_name(status.head.as_str().into());
                self.ui.set_ahead(status.ahead as i32);
                self.ui.set_behind(status.behind as i32);
                self.update_commit_tab(status, blocks, notes.lists);
                self.update_file_rows();
                // A file in a commit cannot change.
                if !matches!(*self.view.borrow(), Some(View::Commit { .. })) {
                    self.load_view_now().await;
                }
            }
            Some(Err(error)) if !self.is_edited() => self.clear_view(&error.to_string()),
            _ => {}
        }
    }

    /// Empties the view area, and shows a notice in it.
    fn clear_view(&self, notice: &str) {
        if let Some(editor) = &mut *self.editor.borrow_mut() {
            editor.hide();
        }
        self.shown.set(0);
        self.blame.borrow_mut().clear();
        *self.shown_blocks.borrow_mut() = None;
        *self.edit.borrow_mut() = None;
        self.ui.set_can_annotate(false);
        self.leave_merge();
        self.ui.set_view_title("".into());
        self.ui.set_notice(notice.into());
    }

    /// The user can change the right side of an `editable` diff.
    pub fn show_diff(&self, title: &str, path: &str, diff: &FileDiff, editable: bool, one_column: bool) {
        let none = Side::default();
        match (&diff.old, &diff.new) {
            (Content::Text(left), Content::Text(new)) => {
                let old = one_column.then(|| diff.old_lines.clone());
                self.show_panes(title, path, &[(left, &diff.left), (new, &diff.right)], editable, old);
            }
            (Content::Missing, Content::Text(text)) | (Content::Text(text), Content::Missing) => {
                self.show_panes(title, path, &[(text, &none)], false, None);
            }
            (Content::Missing | Content::Text(_), other) | (other, _) => self.show_notice(title, other),
        }
    }

    pub fn show_file(&self, title: &str, path: &str, content: &Content) {
        match content {
            Content::Text(text) => self.show_panes(title, path, &[(text, &Side::default())], false, None),
            other => self.show_notice(title, other),
        }
    }

    fn show_panes(
        &self,
        title: &str,
        path: &str,
        panes: &[(&String, &Side)],
        editable: bool,
        old: Option<Vec<OldLines>>,
    ) {
        let mut hasher = DefaultHasher::new();
        (title, path, editable, old.is_some()).hash(&mut hasher);
        for (text, side) in panes {
            // "Ignore Spaces" can change only the marks.
            (text, side).hash(&mut hasher);
        }
        let hash = hasher.finish();
        if self.shown.replace(hash) == hash {
            return;
        }
        self.blame.borrow_mut().clear();
        self.leave_merge();
        self.ui.set_view_title(title.into());
        self.ui.set_notice("".into());
        let Some(editor) = &mut *self.editor.borrow_mut() else { return };
        // After a save, the editor already has the text. The caret and Undo stay. Another file can have the same text.
        let same = self.edit.borrow().as_ref().is_some_and(|edit| edit.path == path);
        if editable
            && same
            && editor.is_editable()
            && panes.iter().enumerate().all(|(i, pane)| editor.pane_text(i) == *pane.0)
        {
            let sides: Vec<&Side> = panes.iter().map(|pane| pane.1).collect();
            return editor.realign(&sides, &[], old);
        }
        let panes = panes.iter().enumerate();
        let panes = panes.map(|(i, (text, side))| Pane { text, side, read_only: !editable || i == 0 });
        editor.show(path, &panes.collect::<Vec<_>>(), old);
    }

    fn show_notice(&self, title: &str, content: &Content) {
        self.clear_view(match content {
            Content::Binary => "This is a binary file.",
            Content::TooLarge => "This file is larger than 50 MB.",
            Content::Missing | Content::Text(_) => "This file does not exist.",
        });
        self.ui.set_view_title(title.into());
    }

    /// Shows a menu at a position in the main window. `pick` gets the index in `items`.
    fn menu(
        self: &Rc<Self>,
        x: f32,
        y: f32,
        items: Vec<MenuItem>,
        filter: bool,
        pick: impl Fn(&Rc<App>, usize) + 'static,
    ) {
        self.open_menu(x, y, items, filter, |_, _, _| {}, pick);
    }

    /// Shows a menu with a filter, in which the user can change the stars. `star` gets the index and the new value.
    fn menu_with_stars(
        self: &Rc<Self>,
        x: f32,
        y: f32,
        items: Vec<MenuItem>,
        star: impl Fn(&Rc<App>, usize, bool) + 'static,
        pick: impl Fn(&Rc<App>, usize) + 'static,
    ) {
        self.open_menu(x, y, items, true, star, pick);
    }

    fn open_menu(
        self: &Rc<Self>,
        x: f32,
        y: f32,
        items: Vec<MenuItem>,
        filter: bool,
        star: impl Fn(&Rc<App>, usize, bool) + 'static,
        pick: impl Fn(&Rc<App>, usize) + 'static,
    ) {
        self.close_menu();
        let window = MenuWindow::new().unwrap();
        window.follow_theme();
        window.set_filter(filter);
        window.set_items(model(items.clone()));
        // The position in `items` of each row that the filter shows.
        let rows = Rc::new(RefCell::new((0..items.len()).collect::<Vec<_>>()));
        let items = Rc::new(RefCell::new(items));

        window.on_edited({
            let (window, items, rows) = (window.as_weak(), items.clone(), rows.clone());
            move |text| {
                let (text, items) = (text.to_lowercase(), items.borrow());
                let fits =
                    |item: &MenuItem| text.is_empty() || !item.header && item.text.to_lowercase().contains(&text);
                let found: Vec<usize> = (0..items.len()).filter(|i| fits(&items[*i])).collect();
                let window = window.unwrap();
                window.set_items(model(found.iter().map(|i| items[*i].clone()).collect()));
                window.set_current(if text.is_empty() || found.is_empty() { -1 } else { 0 });
                *rows.borrow_mut() = found;
            }
        });
        window.on_step({
            let (window, items, rows) = (window.as_weak(), items.clone(), rows.clone());
            move |by| {
                let (window, rows, items) = (window.unwrap(), rows.borrow(), items.borrow());
                let mut row = window.get_current() + by;
                while let Some(i) = rows.get(row as usize) {
                    if items[*i].enabled && !items[*i].header {
                        return window.set_current(row);
                    }
                    row += by;
                }
            }
        });
        window.on_dismiss(self.handler(|app| app.close_menu()));
        window.on_change_star({
            let (app, window, items, rows) = (self.clone(), window.as_weak(), items.clone(), rows.clone());
            move |row| {
                let Some(i) = rows.borrow().get(row as usize).copied() else { return };
                // The order stays until the menu opens again.
                let on = items.borrow()[i].star == 1;
                items.borrow_mut()[i].star = if on { 2 } else { 1 };
                window.unwrap().get_items().set_row_data(row as usize, items.borrow()[i].clone());
                star(&app, i, on);
            }
        });
        let app = self.clone();
        window.on_pick(move |row| {
            let Some(i) = rows.borrow().get(row as usize).copied() else { return };
            let enabled = items.borrow()[i].enabled && !items.borrow()[i].header;
            if enabled {
                app.close_menu();
                pick(&app, i);
            }
        });

        if let Some(owner) = OWNER.get() {
            let scale = self.ui.window().scale_factor();
            let real = |value: f32| (value * scale).round() as i32;
            let (width, height) = (real(window.get_menu_width()), real(window.get_menu_height()));
            let (x, y) = win::popup_position(owner, real(x), real(y), width, height);
            window.window().set_position(PhysicalPosition::new(x, y));
        }
        window.show().unwrap();
        window.invoke_start();
        let app = self.clone();
        let menu = window.clone_strong();
        spawn(async move {
            let handle = shown(&menu).await;
            let close = move |app: &Rc<App>| {
                // This arrives late, so another menu can be open already.
                let current = app.menu.borrow().as_ref().and_then(|menu| win::handle(menu.window()));
                if current == Some(handle) {
                    app.close_menu();
                }
            };
            win::watch_popup(handle, Rc::new(app.handler(close)));
        });
        *self.menu.borrow_mut() = Some(window);
    }

    fn close_menu(&self) {
        // Take the menu first, because hiding it can call this again.
        let menu = self.menu.borrow_mut().take();
        if let Some(menu) = menu {
            menu.hide().unwrap();
        }
    }

    /// Asks a question. Returns true if the user selected the action.
    async fn ask(&self, heading: &str, text: &str, action: &str) -> bool {
        self.dialog(heading, text, action, None).await.is_some()
    }

    async fn error(&self, heading: &str, text: &str) {
        self.dialog(heading, text, "", None).await;
    }

    /// Shows a dialog. With `input`, it has a text box with this start text and an error below it.
    /// Returns the text of the box if the user selected the action.
    async fn dialog(&self, heading: &str, text: &str, action: &str, input: Option<(&str, &str)>) -> Option<String> {
        let window = dialog_window(heading, text, action);
        if let Some((value, error)) = input {
            window.set_input(true);
            window.set_value(value.into());
            window.set_error(error.into());
        }
        self.confirm(&window).await.then(|| window.get_value().to_string())
    }

    /// Shows a dialog with an empty text box, and with a checkbox that is on. Returns both if the user selected the
    /// action.
    async fn dialog_with_option(
        &self,
        heading: &str,
        text: &str,
        action: &str,
        option: &str,
    ) -> Option<(String, bool)> {
        let window = dialog_window(heading, text, action);
        window.set_input(true);
        window.set_option(option.into());
        self.confirm(&window).await.then(|| (window.get_value().to_string(), window.get_option_on()))
    }

    async fn confirm(&self, window: &DialogWindow) -> bool {
        self.modal(window, false, |window, reply| window.on_done(move |accepted| reply.send(accepted))).await
    }

    async fn about(self: Rc<Self>) {
        let window = AboutWindow::new().unwrap();
        window.set_version(env!("CARGO_PKG_VERSION").into());
        window.set_license(include_str!("../scintilla-sys/scintilla/License.txt").into());
        self.modal(&window, false, |window, reply| window.on_done(move || reply.send(true))).await;
    }

    /// Shows a window over the main window, and blocks the main window until the reply. A `low` window leaves the view
    /// area visible. `connect` gives the reply to the buttons. If the user closes the window, the reply is the default
    /// value.
    async fn modal<W: Modal, T: Default + 'static>(
        &self,
        window: &W,
        low: bool,
        connect: impl FnOnce(&W, Reply<T>),
    ) -> T {
        window.follow_theme();
        let reply = Reply::new();
        connect(window, reply.clone());
        window.window().on_close_requested({
            let reply = reply.clone();
            move || {
                reply.send(T::default());
                slint::CloseRequestResponse::HideWindow
            }
        });
        let main = self.ui.window();
        let scale = main.scale_factor();
        let (width, height) = window.start_size();
        let (position, outer) = (main.position(), main.size());
        let space = outer.height as i32 - (height * scale) as i32;
        window.window().set_position(PhysicalPosition::new(
            position.x + (outer.width as i32 - (width * scale) as i32) / 2,
            position.y + if low { space } else { space / 2 },
        ));
        window.show().unwrap();
        window.start();
        let owner = OWNER.get();
        if let Some(owner) = owner {
            win::enable(owner, false);
        }
        let answer = reply.receive().await;
        // Enable the main window first. Otherwise Windows activates another program.
        if let Some(owner) = owner {
            win::enable(owner, true);
        }
        window.hide().unwrap();
        answer
    }
}

fn dialog_window(heading: &str, text: &str, action: &str) -> DialogWindow {
    let window = DialogWindow::new().unwrap();
    window.set_heading(heading.into());
    window.set_text(text.into());
    window.set_action(action.into());
    window
}

fn item(text: &str, detail: &str) -> MenuItem {
    MenuItem { text: text.into(), detail: detail.into(), header: false, enabled: true, star: 0 }
}

/// Git writes paths with slashes.
fn display(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\")
}
