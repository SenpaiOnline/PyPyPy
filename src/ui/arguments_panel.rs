use crate::py::types::{Argument, PyArgumentSpec, PyFuncRepr};
use egui::Ui;
use num_bigint::BigInt;
use rfd::FileDialog;
use std::collections::HashMap;
use std::path::PathBuf;

pub(crate) fn show(ui: &mut Ui, func: &PyFuncRepr, argument_inputs: &mut HashMap<String, String>) {
    ui.group(|ui| {
        ui.heading("Arguments:");
        for arg in &func.arguments {
            let input_value = argument_inputs.get_mut(&arg.name).unwrap();
            render_argument_input(ui, arg, input_value);
        }
    });
}

fn render_argument_input(ui: &mut Ui, arg: &Argument, input: &mut String) {
    ui.horizontal(|ui| {
        ui.label(format!("{}: {}", arg.name, arg.spec));
        match &arg.spec {
            PyArgumentSpec::Int(dv) => handle_int_input(ui, input, dv),
            PyArgumentSpec::Str(dv) => handle_str_input(ui, input, dv),
            PyArgumentSpec::Bool(dv) => handle_bool_input(ui, input, dv),
            PyArgumentSpec::Float(dv) => handle_float_input(ui, input, dv),
            PyArgumentSpec::Complex(dv) => handle_complex_number_input(ui, input, dv),
            PyArgumentSpec::FilePath(dv) => handle_filepath_input(ui, input, dv),
            PyArgumentSpec::DirPath(dv) => handle_dirpath_input(ui, input, dv),
            PyArgumentSpec::List(dv) => handle_list_input(ui, input, dv),
            PyArgumentSpec::Bytes(dv) => handle_bytes_input(ui, input, dv),
            PyArgumentSpec::Dynamic | PyArgumentSpec::UserDefinedType(_) => {
                handle_dynamic_input(ui, input)
            }
        }
    });
}

fn handle_int_input(ui: &mut Ui, input: &mut String, default_val: &Option<BigInt>) {
    if input.is_empty() {
        if let Some(val) = default_val {
            *input = val.to_string();
        }
    }
    ui.text_edit_singleline(input);
}

fn handle_str_input(ui: &mut Ui, input: &mut String, default_val: &Option<String>) {
    if input.is_empty() {
        if let Some(val) = default_val {
            *input = val.clone();
        }
    }
    ui.text_edit_singleline(input);
}

fn handle_bool_input(ui: &mut Ui, input: &mut String, _default_val: &Option<bool>) {
    let mut checked = input.parse().unwrap_or(false);
    if ui.checkbox(&mut checked, "").changed() {
        *input = checked.to_string();
    }
}

fn handle_float_input(ui: &mut Ui, input: &mut String, default_val: &Option<f64>) {
    if input.is_empty() {
        if let Some(val) = default_val {
            *input = val.to_string();
        }
    }
    ui.text_edit_singleline(input);
}

fn handle_complex_number_input(ui: &mut Ui, input: &mut String, default_val: &Option<(f64, f64)>) {
    if input.is_empty() {
        if let Some((real, imag)) = default_val {
            *input = format!("{real},{imag}");
        }
    }
    ui.text_edit_singleline(input);
}

fn handle_filepath_input(ui: &mut Ui, input: &mut String, default_val: &Option<PathBuf>) {
    if input.is_empty() {
        if let Some(path) = default_val {
            *input = path.to_string_lossy().into_owned();
        }
    }
    if ui.button("Select file...").clicked() {
        if let Some(path) = FileDialog::new().pick_file() {
            *input = path.to_string_lossy().into_owned();
        }
    }
    ui.label(input.as_str());
}

fn handle_dirpath_input(ui: &mut Ui, input: &mut String, default_val: &Option<PathBuf>) {
    if input.is_empty() {
        if let Some(path) = default_val {
            *input = path.to_string_lossy().into_owned();
        }
    }
    if ui.button("Select directory...").clicked() {
        if let Some(path) = FileDialog::new().pick_folder() {
            *input = path.to_string_lossy().into_owned();
        }
    }
    ui.label(input.as_str());
}

fn handle_list_input(ui: &mut Ui, input: &mut String, default_val: &Option<Vec<PyArgumentSpec>>) {
    if input.is_empty() {
        if let Some(list) = default_val {
            *input = list
                .iter()
                .map(|x| format!("{x:?}"))
                .collect::<Vec<_>>()
                .join(",");
        }
    }
    ui.text_edit_singleline(input);
}

fn handle_bytes_input(ui: &mut Ui, input: &mut String, default_val: &Option<Vec<u8>>) {
    if input.is_empty() {
        if let Some(bytes) = default_val {
            *input = hex::encode(bytes);
        }
    }
    ui.text_edit_singleline(input);
}

fn handle_dynamic_input(ui: &mut Ui, input: &mut String) {
    ui.text_edit_singleline(input);
}
