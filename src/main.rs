mod py;
mod args;

use crate::args::Args;
use crate::py::filter::PyFuncFilter;
use crate::py::types::{Argument, PyFuncRepr, PyType};
use clap::Parser;
use eframe::egui;
use eframe::egui::WidgetText;
use pyo3::types::{PyAnyMethods, PyTuple};
use pyo3::{IntoPyObjectExt, PyResult, Python};
use rfd::FileDialog;
use std::path::{Path, PathBuf};
use egui::Ui;
use num_bigint::BigInt;
use tracing::level_filters::LevelFilter;
use tracing::{debug, error};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::EnvFilter;

#[derive(Default)]
struct PyFunctionExecutor {
    functions: Vec<(PathBuf, Vec<PyFuncRepr>)>,
    module_path: PathBuf,
    selected_function: Option<(usize, usize)>,
    argument_inputs: Vec<String>,
    /*is_running: AtomicBool,
    stdout_sender: Option<Sender<String>>,
    stdout_receiver: Option<Receiver<String>>,*/
    call_result: Option<String>,
    call_stdout: Option<String>,
}

impl PyFunctionExecutor {
    fn new(functions: Vec<(PathBuf, Vec<PyFuncRepr>)>, module_path: PathBuf) -> Self {
        /*let (stdout_sender, stdout_receiver) = mpsc::channel();*/
        Self {
            functions,
            module_path,
            /*stdout_sender: Some(stdout_sender),
            stdout_receiver: Some(stdout_receiver),*/
            ..Default::default()
        }
    }

    fn execute_python_function(&mut self, func: &PyFuncRepr, absolute_module_path: impl AsRef<Path>) {
        let result = Python::with_gil(|py| -> PyResult<()> {
            let sys = py.import("sys")?;
            let io = py.import("io")?;
            let importlib_util = py.import("importlib.util")?;

            let string_io = io.getattr("StringIO")?.call0()?;
            let original_stdout = sys.getattr("stdout")?;
            sys.setattr("stdout", &string_io)?;

            let spec = importlib_util
                .getattr("spec_from_file_location")?
                .call1(("", absolute_module_path.as_ref()))?;
            let module = importlib_util
                .getattr("module_from_spec")?
                .call1((&spec,))?;
            // sys.getattr("modules")?.set_item(spec.getattr("name")?, &module)?;
            spec.getattr("loader")?.call_method1("exec_module", (&module,))?;

            let py_args: Vec<_> = self.argument_inputs
                .iter()
                .map(|input| input.into_py_any(py))
                .collect::<Result<_, _>>()?;

            let py_func = module.getattr(&func.name)?;
            let call_result = if py_args.is_empty() {
                py_func.call0()?
            } else {
                py_func.call1(PyTuple::new(py, py_args)?)?
            };

            sys.setattr("stdout", original_stdout)?;
            let captured_output = string_io.call_method0("getvalue")?.extract::<String>()?;
            self.call_result = Some(call_result.to_string());

            let captured_output = captured_output.trim_end();
            if !captured_output.is_empty() {
                self.call_stdout = Some(captured_output.to_owned());
            }

            Ok(())
        });

        if let Err(err) = result {
            error!("{err}");
            self.call_result = Some(err.to_string());
        }
    }

    fn render_argument_input(&mut self, ui: &mut egui::Ui, arg: &Argument, idx: usize) {
        ui.horizontal(|ui| {
            ui.label(format!("{}: {}", arg.name, arg.typed_value));

            match &arg.typed_value {
                PyType::Int(default_val) => {
                    self.handle_int_input(ui, idx, default_val);
                }
                PyType::Str(default_val) => {
                    self.handle_str_input(ui, idx, default_val);
                }
                PyType::Bool(default_val) => {
                    self.handle_bool_input(ui, idx, default_val);
                }
                PyType::Float(default_val) => {
                    self.handle_float_input(ui, idx, default_val);
                }
                PyType::Complex(default_val) => {
                    self.handle_complex_number_input(ui, idx, default_val);
                }
                PyType::FilePath(default_val) => {
                    self.handle_filepath_input(ui, idx, default_val);
                }
                PyType::DirPath(default_val) => {
                    self.handle_dirpath_input(ui, idx, default_val);
                }
                PyType::List(default_val) => {
                    self.handle_list_input(ui, idx, default_val);
                }
                PyType::Bytes(default_val) => {
                    self.handle_bytes_input(ui, idx, default_val);
                }
                PyType::Dynamic | PyType::UserDefinedClass(_) => {
                    self.handle_dynamic_input(ui, idx);
                }
            }
        });
    }
    
