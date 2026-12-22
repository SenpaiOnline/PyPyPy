use crate::blocking::spawn_blocking;
use crate::function_repo::{
    FunctionKey, FunctionRepository, RepoSnapshot, scan_target, scan_with_mode,
};
use crate::py::types::{ArgInput, PyArg, PyFuncRepr};
use crate::runner::python_runner::{PythonRunner, RunnerMessage};
use crate::ui::arguments_panel::view_arguments_panel;
use crate::ui::function_selector::view_function_sidebar;
use crate::ui::output_buffer::{AppendOutcome, OutputBuffer};
use crate::ui::output_panel::view_output_panel;
use crate::ui::style;
use crate::ui::toolbar::view_toolbar;
use iced::widget::{button, column, container, row, space, text, text_editor};
use iced::{Alignment, Element, Length, Subscription, Task, Theme};
use rfd::AsyncFileDialog;
use std::collections::HashMap;
use std::env;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tracing::debug;

#[derive(Default, Debug)]
pub(crate) enum GuiState {
    #[default]
    Idle,
    Selected {
        key: FunctionKey,
        argument_inputs: HashMap<String, ArgInput>,
    },
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    PickTargetScript,
    PickTargetFolder,
    TargetChosen(Option<PathBuf>),
    ReloadFunctions,
    ToggleOnlyDecorated(bool),
    DiscoveryFinished {
        id: u64,
        snapshot: RepoSnapshot,
        is_new_target: bool,
    },
    SearchChanged(String),
    SelectFunction(FunctionKey),
    ArgTextChanged { name: String, value: String },
    ArgBoolToggled { name: String, value: bool },
    ArgNoneToggled { name: String, is_none: bool },
    BrowseArgFile(String),
    BrowseArgFolder(String),
    ArgPathPicked { name: String, path: Option<PathBuf> },
    ResetArgDefaults,
    Execute,
    Cancel,
    RunnerTick,
    StdoutEditorAction(text_editor::Action),
    ResultEditorAction(text_editor::Action),
    CopyOutput,
    CopyResult,
    ClearOutput,
    ThemeSelected(Theme),
}

pub(crate) struct App {
    repo: FunctionRepository,
    runner: PythonRunner,
    state: GuiState,
    is_discovering: bool,
    discovery_id: u64,
    search_query: String,
    stdout_buf: OutputBuffer,
    stdout_editor: text_editor::Content,
    result_raw: String,
    result_editor: text_editor::Content,
    themes: Vec<Theme>,
    theme: Theme,
}

impl App {
    pub(crate) fn boot(initial_path: Option<PathBuf>) -> (Self, Task<Message>) {
        let mut app = Self {
            repo: FunctionRepository::default(),
            runner: PythonRunner::default(),
            state: GuiState::Idle,
            is_discovering: false,
            discovery_id: 0,
            search_query: String::new(),
            stdout_buf: OutputBuffer::default(),
            stdout_editor: text_editor::Content::new(),
            result_raw: String::new(),
            result_editor: text_editor::Content::new(),
            themes: style::available_themes(),
            theme: style::default_theme(),
        };

        if let Some(path) = initial_path {
            let task = app.start_discovery(path, None);
            (app, task)
        } else {
            let start_dir = env::current_dir().ok();
            (app, pick_folder_task(start_dir))
        }
    }

    pub(crate) fn title(&self) -> String {
        if self.repo.has_target() {
            format!("Py.Py.Py — {}", self.repo.module_path().display())
        } else {
            "Py.Py.Py".to_owned()
        }
    }

    pub(crate) fn theme(&self) -> Theme {
        self.theme.clone()
    }

    pub(crate) fn subscription(&self) -> Subscription<Message> {
        if self.runner.is_active() {
            iced::time::every(Duration::from_millis(25)).map(|_| Message::RunnerTick)
        } else {
            Subscription::none()
        }
    }

