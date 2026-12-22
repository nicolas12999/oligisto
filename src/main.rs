//! Oligisto: a desktop web browser on the Gosub engine.

// The generic types of wgpu go over the compiler's default recursion limit.
#![recursion_limit = "256"]

mod address;
mod app;
mod cli;
mod downloads;
mod engine;
mod gpu;
mod history;
mod keys;
mod load_error;
mod pages;
mod profile;
mod settings;
mod tab;
mod text;

use std::process::ExitCode;

/// What the browser calls itself.
const NAME: &str = "Oligisto";

const WINDOW_SIZE: [f32; 2] = [1200.0, 800.0];

fn main() -> ExitCode {
    // First of all, before any thread or window: the engine runs this binary again for its isolated
    // processes (network, cookies, storage, images), and this call does not return in them.
    gosub_engine::child_process::dispatch_with::<engine::AppConfig>();

    let args = match cli::parse(std::env::args().skip(1)) {
        Ok(cli::Command::Run(args)) => args,
        Ok(cli::Command::Help) => {
            println!("{}", cli::USAGE);
            return ExitCode::SUCCESS;
        }
        Ok(cli::Command::Version) => {
            println!("oligisto {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("oligisto: {e}\n\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };

    // `RUST_LOG=debug` shows what the engine does.
    let _ = simple_logger::SimpleLogger::new()
        .with_level(log::LevelFilter::Warn)
        .env()
        .init();

    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("oligisto: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: cli::Args) -> anyhow::Result<()> {
    let profile = profile::Profile::open(args.profile, args.incognito)?;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(NAME)
            .with_app_id("oligisto")
            .with_inner_size(WINDOW_SIZE)
            .with_min_inner_size([420.0, 320.0])
            .with_decorations(false)
            .with_transparent(true),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        NAME,
        options,
        Box::new(move |cc| Ok(Box::new(app::Browser::new(cc, profile, args.urls)?))),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