    fn handle_int_input(&mut self, ui: &mut Ui, idx: usize, default_val: &Option<BigInt>) {
        if self.argument_inputs[idx].is_empty() {
            if let Some(val) = default_val {
                self.argument_inputs[idx] = val.to_string();
            }
        }
        ui.text_edit_singleline(&mut self.argument_inputs[idx]);
    }
    
    fn handle_str_input(&mut self, ui: &mut Ui, idx: usize, default_val: &Option<String>) {
        if self.argument_inputs[idx].is_empty() {
            if let Some(val) = default_val {
                self.argument_inputs[idx] = val.clone();
            }
        }
        ui.text_edit_singleline(&mut self.argument_inputs[idx]);
    }

    fn handle_bool_input(&mut self, ui: &mut Ui, idx: usize, default_val: &Option<bool>) {
        if self.argument_inputs[idx].is_empty() {
            if let Some(val) = default_val {
                self.argument_inputs[idx] = val.to_string();
            } else {
                self.argument_inputs[idx] = "false".into();
            }
        }
        let mut checked = self.argument_inputs[idx].parse().unwrap_or_default();
        if ui.checkbox(&mut checked, WidgetText::default()).changed() {
            self.argument_inputs[idx] = checked.to_string();
        }
    }
    
    fn handle_float_input(&mut self, ui: &mut Ui, idx: usize, default_val: &Option<f64>) {
        if self.argument_inputs[idx].is_empty() {
            if let Some(val) = default_val {
                self.argument_inputs[idx] = val.to_string();
            }
        }
        ui.text_edit_singleline(&mut self.argument_inputs[idx]);
    }
    
    fn handle_complex_number_input(&mut self, ui: &mut Ui, idx: usize, default_val: &Option<(f64, f64)>) {
        if self.argument_inputs[idx].is_empty() {
            if let Some((real, imag)) = default_val {
                self.argument_inputs[idx] = format!("{real},{imag}");
            }
        }
        ui.text_edit_singleline(&mut self.argument_inputs[idx]);
    }
    
    fn handle_filepath_input(&mut self, ui: &mut Ui, idx: usize, default_val: &Option<PathBuf>) {
        if self.argument_inputs[idx].is_empty() {
            if let Some(path) = default_val {
                self.argument_inputs[idx] = path.to_string_lossy().into_owned();
            }
        }
        if ui.button("Select file...").clicked() {
            if let Some(path) = FileDialog::new().pick_file() {
                self.argument_inputs[idx] = path.to_string_lossy().into_owned();
            }
        }
        ui.label(&self.argument_inputs[idx]);
    }
    
    fn handle_dirpath_input(&mut self, ui: &mut Ui, idx: usize, default_val: &Option<PathBuf>) {
        if self.argument_inputs[idx].is_empty() {
            if let Some(path) = default_val {
                self.argument_inputs[idx] = path.to_string_lossy().into_owned();
            }
        }
        if ui.button("Select directory...").clicked() {
            if let Some(path) = FileDialog::new().pick_folder() {
                self.argument_inputs[idx] = path.to_string_lossy().into_owned();
            }
        }
        ui.label(&self.argument_inputs[idx]);
    }
    
    fn handle_list_input(&mut self, ui: &mut Ui, idx: usize, default_val: &Option<Vec<PyType>>) {
        if self.argument_inputs[idx].is_empty() {
            if let Some(list) = default_val {
                self.argument_inputs[idx] = list
                    .iter()
                    .map(|x| format!("{:?}", x))
                    .collect::<Vec<_>>()
                    .join(",");
            }
        }
        ui.text_edit_singleline(&mut self.argument_inputs[idx]);
    }
    
    fn handle_bytes_input(&mut self, ui: &mut Ui, idx: usize, default_val: &Option<Vec<u8>>) {
        if self.argument_inputs[idx].is_empty() {
            if let Some(bytes) = default_val {
                self.argument_inputs[idx] = hex::encode(bytes);
            }
        }
        ui.text_edit_singleline(&mut self.argument_inputs[idx]);
    }

