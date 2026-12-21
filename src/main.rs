//! Óxido: un navegador web de escritorio sobre el motor Gosub.

// Los tipos genéricos de wgpu superan el límite de recursión por defecto del compilador.
#![recursion_limit = "256"]

mod address;
mod app;
mod cli;
mod downloads;
mod engine;
mod gpu;
mod keys;
mod load_error;
mod pages;
mod profile;
mod tab;

use std::process::ExitCode;

fn main() -> ExitCode {
    // Lo primero, antes de crear hilos o ventanas: el motor vuelve a ejecutar este binario para
    // sus procesos aislados (red, cookies, imágenes, render), y esa llamada no vuelve en ellos.
    gosub_engine::child_process::dispatch_with::<engine::AppConfig>();

    let args = match cli::parse(std::env::args().skip(1)) {
        Ok(cli::Command::Run(args)) => args,
        Ok(cli::Command::Help) => {
            println!("{}", cli::USAGE);
            return ExitCode::SUCCESS;
        }
        Ok(cli::Command::Version) => {
            println!("oxido {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("oxido: {e}\n\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };

    // `RUST_LOG=debug` enseña lo que hace el motor.
    let _ = simple_logger::SimpleLogger::new()
        .with_level(log::LevelFilter::Warn)
        .env()
        .init();

    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("oxido: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: cli::Args) -> anyhow::Result<()> {
    let profile = profile::Profile::open(args.profile)?;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Óxido")
            .with_app_id("oxido-browser")
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([420.0, 320.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "Óxido",
        options,
        Box::new(move |cc| Ok(Box::new(app::Browser::new(cc, profile, args.urls)?))),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
