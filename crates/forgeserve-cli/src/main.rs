use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};

use forgeserve_core::{
    Compatibility, Engine, EngineDownloadKind, LlamaCapability, LlamaCppAdapter, LlamaLaunchPlan,
    LlamaProcess, ModelRecord, ModelRegistry, RustingStrataAdapter, RustingStrataLaunchPlan,
    RustingStrataProcess, StatusSnapshot, default_registry_path, detect_hardware,
    discover_huggingface_repository, discover_latest_engine_release, download_model,
    download_model_artifact, install_engine_binary, install_engine_from_zip,
};
use forgeserve_service::{GatewayConfig, gateway_address, generate_api_key, serve_until};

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
        [command] if command == "hardware" => hardware(),
        [command] if command == "status" => status(),
        [group, command] if group == "engine" && command == "list" => engines(),
        [group, command, engine] if group == "engine" && command == "releases" => {
            discover_engine_release(engine)
        }
        [group, command, engine, format]
            if group == "engine" && command == "releases" && format == "--json" =>
        {
            discover_engine_release_json(engine)
        }
        [group, command, engine, path] if group == "engine" && command == "inspect" => {
            inspect_named_engine(engine, path)
        }
        [group, command, path] if group == "engine" && command == "inspect" => inspect_engine(path),
        [group, command, engine, url, checksum, path]
            if group == "engine" && command == "install" =>
        {
            install_engine(engine, url, checksum, path)
        }
        [group, command, engine, url, checksum, member, path]
            if group == "engine" && command == "install-zip" =>
        {
            install_engine_zip(engine, url, checksum, member, path)
        }
        [group, command] if group == "key" && command == "generate" => generate_key(),
        [command, options @ ..] if command == "benchmark" => benchmark_command(options),
        [command, options @ ..] if command == "serve" => serve_command(options),
        [group, command] if group == "model" && command == "list" => models(),
        [group, command, format] if group == "model" && command == "list" && format == "--json" => {
            models_json()
        }
        [group, command, repository] if group == "model" && command == "discover" => {
            discover_model(repository)
        }
        [group, command, repository, artifact, path]
            if group == "model" && command == "download-artifact" =>
        {
            download_artifact(repository, artifact, path)
        }
        [group, command, path] if group == "model" && command == "import" => import_model(path),
        [group, command, id] if group == "model" && command == "remove" => remove_model(id),
        [group, command, id] if group == "model" && command == "verify" => verify_model(id),
        [group, command, id, confirmation]
            if group == "model" && command == "delete" && confirmation == "--yes" =>
        {
            delete_model_files(id)
        }
        [group, command, url, path] if group == "model" && command == "download" => {
            download(url, path)
        }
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
    println!("  hardware     Report CPU, RAM, and local storage capacity");
    println!("  status       Show service and model state");
    println!("  engine list  List planned inference engine adapters");
    println!(
        "  engine releases <engine> [--json]  List the latest upstream release without installing it"
    );
    println!("  engine inspect [engine] <path>  Check a local engine executable");
    println!(
        "  engine install <engine> <url> <sha256> <path>  Download and verify a selected engine binary"
    );
    println!(
        "  engine install-zip <engine> <url> <sha256> <member> <path>  Download, verify, and extract one selected engine binary"
    );
    println!("  key generate  Generate an API key");
    println!(
        "  serve --api-key <key> [--listen <ip:port>] [--allow-lan true] [--max-concurrent <count>] [--max-queued <count>] [--timeout-seconds <seconds>] [--backend <url> --backend-api-key <key>]"
    );
    println!(
        "  serve --api-key <key> --engine <llama.cpp|rusting-strata> --engine-binary <path> --model <id> [--engine-port <port>]"
    );
    println!(
        "  serve --api-key <key> --ollama-model <name>  Proxy one already-running local Ollama model"
    );
    println!(
        "  benchmark --engine <llama.cpp|rusting-strata> --engine-binary <path> --model <id> [--runs <count>] [--engine-port <port>]"
    );
    println!("  model list [--json]  List locally registered models");
    println!("  model discover <repo>  List GGUF files from a Hugging Face repository");
    println!("  model download <url> <path>  Download a selected file with HTTP range resume");
    println!(
        "  model download-artifact <repo> <artifact> <directory>  Download a selected GGUF shard set"
    );
    println!("  model import <path>  Validate and register an existing GGUF file");
    println!("  model remove <id>  Remove a model registration without deleting its files");
    println!("  model verify <id>  Recheck registered GGUF files and shards");
    println!("  model delete <id> --yes  Delete registered GGUF files and their registration");
}

