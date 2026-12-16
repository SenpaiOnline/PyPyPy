mod app;
mod args;
mod blocking;
mod function_repo;
mod py;
mod runner;
mod ui;

use crate::app::App;
use crate::args::Args;
use clap::Parser;
use tracing_subscriber::EnvFilter;

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .compact()
        .with_target(true)
        .with_thread_ids(true)
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let args = Args::parse();
    let initial_path = args.module_path;

    iced::application(
        move || App::boot(initial_path.clone()),
        App::update,
        App::view,
    )
    .title(App::title)
    .theme(App::theme)
    .subscription(App::subscription)
    .window_size((1060.0, 720.0))
    .centered()
    .run()
}
