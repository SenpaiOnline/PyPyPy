use crate::function_repo::{FunctionKey, FunctionRepository};
use crate::py::filter::PyFuncFilter;
use crate::py::types::{PyArg, PyFuncRepr};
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
        argument_inputs: HashMap<String, String>,
    },
}

#[derive(Default)]
pub(crate) struct App {
    repo: FunctionRepository,
    runner: PythonRunner,
    state: GuiState,
    call_result: String,
    call_stdout: Vec<String>,
}

impl App {
    pub(crate) fn new(module_path: impl Into<PathBuf>, filter: PyFuncFilter) -> Self {
        Self {
            repo: FunctionRepository::new(module_path.into(), filter),
            ..Default::default()
        }
    }

    fn render_execution_controls(&mut self, ui: &mut Ui, func: &PyFuncRepr, path: &Path) {
        let argument_inputs = if let GuiState::Selected {
            argument_inputs, ..
        } = &self.state
        {
            argument_inputs
        } else {
            return;
        };

        if self.runner.is_running() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Executing...");
                if ui.button("Cancel").clicked() {
                    self.runner.cancel();
                }
            });
        } else if ui.button("Execute").clicked() {
            self.call_result.clear();
            self.call_stdout.clear();

            let parsed_args: Result<Vec<PyArg>, _> = func
                .arguments
                .iter()
                .map(|arg| arg.spec.parse(argument_inputs.get(&arg.name).unwrap()))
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
        if self.runner.is_running() {
            ctx.request_repaint();
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading(format!("Found {} functions", self.repo.total_count()));

            let callback = || {
                self.call_result.clear();
                self.call_stdout.clear();
            };
            render_function_selector(ui, &mut self.repo, &self.runner, &mut self.state, callback);
            ui.separator();

            let selected_info = if let GuiState::Selected { key, .. } = self.state {
                self.repo
                    .get_function(key)
                    .map(|(p, f)| (p.clone(), f.clone()))
            } else {
                None
            };

            if let Some((path, func)) = selected_info {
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