    fn handle_dynamic_input(&mut self, ui: &mut Ui, idx: usize) {
        ui.text_edit_singleline(&mut self.argument_inputs[idx]);
    }
}

impl eframe::App for PyFunctionExecutor {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.all_styles_mut(|style| {
            style.text_styles.insert(
                egui::TextStyle::Button,
                egui::FontId::new(16.0, eframe::epaint::FontFamily::Proportional),
            );
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let total_functions = self.functions
                .iter()
                .map(|(_, funcs)| funcs.len())
                .sum::<usize>();
            ui.heading(format!("Found {} functions", total_functions));

            ui.horizontal(|ui| {
                egui::ComboBox::from_label(WidgetText::default())
                    .selected_text(self.selected_function
                        .and_then(|(file_idx, func_idx)| {
                            self.functions.get(file_idx)
                                .and_then(|(_, funcs)| funcs.get(func_idx))
                                .map(|f| &f.name)
                        })
                        .unwrap_or(&"Select a function".into()))
                    .show_ui(ui, |ui| {
                        for (file_idx, (file_path, funcs)) in self.functions.iter().enumerate() {
                            for (func_idx, func) in funcs.iter().enumerate() {
                                let function_name = func.decorators
                                    .iter()
                                    .find(|f| f.name == "exec_task")
                                    .and_then(|dec| dec.args.iter().find(|da| da.key == Some("display_name".into())))
                                    .and_then(|da| da.value.as_str())
                                    .unwrap_or(&func.name); 
                                let label = format!("{} ({:?})", function_name, file_path);
                                if ui.selectable_label(
                                    self.selected_function == Some((file_idx, func_idx)),
                                    label,
                                ).clicked() {
                                    self.selected_function = Some((file_idx, func_idx));
                                    self.argument_inputs = vec![String::new(); func.arguments.len()];
                                    self.call_result = None;
                                    self.call_stdout = None;
                                }
                            }
                        }
                    });
                if ui.button("🔄").clicked() {
                    self.functions = load_py_functions(&self.module_path);
                }
            });

            if let Some((file_idx, func_idx)) = self.selected_function {
                let file_path = self.functions.get(file_idx)
                    .map(|(path, _)| path.clone());
                let func = self.functions.get(file_idx)
                    .and_then(|(_, funcs)| funcs.get(func_idx))
                    .cloned();

                if let (Some(file_path), Some(func)) = (file_path, func) {
                    ui.group(|ui| {
                        ui.heading("Arguments:");
                        for (idx, arg) in func.arguments.iter().enumerate() {
                            self.render_argument_input(ui, arg, idx);
                        }
                    });

                    if ui.button("Execute").clicked() {
                        self.execute_python_function(&func, &file_path); // FIXME
                    }

                    if let Some(result) = &self.call_result {
                        ui.group(|ui| {
                            ui.heading("Result:");
                            ui.label(result);
                        });
                    }

                    if let Some(stdout) = &self.call_stdout {
                        ui.group(|ui| {
                            ui.heading("Stdout:");
                            ui.label(stdout);
                        });
                    }
                }
            }
        });
    }
}

fn run_app(functions: Vec<(PathBuf, Vec<PyFuncRepr>)>, module_path: PathBuf) -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        ..Default::default()
    };

    eframe::run_native(
        "PyRunner",
        options,
        Box::new(|_cc| Ok(Box::new(PyFunctionExecutor::new(functions, module_path)))),
    )
}

fn init_tracing() {
    tracing_subscriber::Registry::default()
        .with(tracing_subscriber::fmt::layer())
        .with(
            EnvFilter::builder()
                .with_default_directive(LevelFilter::INFO.into())
                .from_env_lossy(),
        )
        .init();
}

fn load_py_functions(module_path: impl AsRef<Path>) -> Vec<(PathBuf, Vec<PyFuncRepr>)> {
    const DECORATOR_NAME: &str = "exec_task";
    py::process_py_module(module_path, Some(PyFuncFilter::new().with_decorator(DECORATOR_NAME)))
}

fn main() -> Result<(), eframe::Error> {
    init_tracing();
    let args = Args::parse();

    run_app(load_py_functions(&args.module_path), args.module_path)
}