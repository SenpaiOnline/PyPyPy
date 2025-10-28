mod app;
mod args;
mod function_repo;
mod py;
mod runner;
mod ui;

use crate::args::Args;
use crate::py::filter::PyFuncFilter;

use crate::app::App;
use clap::Parser;
use rfd::FileDialog;
use std::env;
use std::process::exit;
use tracing::error;
use tracing_subscriber::EnvFilter;

fn main() -> Result<(), eframe::Error> {
    tracing_subscriber::fmt()
        .compact()
        .with_target(true)
        .with_thread_ids(true)
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let args = Args::parse();

    let module_path = args
        .module_path
        .or_else(|| {
            FileDialog::new()
                .set_directory(env::current_dir().ok()?)
                .pick_folder()
        })
        .unwrap_or_else(|| {
            error!("No Python module is provided");
            exit(-1);
        });

    let func_filter = PyFuncFilter::new().with_decorator("exec_task");

    eframe::run_native(
        "Py.Py.Py",
        eframe::NativeOptions::default(),
        Box::new(|_| Ok(Box::new(App::new(module_path, func_filter)))),
    )?;

    Ok(())
}
