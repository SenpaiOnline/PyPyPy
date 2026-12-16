use crate::py::types::{ArgInput, PyArgumentSpec, PyFuncRepr};
use egui::{Grid, TextEdit, Ui};
use rfd::FileDialog;
use std::collections::HashMap;

pub(crate) fn show(
    ui: &mut Ui,
    func: &PyFuncRepr,
    argument_inputs: &mut HashMap<String, ArgInput>,
) {
    if func.arguments.is_empty() {
        return;
    }

    ui.group(|ui| {
        ui.horizontal(|ui| {
            ui.heading("Arguments:");
            if ui.small_button("Reset defaults").clicked() {
                for arg in &func.arguments {
                    argument_inputs.insert(arg.name.clone(), ArgInput::from_spec(&arg.spec));
                }
            }
        });

        Grid::new("arguments_grid")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .striped(true)
            .show(ui, |ui| {
                for arg in &func.arguments {
                    let input = argument_inputs
                        .entry(arg.name.clone())
                        .or_insert_with(|| ArgInput::from_spec(&arg.spec));
                    ui.label(format!("{}: {}", arg.name, arg.spec));
                    render_spec_widget(ui, &arg.spec, input);
                    ui.end_row();
                }
            });
    });
}

fn render_spec_widget(ui: &mut Ui, spec: &PyArgumentSpec, input: &mut ArgInput) {
    match spec {
        PyArgumentSpec::Optional { inner, .. } => {
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!input.is_none, |ui| {
                    render_spec_widget(ui, inner, input);
                });
                ui.checkbox(&mut input.is_none, "None");
            });
        }
        PyArgumentSpec::Bool(_) => {
            let mut checked = input.text.trim().parse().unwrap_or(false);
            if ui.checkbox(&mut checked, "").changed() {
                input.text = checked.to_string();
            }
        }
        PyArgumentSpec::FilePath(_) | PyArgumentSpec::PathlibPath(_) => {
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut input.text);
                if ui.button("Select file...").clicked()
                    && let Some(path) = FileDialog::new().pick_file()
                {
                    input.text = path.to_string_lossy().into_owned();
                }
            });
        }
        PyArgumentSpec::DirPath(_) => {
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut input.text);
                if ui.button("Select folder...").clicked()
                    && let Some(path) = FileDialog::new().pick_folder()
                {
                    input.text = path.to_string_lossy().into_owned();
                }
            });
        }
        PyArgumentSpec::Complex(_) => {
            ui.add(TextEdit::singleline(&mut input.text).hint_text("real, imag"));
        }
        PyArgumentSpec::Bytes(_) => {
            ui.add(TextEdit::singleline(&mut input.text).hint_text("hex bytes"));
        }
        PyArgumentSpec::List { .. } => {
            ui.add(TextEdit::singleline(&mut input.text).hint_text("comma-separated items"));
        }
        PyArgumentSpec::Int(_)
        | PyArgumentSpec::Float(_)
        | PyArgumentSpec::Str(_)
        | PyArgumentSpec::Dynamic
        | PyArgumentSpec::UserDefinedType { .. } => {
            ui.text_edit_singleline(&mut input.text);
        }
    }
}
