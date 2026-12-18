use std::process::ExitCode;

use forgeserve_core::{
    Compatibility, Engine, LlamaCapability, LlamaCppAdapter, ModelRegistry, StatusSnapshot,
    default_registry_path,
};

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.as_slice() {
        [] => {
            print_help();
            ExitCode::SUCCESS
        }
        [help] if matches!(help.as_str(), "help" | "--help" | "-h") => {
            print_help();
            ExitCode::SUCCESS
        }
        [command] if command == "doctor" => doctor(),
        [command] if command == "status" => status(),
        [group, command] if group == "engine" && command == "list" => engines(),
        [group, command, path] if group == "engine" && command == "inspect" => inspect_engine(path),
        [group, command] if group == "model" && command == "list" => models(),
        [group, command, path] if group == "model" && command == "import" => import_model(path),
        [command, ..] => {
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
    println!("  engine inspect <path>  Check a local llama.cpp server executable");
    println!("  model list   List locally registered models");
    println!("  model import <path>  Validate and register an existing GGUF file");
}

fn doctor() -> ExitCode {
    println!("ForgeServe doctor");
    println!("  core: available");
    println!("  model download: not implemented");
    println!("  inference engine: not installed");
    println!("  API gateway: not started");
    println!("  model downloads: disabled by design");
    ExitCode::SUCCESS
}

fn status() -> ExitCode {
    let mut snapshot = StatusSnapshot::default();
    if let Ok(registry) = ModelRegistry::open(default_registry_path()) {
        snapshot.installed_models = registry.models().len();
    }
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

fn inspect_engine(path: &str) -> ExitCode {
    match LlamaCppAdapter::inspect(path) {
        Ok(installation) => {
            println!("binary: {}", installation.binary.display());
            println!("version: {}", installation.version);
            println!(
                "launch flags: {}",
                if installation.capabilities.supports_launch() {
                    "available"
                } else {
                    "incomplete"
                }
            );
            for (label, capability) in [
                ("model", LlamaCapability::Model),
                ("host", LlamaCapability::Host),
                ("port", LlamaCapability::Port),
                ("api key", LlamaCapability::ApiKey),
            ] {
                println!(
                    "  {label}: {}",
                    installation.capabilities.supports(capability)
                );
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Engine inspection failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn models() -> ExitCode {
    match ModelRegistry::open(default_registry_path()) {
        Ok(registry) if registry.models().is_empty() => {
            println!("No locally registered models.");
            ExitCode::SUCCESS
        }
        Ok(registry) => {
            for model in registry.models() {
                println!(
                    "{}  {}  {} bytes",
                    model.id, model.display_name, model.bytes
                );
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Could not read local model registry: {error}");
            ExitCode::FAILURE
        }
    }
}

fn import_model(path: &str) -> ExitCode {
    let registry_path = default_registry_path();
    match ModelRegistry::open(registry_path).and_then(|mut registry| {
        let model = registry.import(path)?;
        Ok::<_, forgeserve_core::ModelError>((
            model.id.clone(),
            model.display_name.clone(),
            model.bytes,
        ))
    }) {
        Ok((id, name, bytes)) => {
            println!("Registered {name} ({bytes} bytes)");
            println!("id: {id}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Import failed: {error}");
            ExitCode::FAILURE
        }
    }
}
