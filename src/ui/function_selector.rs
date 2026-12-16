use crate::app::GuiState;
use crate::function_repo::FunctionRepository;
use crate::py::types::{ArgInput, PyFuncRepr};
use crate::runner::python_runner::PythonRunner;
use egui::{TextEdit, Ui};
use rfd::FileDialog;
use std::collections::HashMap;
use std::path::Path;
use tracing::debug;

#[derive(Debug, Default)]
pub(crate) struct SelectorOutcome {
    pub(crate) clear_output: bool,
    pub(crate) trigger_immediate_run: bool,
}

pub(crate) fn render_function_selector(
    ui: &mut Ui,
    repo: &mut FunctionRepository,
    runner: &PythonRunner,
    state: &mut GuiState,
    search_query: &mut String,
) -> SelectorOutcome {
    let mut outcome = SelectorOutcome::default();
    let controls_enabled = !runner.is_active();

    ui.horizontal(|ui| {
        ui.label(format!("Target: {}", repo.module_path().display()));
        ui.add_enabled_ui(controls_enabled, |ui| {
            if ui.small_button("Open script...").clicked()
                && let Some(file) = FileDialog::new().add_filter("Python", &["py"]).pick_file()
            {
                repo.set_module_path(file);
                *state = GuiState::Idle;
                outcome.clear_output = true;
            }
            if ui.small_button("Open folder...").clicked()
                && let Some(folder) = FileDialog::new().pick_folder()
            {
                repo.set_module_path(folder);
                *state = GuiState::Idle;
                outcome.clear_output = true;
            }
        });
    });

    let selected_key = match state {
        GuiState::Selected { key, .. } => Some(*key),
        GuiState::Idle => None,
    };

    let selected_text = selected_key
        .and_then(|key| repo.get_function(key))
        .map_or_else(
            || "Select a function".to_owned(),
            |(path, func)| format_function_label(repo, path, func),
        );

    let query_lower = search_query.trim().to_lowercase();

    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("function_selector_combo")
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                for (key, (path, func)) in repo.get_all_functions() {
                    let label = format_function_label(repo, path, func);
                    if !query_lower.is_empty() && !label.to_lowercase().contains(&query_lower) {
                        continue;
                    }
                    let is_selected = selected_key == Some(key);
                    if ui.selectable_label(is_selected, label).clicked() {
                        outcome.clear_output = true;
                        outcome.trigger_immediate_run =
                            controls_enabled && func.is_immediate_run();
                        *state = GuiState::Selected {
                            key,
                            argument_inputs: build_default_inputs(func),
                        };
                    }
                }
            });

        ui.add(
            TextEdit::singleline(search_query)
                .hint_text("Filter...")
                .desired_width(140.0),
        );

        ui.add_enabled_ui(controls_enabled, |ui| {
            if ui.button("🔄").on_hover_text("Reload Python files").clicked() {
                reload_preserving_selection(repo, state);
                debug!("Reloaded python functions");
                outcome.clear_output = true;
            }

            let mut only_decorated = repo.only_decorated();
            if ui
                .checkbox(&mut only_decorated, "Only @exec_task")
                .changed()
            {
                let prev = snapshot_selection(repo, state);
                repo.set_only_decorated(only_decorated);
                restore_selection(repo, state, prev);
            }
        });
    });

    outcome
}

fn format_function_label(repo: &FunctionRepository, path: &Path, func: &PyFuncRepr) -> String {
    let rel = repo.format_relative_path(path);
    let display = func.display_name();
    if display != func.name {
        format!("{display} [{}] ({rel})", func.name)
    } else {
        format!("{} ({rel})", func.name)
    }
}

fn build_default_inputs(func: &PyFuncRepr) -> HashMap<String, ArgInput> {
    func.arguments
        .iter()
        .map(|arg| (arg.name.clone(), ArgInput::from_spec(&arg.spec)))
        .collect()
}

type SelectionSnapshot = (std::path::PathBuf, String, HashMap<String, ArgInput>);

fn snapshot_selection(repo: &FunctionRepository, state: &GuiState) -> Option<SelectionSnapshot> {
    let GuiState::Selected {
        key,
        argument_inputs,
    } = state
    else {
        return None;
    };
    let (path, func) = repo.get_function(*key)?;
    Some((path.clone(), func.name.clone(), argument_inputs.clone()))
}

fn reload_preserving_selection(repo: &mut FunctionRepository, state: &mut GuiState) {
    let prev = snapshot_selection(repo, state);
    repo.reload();
    restore_selection(repo, state, prev);
}

fn restore_selection(
    repo: &FunctionRepository,
    state: &mut GuiState,
    prev: Option<SelectionSnapshot>,
) {
    if let Some((path, name, mut old_inputs)) = prev
        && let Some(new_key) = repo.find_by_identity(&path, &name)
        && let Some((_, new_func)) = repo.get_function(new_key)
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
        *state = GuiState::Selected {
            key: new_key,
            argument_inputs: merged,
        };
    } else {
        *state = GuiState::Idle;
    }
}
