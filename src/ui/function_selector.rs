use crate::app::GuiState;
use crate::function_repo::FunctionRepository;
use crate::runner::python_runner::PythonRunner;
use egui::Ui;
use tracing::debug;

pub(crate) fn render_function_selector(
    ui: &mut Ui,
    repo: &mut FunctionRepository,
    runner: &PythonRunner,
    state: &mut GuiState,
    on_change: impl FnOnce(),
) {
    let mut has_change = false;

    let mut selected_text = "Select a function".to_owned();
    if let GuiState::Selected { key, .. } = state {
        if let Some((_, func)) = repo.get_function(*key) {
            selected_text = func.name.clone();
        }
    }

    ui.horizontal(|ui| {
        egui::ComboBox::from_label("")
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                for (key, (path, func)) in repo.get_all_functions() {
                    let label = format!("{} ({:?})", func.name, path);
                    if ui.selectable_label(false, label).clicked() {
                        has_change = true;
                        *state = GuiState::Selected {
                            key,
                            argument_inputs: func
                                .arguments
                                .iter()
                                .map(|arg| (arg.name.clone(), arg.spec.default_to_string()))
                                .collect(),
                        };
                    }
                }
            });

        if ui.button("🔄").clicked() && !runner.is_running() {
            repo.reload();
            *state = GuiState::Idle;
            debug!("Reloaded python functions");
            has_change = true;
        }
    });

    if has_change {
        on_change();
    }
}
