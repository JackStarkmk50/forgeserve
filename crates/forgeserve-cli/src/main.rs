use std::process::ExitCode;

use forgeserve_core::{Compatibility, Engine, StatusSnapshot};

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        None | Some("help" | "--help" | "-h") => {
            print_help();
            ExitCode::SUCCESS
        }
        Some("doctor") => doctor(),
        Some("status") => status(),
        Some("engine") if std::env::args().nth(2).as_deref() == Some("list") => engines(),
        Some("model") if std::env::args().nth(2).as_deref() == Some("list") => models(),
        Some(command) => {
            eprintln!("Unknown command: {command}\\n");
            print_help();
            ExitCode::from(2)
        }
    }
}

fn print_help() {
    println!("ForgeServe — local model hosting\n");
    println!("Usage: forgeserve <command>\n");
    println!("Commands:");
    println!("  doctor       Report the current offline development baseline");
    println!("  status       Show service and model state");
    println!("  engine list  List planned inference engine adapters");
    println!("  model list   List locally registered models");
}

fn doctor() -> ExitCode {
    println!("ForgeServe doctor");
    println!("  core: available");
    println!("  model transfer: not implemented");
    println!("  inference engine: not installed");
    println!("  API gateway: not started");
    println!("  model downloads: disabled by design");
    ExitCode::SUCCESS
}

fn status() -> ExitCode {
    let snapshot = StatusSnapshot::default();
    println!("server: {}", snapshot.server.label());
    println!("installed models: {}", snapshot.installed_models);
    println!("active requests: {}", snapshot.active_requests);
    ExitCode::SUCCESS
}

fn engines() -> ExitCode {
    for engine in Engine::all() {
        println!("{}: {}", engine.id(), Compatibility::Untested.label());
    }
    ExitCode::SUCCESS
}

fn models() -> ExitCode {
    println!("No locally registered models.");
    println!("Model acquisition is not part of this milestone.");
    ExitCode::SUCCESS
}
