use crate::function_repo::{FunctionKey, FunctionRepository};
use crate::py::types::{ArgInput, PyArg, PyFuncRepr};
use crate::runner::python_runner::{PythonRunner, RunnerMessage};
use crate::ui::arguments_panel::show;
use crate::ui::function_selector::render_function_selector;
use crate::ui::output_panel::render_output_panel;
use egui::Ui;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Default, Debug)]
pub(crate) enum GuiState {
    #[default]
    Idle,
    Selected {
        key: FunctionKey,
        argument_inputs: HashMap<String, ArgInput>,
    },
}

#[derive(Default)]
pub(crate) struct App {
    repo: FunctionRepository,
    runner: PythonRunner,
    state: GuiState,
    search_query: String,
    call_result: String,
    call_stdout: Vec<String>,
}

impl App {
    pub(crate) fn new(module_path: impl Into<PathBuf>) -> Self {
        Self {
            repo: FunctionRepository::new(module_path.into()),
            ..Default::default()
        }
    }

    fn execute_selected(&mut self, func: &PyFuncRepr, path: &Path) {
        let GuiState::Selected {
            argument_inputs, ..
        } = &self.state
        else {
            return;
        };

        self.call_result.clear();
        self.call_stdout.clear();

        let parsed_args: Result<Vec<PyArg>, _> = func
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
                arg.spec.parse_input(input)
            })
            .collect();

        match parsed_args {
            Ok(args) => {
                self.runner
                    .execute(func.name.clone(), path.to_path_buf(), args);
            }
            Err(e) => {
                self.call_result = format!("Argument parsing error: {e}");
            }
        }
    }

    fn render_execution_controls(&mut self, ui: &mut Ui, func: &PyFuncRepr, path: &Path) {
        if !matches!(self.state, GuiState::Selected { .. }) {
            return;
        }

        if self.runner.is_running() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Executing...");
                if ui.button("Cancel").clicked() {
                    self.runner.cancel();
                }
            });
        } else if self.runner.is_cancelling() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Cancelling...");
            });
        } else if ui.button("Execute").clicked() {
            self.execute_selected(func, path);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        for msg in self.runner.poll_messages() {
            match msg {
                RunnerMessage::Stdout(line) => self.call_stdout.push(line),
                RunnerMessage::Result(res) => self.call_result = res,
            }
        }
        if self.runner.is_active() {
            ctx.request_repaint();
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading(format!("Found {} functions", self.repo.total_count()));

            let outcome = render_function_selector(
                ui,
                &mut self.repo,
                &self.runner,
                &mut self.state,
                &mut self.search_query,
            );
            if outcome.clear_output {
                self.call_result.clear();
                self.call_stdout.clear();
            }
            ui.separator();

            let selected_info = if let GuiState::Selected { key, .. } = self.state {
                self.repo
                    .get_function(key)
                    .map(|(p, f)| (p.clone(), f.clone()))
            } else {
                None
            };

            if let Some((path, func)) = selected_info {
                if outcome.trigger_immediate_run {
                    self.execute_selected(&func, &path);
                }

                if let GuiState::Selected {
                    argument_inputs, ..
                } = &mut self.state
                {
                    show(ui, &func, argument_inputs);
                }

                self.render_execution_controls(ui, &func, &path);
            } else {
                ui.label("Select a function to get started");
            }

            ui.add_space(10.0);
            render_output_panel(ui, &self.call_stdout, &self.call_result);
        });
    }
}