    pub(crate) fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::PickTargetScript => {
                if self.runner.is_active() {
                    return Task::none();
                }
                let start_dir = self.dialog_start_dir();
                Task::perform(
                    async move {
                        let mut dlg = AsyncFileDialog::new().add_filter("Python", &["py"]);
                        if let Some(dir) = start_dir {
                            dlg = dlg.set_directory(dir);
                        }
                        dlg.pick_file().await.map(|h| h.path().to_path_buf())
                    },
                    Message::TargetChosen,
                )
            }
            Message::PickTargetFolder => {
                if self.runner.is_active() {
                    return Task::none();
                }
                pick_folder_task(self.dialog_start_dir())
            }
            Message::TargetChosen(Some(path)) => {
                if !self.runner.is_active() {
                    return self.start_discovery(path, None);
                }
                Task::none()
            }
            Message::TargetChosen(None) => Task::none(),
            Message::ReloadFunctions => {
                if !self.runner.is_active() && !self.is_discovering && self.repo.has_target() {
                    self.clear_outputs();
                    let path = self.repo.module_path().to_path_buf();
                    let mode = self.repo.only_decorated();
                    return self.start_discovery(path, Some(mode));
                }
                Task::none()
            }
            Message::ToggleOnlyDecorated(only_decorated) => {
                if !self.runner.is_active() && !self.is_discovering && self.repo.has_target() {
                    let path = self.repo.module_path().to_path_buf();
                    return self.start_discovery(path, Some(only_decorated));
                }
                Task::none()
            }
            Message::DiscoveryFinished {
                id,
                snapshot,
                is_new_target,
            } => {
                if id != self.discovery_id {
                    return Task::none();
                }
                self.is_discovering = false;
                if is_new_target {
                    self.repo.apply_snapshot(snapshot);
                    if self.repo.total_count() == 1
                        && let Some((key, (_, func))) = self.repo.get_all_functions().next()
                    {
                        self.state = GuiState::Selected {
                            key,
                            argument_inputs: build_default_inputs(func),
                        };
                    } else {
                        self.state = GuiState::Idle;
                    }
                } else {
                    let prev = self.snapshot_selection();
                    self.repo.apply_snapshot(snapshot);
                    self.restore_selection(prev);
                    debug!("Reloaded python functions");
                }
                Task::none()
            }
            Message::SearchChanged(query) => {
                self.search_query = query;
                Task::none()
            }
            Message::SelectFunction(key) => {
                if let Some((path, func)) = self.repo.get_function(key) {
                    let path = path.clone();
                    let func = func.clone();
                    self.state = GuiState::Selected {
                        key,
                        argument_inputs: build_default_inputs(&func),
                    };
                    self.clear_outputs();
                    if !self.runner.is_active() && !self.is_discovering && func.is_immediate_run() {
                        self.execute_function(&func, &path);
                    }
                }
                Task::none()
            }
            Message::ArgTextChanged { name, value } => {
                if let GuiState::Selected {
                    argument_inputs, ..
                } = &mut self.state
                    && let Some(entry) = argument_inputs.get_mut(&name)
                {
                    entry.text = value;
                }
                Task::none()
            }
            Message::ArgBoolToggled { name, value } => {
                if let GuiState::Selected {
                    argument_inputs, ..
                } = &mut self.state
                    && let Some(entry) = argument_inputs.get_mut(&name)
                {
                    entry.text = value.to_string();
                }
                Task::none()
            }
            Message::ArgNoneToggled { name, is_none } => {
                if let GuiState::Selected {
                    argument_inputs, ..
                } = &mut self.state
                    && let Some(entry) = argument_inputs.get_mut(&name)
                {
                    entry.is_none = is_none;
                }
                Task::none()
            }
            Message::BrowseArgFile(name) => {
                let start_dir = self.dialog_start_dir();
                Task::perform(
                    async move {
                        let mut dlg = AsyncFileDialog::new();
                        if let Some(dir) = start_dir {
                            dlg = dlg.set_directory(dir);
                        }
                        let path = dlg.pick_file().await.map(|h| h.path().to_path_buf());
                        (name, path)
                    },
                    |(name, path)| Message::ArgPathPicked { name, path },
                )
            }
            Message::BrowseArgFolder(name) => {
                let start_dir = self.dialog_start_dir();
                Task::perform(
                    async move {
                        let mut dlg = AsyncFileDialog::new();
                        if let Some(dir) = start_dir {
                            dlg = dlg.set_directory(dir);
                        }
                        let path = dlg.pick_folder().await.map(|h| h.path().to_path_buf());
                        (name, path)
                    },
                    |(name, path)| Message::ArgPathPicked { name, path },
                )
            }
            Message::ArgPathPicked {
                name,
                path: Some(path),
            } => {
                if let GuiState::Selected {
                    argument_inputs, ..
                } = &mut self.state
                    && let Some(entry) = argument_inputs.get_mut(&name)
                {
                    entry.text = path.to_string_lossy().into_owned();
                }
                Task::none()
            }
            Message::ArgPathPicked { path: None, .. } => Task::none(),
            Message::ResetArgDefaults => {
                if let GuiState::Selected {
                    key,
                    argument_inputs,
                } = &mut self.state
                    && let Some((_, func)) = self.repo.get_function(*key)
                {
                    *argument_inputs = build_default_inputs(func);
                }
                Task::none()
            }
            Message::Execute => {
                if !self.runner.is_active()
                    && !self.is_discovering
                    && let GuiState::Selected { key, .. } = &self.state
                    && let Some((path, func)) = self.repo.get_function(*key)
                {
                    let path = path.clone();
                    let func = func.clone();
                    self.execute_function(&func, &path);
                }
                Task::none()
            }
            Message::Cancel => {
                self.runner.cancel();
                Task::none()
            }
            Message::RunnerTick => {
                let mut coalesced_stdout = String::new();
                for msg in self.runner.poll_messages() {
                    match msg {
                        RunnerMessage::Stdout(chunk) => coalesced_stdout.push_str(&chunk),
                        RunnerMessage::Result(res) => {
                            if !coalesced_stdout.is_empty() {
                                self.append_stdout(mem::take(&mut coalesced_stdout));
                            }
                            self.set_result(res);
                        }
                    }
                }
                if !coalesced_stdout.is_empty() {
                    self.append_stdout(coalesced_stdout);
                }
                Task::none()
            }
            Message::StdoutEditorAction(action) => {
                if !action.is_edit() {
                    self.stdout_editor.perform(action);
                }
                Task::none()
            }
            Message::ResultEditorAction(action) => {
                if !action.is_edit() {
                    self.result_editor.perform(action);
                }
                Task::none()
            }
            Message::CopyOutput => iced::clipboard::write(self.stdout_buf.as_str().to_owned()),
            Message::CopyResult => iced::clipboard::write(self.result_raw.clone()),
            Message::ClearOutput => {
                self.clear_outputs();
                Task::none()
            }
            Message::ThemeSelected(theme) => {
                self.theme = theme;
                Task::none()
            }
        }
    }

    pub(crate) fn view(&self) -> Element<'_, Message> {
        let toolbar = view_toolbar(
            &self.repo,
            &self.runner,
            self.is_discovering,
            &self.themes,
            &self.theme,
        );

        let body: Element<'_, Message> = if !self.repo.has_target() {
            self.view_empty_target()
        } else {
            let sidebar = view_function_sidebar(
                &self.repo,
                &self.state,
                &self.search_query,
                self.is_discovering,
            );
            let workspace = self.view_workspace();
            row![sidebar, workspace]
                .spacing(12)
                .height(Length::Fill)
                .into()
        };

        container(column![toolbar, body].spacing(12).height(Length::Fill))
            .padding(14)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_empty_target(&self) -> Element<'_, Message> {
        let card = container(
            column![
                text("Open a Python script or project folder")
                    .size(19)
                    .font(style::SEMIBOLD),
                text("Select any standalone .py file or directory to inspect and run its functions.")
                    .size(13.5)
                    .style(style::muted_text),
                row![
                    button(text("Open Script").size(13.5).font(style::SEMIBOLD))
                        .style(style::primary_action)
                        .padding([8, 18])
                        .on_press(Message::PickTargetScript),
                    button(text("Open Folder").size(13.5))
                        .style(style::toolbar_button)
                        .padding([8, 18])
                        .on_press(Message::PickTargetFolder),
                ]
                .spacing(10),
            ]
            .spacing(14)
            .align_x(Alignment::Center),
        )
        .padding(32)
        .style(style::panel_card);

        container(card)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
    }

    fn view_workspace(&self) -> Element<'_, Message> {
        let GuiState::Selected {
            key,
            argument_inputs,
        } = &self.state
        else {
            return container(
                text("Select a function from the sidebar to configure arguments and run it.")
                    .size(14)
                    .style(style::muted_text),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(style::panel_card)
            .into();
        };

        let Some((path, func)) = self.repo.get_function(*key) else {
            return container(
                text("Selected function is no longer available.")
                    .size(14)
                    .style(style::muted_text),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(style::panel_card)
            .into();
        };

        let header = self.view_selected_header(path, func);
        let output_area = view_output_panel(
            &self.stdout_buf,
            &self.stdout_editor,
            &self.result_raw,
            &self.result_editor,
        );

        let mut workspace_col = column![header].spacing(12);
        if let Some(args_card) =
            view_arguments_panel(func, argument_inputs, self.runner.is_active())
        {
            workspace_col = workspace_col.push(args_card);
        }
        workspace_col
            .push(output_area)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_selected_header<'a>(
        &'a self,
        path: &'a Path,
        func: &'a PyFuncRepr,
    ) -> Element<'a, Message> {
        let rel_path = self.repo.format_relative_path(path);
        let title_label = func.display_name().to_owned();
        let param_summary = match func.arguments.len() {
            0 => "no parameters".to_owned(),
            1 => "1 parameter".to_owned(),
            n => format!("{n} parameters"),
        };
        let subtitle = if func.display_name() != func.name {
            format!("def {}()  ·  {rel_path}  ·  {param_summary}", func.name)
        } else {
            format!("{rel_path}  ·  {param_summary}")
        };

        let action_controls: Element<'_, Message> = if self.runner.is_running() {
            row![
                text("Running...").size(13).style(style::muted_text),
                button(text("Cancel").size(13).font(style::SEMIBOLD))
                    .style(style::danger_action)
                    .padding([7, 16])
                    .on_press(Message::Cancel),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
        } else if self.runner.is_cancelling() {
            text("Cancelling...")
                .size(13)
                .style(style::muted_text)
                .into()
        } else {
            button(text("▶  Execute").size(13.5).font(style::SEMIBOLD))
                .style(style::primary_action)
                .padding([8, 20])
                .on_press_maybe((!self.is_discovering).then_some(Message::Execute))
                .into()
        };

        container(
            row![
                column![
                    text(title_label).size(17).font(style::SEMIBOLD),
                    text(subtitle)
                        .size(12)
                        .font(style::MONO_MEDIUM)
                        .style(style::muted_text),
                ]
                .spacing(3),
                space::horizontal(),
                action_controls,
            ]
            .align_y(Alignment::Center),
        )
        .padding([12, 16])
        .width(Length::Fill)
        .style(style::panel_card)
        .into()
    }

    fn start_discovery(&mut self, path: PathBuf, explicit_mode: Option<bool>) -> Task<Message> {
        self.discovery_id = self.discovery_id.wrapping_add(1);
        let id = self.discovery_id;
        self.is_discovering = true;
        let is_new_target = explicit_mode.is_none();

        if is_new_target {
            self.repo.begin_target_scan(path.clone());
            self.state = GuiState::Idle;
            self.clear_outputs();
        }

        Task::perform(
            spawn_blocking(move || match explicit_mode {
                None => scan_target(path),
                Some(only_decorated) => scan_with_mode(path, only_decorated),
            }),
            move |snapshot| Message::DiscoveryFinished {
                id,
                snapshot,
                is_new_target,
            },
        )
    }

    fn dialog_start_dir(&self) -> Option<PathBuf> {
        if self.repo.has_target() {
            let p = self.repo.module_path();
            if p.is_dir() {
                return Some(p.to_path_buf());
            }
            if let Some(parent) = p.parent() {
                return Some(parent.to_path_buf());
            }
        }
        env::current_dir().ok()
    }

    fn execute_function(&mut self, func: &PyFuncRepr, path: &Path) {
        if !matches!(self.state, GuiState::Selected { .. }) {
            return;
        }
        self.clear_outputs();

        let GuiState::Selected {
            argument_inputs, ..
        } = &self.state
        else {
            return;
        };

        let parsed_args: Result<Vec<PyArg>, String> = func
            .arguments
            .iter()
            .map(|arg| {
                let fallback;
                let input = match argument_inputs.get(&arg.name) {
                    Some(existing) => existing,
                    None => {
                        fallback = ArgInput::from_spec(&arg.spec);
                        &fallback
                    }
                };
                arg.spec
                    .parse_input(input)
                    .map_err(|e| format!("'{}': {e}", arg.name))
            })
            .collect();

        match parsed_args {
            Ok(args) => {
                self.runner
                    .execute(func.name.clone(), path.to_path_buf(), args);
            }
            Err(e) => {
                self.set_result(format!("Argument parsing error: {e}"));
            }
        }
    }

    fn append_stdout(&mut self, chunk: String) {
        match self.stdout_buf.push(&chunk) {
            AppendOutcome::NoChange => {}
            AppendOutcome::Appended => {
                self.stdout_editor
                    .perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
                self.stdout_editor.perform(text_editor::Action::Edit(
                    text_editor::Edit::Paste(Arc::new(chunk)),
                ));
            }
            AppendOutcome::Compacted => {
                self.stdout_editor = text_editor::Content::with_text(self.stdout_buf.as_str());
                self.stdout_editor
                    .perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
            }
        }
    }

    fn set_result(&mut self, res: String) {
        self.result_editor = text_editor::Content::with_text(&res);
        self.result_raw = res;
    }

    fn clear_outputs(&mut self) {
        self.stdout_buf.clear();
        self.stdout_editor = text_editor::Content::new();
        self.result_raw.clear();
        self.result_editor = text_editor::Content::new();
    }

    fn snapshot_selection(&self) -> Option<SelectionSnapshot> {
        let GuiState::Selected {
            key,
            argument_inputs,
        } = &self.state
        else {
            return None;
        };
        let (path, func) = self.repo.get_function(*key)?;
        Some((path.clone(), func.name.clone(), argument_inputs.clone()))
    }

    fn restore_selection(&mut self, prev: Option<SelectionSnapshot>) {
        if let Some((path, name, mut old_inputs)) = prev
            && let Some(new_key) = self.repo.find_by_identity(&path, &name)
            && let Some((_, new_func)) = self.repo.get_function(new_key)
        {
            let merged = new_func
                .arguments
                .iter()
                .map(|arg| {
                    let val = old_inputs
                        .remove(&arg.name)
                        .unwrap_or_else(|| ArgInput::from_spec(&arg.spec));
                    (arg.name.clone(), val)
                })
                .collect();
            self.state = GuiState::Selected {
                key: new_key,
                argument_inputs: merged,
            };
        } else {
            self.state = GuiState::Idle;
        }
    }
}

type SelectionSnapshot = (PathBuf, String, HashMap<String, ArgInput>);

fn build_default_inputs(func: &PyFuncRepr) -> HashMap<String, ArgInput> {
    func.arguments
        .iter()
        .map(|arg| (arg.name.clone(), ArgInput::from_spec(&arg.spec)))
        .collect()
}

fn pick_folder_task(start_dir: Option<PathBuf>) -> Task<Message> {
    Task::perform(
        async move {
            let mut dlg = AsyncFileDialog::new();
            if let Some(dir) = start_dir {
                dlg = dlg.set_directory(dir);
            }
            dlg.pick_folder().await.map(|h| h.path().to_path_buf())
        },
        Message::TargetChosen,
    )
}
