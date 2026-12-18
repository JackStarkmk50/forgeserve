use std::{net::SocketAddr, process::ExitCode};

use forgeserve_core::{
    Compatibility, Engine, LlamaCapability, LlamaCppAdapter, ModelRegistry, StatusSnapshot,
    default_registry_path,
};
use forgeserve_service::{GatewayConfig, generate_api_key, local_address, serve};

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
        [group, command] if group == "key" && command == "generate" => generate_key(),
        [command, options @ ..] if command == "serve" => serve_command(options),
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
    println!("  key generate  Generate an API key");
    println!(
        "  serve --api-key <key> [--listen <ip:port>] [--backend <url> --backend-api-key <key>]"
    );
    println!("  model list   List locally registered models");
    println!("  model import <path>  Validate and register an existing GGUF file");
}

fn doctor() -> ExitCode {
    let logical_cpus = std::thread::available_parallelism().map_or_else(
        |_| "unavailable".to_owned(),
        |count| count.get().to_string(),
    );
    println!("ForgeServe doctor");
    println!("  core: available");
    println!("  logical CPUs: {logical_cpus}");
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

fn generate_key() -> ExitCode {
    match generate_api_key() {
        Ok(key) => {
            println!("{key}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Could not generate API key: {error}");
            ExitCode::FAILURE
        }
    }
}

fn serve_command(options: &[String]) -> ExitCode {
    let mut api_key = None;
    let mut address = "127.0.0.1:9931";
    let mut backend = None;
    let mut backend_api_key = None;
    if !options.len().is_multiple_of(2) {
        return invalid_serve_options();
    }
    for pair in options.chunks(2) {
        match pair {
            [flag, value] if flag == "--api-key" => api_key = Some(value.as_str()),
            [flag, value] if flag == "--listen" => address = value,
            [flag, value] if flag == "--backend" => backend = Some(value.as_str()),
            [flag, value] if flag == "--backend-api-key" => backend_api_key = Some(value.as_str()),
            _ => return invalid_serve_options(),
        }
    }
    if api_key.is_none() || (backend.is_none() && backend_api_key.is_some()) {
        return invalid_serve_options();
    }
    start_gateway(
        address,
        api_key.expect("validated API key"),
        backend,
        backend_api_key,
    )
}

fn invalid_serve_options() -> ExitCode {
    eprintln!("Invalid serve options. Run `forgeserve help` for usage.");
    ExitCode::from(2)
}

fn start_gateway(
    address: &str,
    api_key: &str,
    backend: Option<&str>,
    backend_api_key: Option<&str>,
) -> ExitCode {
    let address = match local_address(address) {
        Ok(address) => address,
        Err(error) => {
            eprintln!("Could not start gateway: {error}");
            return ExitCode::FAILURE;
        }
    };
    let config = match GatewayConfig::new(api_key, 1_048_576)
        .and_then(|config| match backend {
            Some(url) => config.with_backend(url),
            None => Ok(config),
        })
        .and_then(|config| match backend_api_key {
            Some(key) => config.with_backend_api_key(key),
            None => Ok(config),
        }) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("Could not start gateway: {error}");
            return ExitCode::FAILURE;
        }
    };
    let models = match ModelRegistry::open(default_registry_path()) {
        Ok(registry) => registry.models().to_vec(),
        Err(error) => {
            eprintln!("Could not read local model registry: {error}");
            return ExitCode::FAILURE;
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_io()
        .enable_time()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("Could not create service runtime: {error}");
            return ExitCode::FAILURE;
        }
    };
    runtime.block_on(run_gateway(address, config, models))
}

async fn run_gateway(
    address: SocketAddr,
    config: GatewayConfig,
    models: Vec<forgeserve_core::ModelRecord>,
) -> ExitCode {
    let listener = match tokio::net::TcpListener::bind(address).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("Could not bind gateway at {address}: {error}");
            return ExitCode::FAILURE;
        }
    };
    println!("Gateway listening at http://{address}");
    match serve(listener, config, models).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Gateway stopped with an error: {error}");
            ExitCode::FAILURE
        }
    }
}