fn doctor() -> ExitCode {
    let hardware = detect_hardware();
    println!("ForgeServe doctor");
    println!("  core: available");
    println!("  logical CPUs: {}", hardware.logical_cpus);
    println!("  model download: explicit URL only");
    println!("  inference engine: not installed");
    println!("  API gateway: not started");
    println!("  model downloads: disabled by design");
    ExitCode::SUCCESS
}

fn hardware() -> ExitCode {
    let hardware = detect_hardware();
    println!("architecture: {}", hardware.architecture);
    println!(
        "CPU: {}",
        hardware.cpu_name.as_deref().unwrap_or("unavailable")
    );
    println!("logical CPUs: {}", hardware.logical_cpus);
    println!(
        "physical CPUs: {}",
        hardware
            .physical_cpus
            .map_or_else(|| "unavailable".to_owned(), |count| count.to_string())
    );
    println!("total RAM: {} bytes", hardware.total_memory_bytes);
    println!("available RAM: {} bytes", hardware.available_memory_bytes);
    for disk in hardware.disks {
        println!(
            "storage: {}  {} free of {} bytes",
            disk.mount_point.display(),
            disk.available_bytes,
            disk.total_bytes
        );
    }
    for gpu in hardware.gpus {
        println!(
            "GPU: {}  {} bytes VRAM  driver {}",
            gpu.name,
            gpu.total_vram_bytes,
            gpu.driver_version.as_deref().unwrap_or("unavailable")
        );
    }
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

fn discover_engine_release(engine: &str) -> ExitCode {
    let Some(engine) = EngineDownloadKind::parse(engine) else {
        eprintln!("Unknown engine: {engine}");
        return ExitCode::from(2);
    };
    match discover_latest_engine_release(engine) {
        Ok(release) => {
            println!("release: {}", release.name);
            println!("tag: {}", release.tag);
            println!("page: {}", release.url);
            if let Some(published_at) = release.published_at {
                println!("published: {published_at}");
            }
            for asset in release.assets {
                println!("asset: {}  {} bytes", asset.name, asset.bytes);
                println!("  url: {}", asset.url);
                println!(
                    "  sha256: {}",
                    asset
                        .sha256
                        .as_deref()
                        .unwrap_or("not published by upstream")
                );
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Engine release lookup failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn discover_engine_release_json(engine: &str) -> ExitCode {
    let Some(engine) = EngineDownloadKind::parse(engine) else {
        eprintln!("Unknown engine: {engine}");
        return ExitCode::from(2);
    };
    match discover_latest_engine_release(engine) {
        Ok(release) => match serde_json::to_string(&release) {
            Ok(release) => {
                println!("{release}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("Could not serialize engine release: {error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("Engine release lookup failed: {error}");
            ExitCode::FAILURE
        }
    }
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

fn inspect_named_engine(engine: &str, path: &str) -> ExitCode {
    match engine {
        "llama.cpp" => inspect_engine(path),
        "rusting-strata" => match RustingStrataAdapter::inspect(path) {
            Ok(version) => {
                println!("binary: {path}");
                println!("version: {version}");
                println!("explicit serve flags: available");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("Engine inspection failed: {error}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("Unknown engine: {engine}");
            ExitCode::from(2)
        }
    }
}

fn install_engine(engine: &str, url: &str, checksum: &str, path: &str) -> ExitCode {
    let Some(engine) = EngineDownloadKind::parse(engine) else {
        eprintln!("Unknown engine: {engine}");
        return ExitCode::from(2);
    };
    match install_engine_binary(engine, url, checksum, path) {
        Ok(result) => {
            println!(
                "Installed verified engine ({} bytes) to {}",
                result.bytes,
                result.destination.display()
            );
            println!("SHA-256: {}", result.sha256);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Engine installation failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn install_engine_zip(
    engine: &str,
    url: &str,
    checksum: &str,
    member: &str,
    path: &str,
) -> ExitCode {
    let Some(engine) = EngineDownloadKind::parse(engine) else {
        eprintln!("Unknown engine: {engine}");
        return ExitCode::from(2);
    };
    match install_engine_from_zip(engine, url, checksum, member, path) {
        Ok(result) => {
            println!(
                "Installed {} bytes to {}",
                result.bytes,
                result.destination.display()
            );
            println!("sha256: {}", result.sha256);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Engine installation failed: {error}");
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

fn models_json() -> ExitCode {
    match ModelRegistry::open(default_registry_path()) {
        Ok(registry) => match serde_json::to_string(registry.models()) {
            Ok(models) => {
                println!("{models}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("Could not serialize local model registry: {error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("Could not read local model registry: {error}");
            ExitCode::FAILURE
        }
    }
}

fn discover_model(repository: &str) -> ExitCode {
    match discover_huggingface_repository(repository) {
        Ok(repository) if repository.gguf_files.is_empty() => {
            println!("No GGUF files found in {}.", repository.id);
            ExitCode::SUCCESS
        }
        Ok(repository) => {
            println!("{} ({})", repository.id, repository.revision);
            for artifact in repository.artifacts {
                println!(
                    "{}  {} files  {} bytes",
                    artifact.id,
                    artifact.files.len(),
                    artifact.bytes
                );
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Model discovery failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn download_artifact(repository: &str, artifact_id: &str, path: &str) -> ExitCode {
    let artifact = match discover_huggingface_repository(repository) {
        Ok(repository) => repository
            .artifacts
            .into_iter()
            .find(|artifact| artifact.id == artifact_id),
        Err(error) => {
            eprintln!("Model discovery failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let Some(artifact) = artifact else {
        eprintln!("Selected artifact was not found in the repository metadata.");
        return ExitCode::from(2);
    };
    match download_model_artifact(&artifact, path) {
        Ok(result) => {
            println!("Artifact saved to {}", result.destination.display());
            println!("downloaded files: {}", result.downloaded.len());
            println!("reused files: {}", result.skipped_existing.len());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Artifact download failed: {error}");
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

fn remove_model(id: &str) -> ExitCode {
    match ModelRegistry::open(default_registry_path()).and_then(|mut registry| registry.remove(id))
    {
        Ok(model) => {
            println!("Removed registration for {}", model.display_name);
            println!(
                "Model files were not deleted: {}",
                model.primary_path.display()
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Could not remove model registration: {error}");
            ExitCode::FAILURE
        }
    }
}

fn verify_model(id: &str) -> ExitCode {
    match ModelRegistry::open(default_registry_path()).and_then(|registry| registry.verify(id)) {
        Ok(model) => {
            println!("Verified {} ({} bytes)", model.display_name, model.bytes);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Could not verify model files: {error}");
            ExitCode::FAILURE
        }
    }
}

fn delete_model_files(id: &str) -> ExitCode {
    match ModelRegistry::open(default_registry_path())
        .and_then(|mut registry| registry.delete_files(id))
    {
        Ok(model) => {
            println!("Deleted model files for {}", model.display_name);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Could not delete model files: {error}");
            ExitCode::FAILURE
        }
    }
}

fn download(url: &str, path: &str) -> ExitCode {
    match download_model(url, path) {
        Ok(result) => {
            println!(
                "Downloaded {} bytes to {}",
                result.bytes,
                result.destination.display()
            );
            println!("resumed: {}", result.resumed);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Download failed: {error}");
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

fn benchmark_command(arguments: &[String]) -> ExitCode {
    let Some(options) = parse_benchmark_options(arguments) else {
        eprintln!("Invalid benchmark options. Run forgeserve help for usage.");
        return ExitCode::from(2);
    };
    match forgeserve_benchmark::run(&options) {
        Ok(report) => match serde_json::to_string(&report) {
            Ok(report) => {
                println!("{report}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("Could not serialize benchmark report: {error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("Benchmark failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn parse_benchmark_options(arguments: &[String]) -> Option<forgeserve_benchmark::BenchmarkOptions> {
    if !arguments.len().is_multiple_of(2) {
        return None;
    }
    let mut engine = None;
    let mut engine_binary = None;
    let mut model_id = None;
    let mut runs = Some(3);
    let mut engine_port = Some(9940);
    for pair in arguments.chunks(2) {
        match pair {
            [flag, value] if flag == "--engine" => engine = Some(value.clone()),
            [flag, value] if flag == "--engine-binary" => {
                engine_binary = Some(PathBuf::from(value));
            }
            [flag, value] if flag == "--model" => model_id = Some(value.clone()),
            [flag, value] if flag == "--runs" => runs = value.parse().ok(),
            [flag, value] if flag == "--engine-port" => engine_port = value.parse().ok(),
            _ => return None,
        }
    }
    let engine = engine?;
    let runs = runs?;
    let engine_port = engine_port?;
    if runs == 0 || engine_port == 0 || !matches!(engine.as_str(), "llama.cpp" | "rusting-strata") {
        return None;
    }
    Some(forgeserve_benchmark::BenchmarkOptions {
        engine,
        engine_binary: engine_binary?,
        model_id: model_id?,
        runs,
        engine_port,
    })
}

#[derive(Default)]
struct ServeOptions {
    api_key: Option<String>,
    address: Option<String>,
    backend: Option<String>,
    backend_api_key: Option<String>,
    ollama_model: Option<String>,
    engine: Option<String>,
    engine_binary: Option<PathBuf>,
    model_id: Option<String>,
    engine_port: Option<u16>,
    max_concurrent_requests: Option<usize>,
    max_queued_requests: Option<usize>,
    request_timeout_seconds: Option<u64>,
    allow_lan: bool,
}

fn serve_command(arguments: &[String]) -> ExitCode {
    let Some(options) = parse_serve_options(arguments) else {
        return invalid_serve_options();
    };
    start_gateway(&options)
}

fn parse_serve_options(arguments: &[String]) -> Option<ServeOptions> {
    if !arguments.len().is_multiple_of(2) {
        return None;
    }
    let mut options = ServeOptions::default();
    for pair in arguments.chunks(2) {
        match pair {
            [flag, value] if flag == "--api-key" => options.api_key = Some(value.clone()),
            [flag, value] if flag == "--listen" => options.address = Some(value.clone()),
            [flag, value] if flag == "--backend" => options.backend = Some(value.clone()),
            [flag, value] if flag == "--backend-api-key" => {
                options.backend_api_key = Some(value.clone());
            }
            [flag, value] if flag == "--ollama-model" => options.ollama_model = Some(value.clone()),
            [flag, value] if flag == "--engine" => options.engine = Some(value.clone()),
            [flag, value] if flag == "--engine-binary" => {
                options.engine_binary = Some(PathBuf::from(value));
            }
            [flag, value] if flag == "--model" => options.model_id = Some(value.clone()),
            [flag, value] if flag == "--engine-port" => options.engine_port = value.parse().ok(),
            [flag, value] if flag == "--max-concurrent" => {
                options.max_concurrent_requests = value.parse().ok();
            }
            [flag, value] if flag == "--max-queued" => {
                options.max_queued_requests = value.parse().ok();
            }
            [flag, value] if flag == "--timeout-seconds" => {
                options.request_timeout_seconds = value.parse().ok();
            }
            [flag, value] if flag == "--allow-lan" && value == "true" => options.allow_lan = true,
            _ => return None,
        }
    }
    let uses_external_backend = options.backend.is_some();
    let uses_ollama = options.ollama_model.is_some();
    let uses_managed_engine = options.engine.is_some()
        || options.engine_binary.is_some()
        || options.model_id.is_some()
        || options.engine_port.is_some();
    if options.api_key.is_none()
        || matches!(options.max_concurrent_requests, Some(0))
        || matches!(options.request_timeout_seconds, Some(0))
        || (options.backend_api_key.is_some() && !uses_external_backend)
        || (uses_external_backend && (uses_managed_engine || uses_ollama))
        || (uses_ollama && uses_managed_engine)
        || (uses_managed_engine
            && (!matches!(
                options.engine.as_deref(),
                Some("llama.cpp" | "rusting-strata")
            ) || options.engine_binary.is_none()
                || options.model_id.is_none()))
    {
        return None;
    }
    Some(options)
}

fn invalid_serve_options() -> ExitCode {
    eprintln!("Invalid serve options. Run `forgeserve help` for usage.");
    ExitCode::from(2)
}

fn start_gateway(options: &ServeOptions) -> ExitCode {
    let address = match gateway_address(
        options.address.as_deref().unwrap_or("127.0.0.1:9931"),
        options.allow_lan,
    ) {
        Ok(address) => address,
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
    let (config, engine) = match configure_gateway(options, &models) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("Could not start gateway: {error}");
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
    runtime.block_on(run_gateway(address, config, models, engine))
}

fn configure_gateway(
    options: &ServeOptions,
    models: &[ModelRecord],
) -> Result<(GatewayConfig, Option<ManagedEngine>), String> {
    let api_key = options.api_key.as_deref().expect("validated API key");
    let mut config = GatewayConfig::new(api_key, 1_048_576).map_err(|error| error.to_string())?;
    if let Some(limit) = options.max_concurrent_requests {
        config = config
            .with_max_concurrent_requests(limit)
            .map_err(|error| error.to_string())?;
    }
    if let Some(limit) = options.max_queued_requests {
        config = config.with_max_queued_requests(limit);
    }
    if let Some(seconds) = options.request_timeout_seconds {
        config = config
            .with_request_timeout(Duration::from_secs(seconds))
            .map_err(|error| error.to_string())?;
    }
    if let Some(backend) = &options.backend {
        let config = config
            .with_backend(backend)
            .and_then(|config| match &options.backend_api_key {
                Some(key) => config.with_backend_api_key(key),
                None => Ok(config),
            })
            .map_err(|error| error.to_string())?;
        return Ok((config, None));
    }
    if let Some(model) = &options.ollama_model {
        let config = config
            .with_backend("http://127.0.0.1:11434")
            .map(|config| {
                config
                    .with_backend_model(model)
                    .with_exposed_models(vec![model.clone()])
            })
            .map_err(|error| error.to_string())?;
        return Ok((config, None));
    }
    let Some(binary) = &options.engine_binary else {
        return Ok((config, None));
    };
    let model = models
        .iter()
        .find(|model| Some(&model.id) == options.model_id.as_ref())
        .ok_or_else(|| "selected model is not registered".to_owned())?;
    let engine_key = generate_api_key().map_err(|error| error.to_string())?;
    let port = options.engine_port.unwrap_or(9932);
    let host = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let engine = match options.engine.as_deref() {
        Some("llama.cpp") => {
            LlamaCppAdapter::inspect(binary).map_err(|error| error.to_string())?;
            let plan = LlamaLaunchPlan {
                binary: binary.clone(),
                model: model.primary_path.clone(),
                host,
                port,
                api_key: engine_key.clone(),
            };
            let process = LlamaCppAdapter::start(&plan).map_err(|error| error.to_string())?;
            process
                .wait_until_ready(Duration::from_secs(60))
                .map_err(|error| error.to_string())?;
            ManagedEngine::LlamaCpp(process)
        }
        Some("rusting-strata") => {
            RustingStrataAdapter::inspect(binary).map_err(|error| error.to_string())?;
            let plan = RustingStrataLaunchPlan {
                binary: binary.clone(),
                model: model.primary_path.clone(),
                host,
                port,
                api_key: engine_key.clone(),
            };
            let process = RustingStrataAdapter::start(&plan).map_err(|error| error.to_string())?;
            process
                .wait_until_ready(Duration::from_secs(60))
                .map_err(|error| error.to_string())?;
            ManagedEngine::RustingStrata(process)
        }
        _ => return Err("selected engine is not supported".to_owned()),
    };
    let config = config
        .with_backend(&format!("http://127.0.0.1:{port}"))
        .and_then(|config| config.with_backend_api_key(engine_key))
        .map_err(|error| error.to_string())?;
    Ok((config, Some(engine)))
}

async fn run_gateway(
    address: SocketAddr,
    config: GatewayConfig,
    models: Vec<forgeserve_core::ModelRecord>,
    engine: Option<ManagedEngine>,
) -> ExitCode {
    let listener = match tokio::net::TcpListener::bind(address).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("Could not bind gateway at {address}: {error}");
            return ExitCode::FAILURE;
        }
    };
    println!("Gateway listening at http://{address}");
    let _engine_address = engine.as_ref().map(|engine| match engine {
        ManagedEngine::LlamaCpp(process) => process.address(),
        ManagedEngine::RustingStrata(process) => process.address(),
    });
    println!("Press Ctrl+C to stop the gateway cleanly.");
    match serve_until(listener, config, models, async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Gateway stopped with an error: {error}");
            ExitCode::FAILURE
        }
    }
}

enum ManagedEngine {
    LlamaCpp(LlamaProcess),
    RustingStrata(RustingStrataProcess),
}

#[cfg(test)]
mod tests {
    use super::parse_serve_options;

    fn arguments(values: &[&str]) -> Vec<String> {
        values.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn accepts_complete_managed_llama_configuration() {
        let options = parse_serve_options(&arguments(&[
            "--api-key",
            "gateway-key",
            "--engine",
            "llama.cpp",
            "--engine-binary",
            "C:/tools/llama-server.exe",
            "--model",
            "local-example",
        ]));

        assert!(options.is_some());
    }

    #[test]
    fn accepts_complete_managed_rusting_strata_configuration() {
        let options = parse_serve_options(&arguments(&[
            "--api-key",
            "gateway-key",
            "--engine",
            "rusting-strata",
            "--engine-binary",
            "C:/tools/rustingstrata.exe",
            "--model",
            "local-example",
        ]));

        assert!(options.is_some());
    }

    #[test]
    fn accepts_an_explicit_ollama_model() {
        let options = parse_serve_options(&arguments(&[
            "--api-key",
            "gateway-key",
            "--ollama-model",
            "gemma3:4b",
        ]));

        assert!(options.is_some());
    }

    #[test]
    fn rejects_mixed_ollama_and_managed_engine_configuration() {
        let options = parse_serve_options(&arguments(&[
            "--api-key",
            "gateway-key",
            "--ollama-model",
            "gemma3:4b",
            "--engine",
            "llama.cpp",
            "--engine-binary",
            "C:/tools/llama-server.exe",
            "--model",
            "local-example",
        ]));

        assert!(options.is_none());
    }

    #[test]
    fn rejects_mixed_backend_and_managed_engine_configuration() {
        let options = parse_serve_options(&arguments(&[
            "--api-key",
            "gateway-key",
            "--backend",
            "http://127.0.0.1:8080",
            "--engine",
            "llama.cpp",
            "--engine-binary",
            "C:/tools/llama-server.exe",
            "--model",
            "local-example",
        ]));

        assert!(options.is_none());
    }

    #[test]
    fn accepts_gateway_capacity_overrides() {
        let options = parse_serve_options(&arguments(&[
            "--api-key",
            "gateway-key",
            "--max-concurrent",
            "2",
            "--timeout-seconds",
            "300",
        ]));

        assert!(options.is_some());
    }

    #[test]
    fn accepts_explicit_lan_access() {
        let options = parse_serve_options(&arguments(&[
            "--api-key",
            "gateway-key",
            "--listen",
            "0.0.0.0:9931",
            "--allow-lan",
            "true",
        ]));

        assert!(options.is_some_and(|options| options.allow_lan));
    }

    #[test]
    fn rejects_zero_gateway_capacity_overrides() {
        let options = parse_serve_options(&arguments(&[
            "--api-key",
            "gateway-key",
            "--max-concurrent",
            "0",
        ]));

        assert!(options.is_none());
    }

    #[test]
    fn accepts_complete_benchmark_configuration() {
        let options = super::parse_benchmark_options(&arguments(&[
            "--engine",
            "rusting-strata",
            "--engine-binary",
            "C:/tools/rustingstrata.exe",
            "--model",
            "local-example",
            "--runs",
            "2",
        ]));

        assert!(options.is_some());
    }

    #[test]
    fn rejects_zero_benchmark_runs() {
        let options = super::parse_benchmark_options(&arguments(&[
            "--engine",
            "llama.cpp",
            "--engine-binary",
            "C:/tools/llama-server.exe",
            "--model",
            "local-example",
            "--runs",
            "0",
        ]));

        assert!(options.is_none());
    }
}
