use std::{
    net::{IpAddr, Ipv4Addr},
    path::PathBuf,
    time::{Duration, Instant},
};

use forgeserve_core::{
    LlamaCppAdapter, LlamaLaunchPlan, LlamaProcess, ModelRecord, ModelRegistry,
    RustingStrataAdapter, RustingStrataLaunchPlan, RustingStrataProcess, default_registry_path,
    detect_hardware,
};
use forgeserve_service::generate_api_key;
use serde::Serialize;

#[derive(Clone, Debug)]
pub struct BenchmarkOptions {
    pub engine: String,
    pub engine_binary: PathBuf,
    pub model_id: String,
    pub runs: usize,
    pub engine_port: u16,
}

#[derive(Serialize)]
pub struct BenchmarkSample {
    pub run: usize,
    pub elapsed_ms: f64,
    pub response_bytes: usize,
}

#[derive(Serialize)]
pub struct BenchmarkReport {
    pub engine: String,
    pub model_id: String,
    pub runs: Vec<BenchmarkSample>,
    pub median_elapsed_ms: f64,
    pub warmup_runs: usize,
    pub cpu: Option<String>,
    pub logical_cpus: usize,
    pub total_memory_bytes: u64,
    pub available_memory_bytes: u64,
}

enum ManagedEngine {
    LlamaCpp(LlamaProcess),
    RustingStrata(RustingStrataProcess),
}

impl ManagedEngine {
    fn address(&self) -> std::net::SocketAddr {
        match self {
            Self::LlamaCpp(process) => process.address(),
            Self::RustingStrata(process) => process.address(),
        }
    }
}

/// Runs a loopback benchmark for an explicitly registered model and selected engine.
///
/// # Errors
///
/// Returns an error when the model or engine cannot be used, the loopback engine does not
/// become ready, or a benchmark request fails.
pub fn run(options: &BenchmarkOptions) -> Result<BenchmarkReport, String> {
    if options.runs == 0 || options.engine_port == 0 {
        return Err("benchmark runs and engine port must be greater than zero".to_owned());
    }
    let registry =
        ModelRegistry::open(default_registry_path()).map_err(|error| error.to_string())?;
    let model = registry
        .models()
        .iter()
        .find(|model| model.id == options.model_id)
        .ok_or_else(|| "selected model is not registered".to_owned())?;
    let api_key = generate_api_key().map_err(|error| error.to_string())?;
    let engine = start_engine(options, model, IpAddr::V4(Ipv4Addr::LOCALHOST), &api_key)?;
    let _engine_address = engine.address();
    let endpoint = format!(
        "http://127.0.0.1:{}/v1/chat/completions",
        options.engine_port
    );
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|error| error.to_string())?;
    let outcome = (|| {
        request(&client, &endpoint, &api_key, &options.model_id)?;
        let mut samples = Vec::with_capacity(options.runs);
        for run in 1..=options.runs {
            let (elapsed_ms, response_bytes) =
                request(&client, &endpoint, &api_key, &options.model_id)?;
            samples.push(BenchmarkSample {
                run,
                elapsed_ms,
                response_bytes,
            });
        }
        let hardware = detect_hardware();
        Ok(BenchmarkReport {
            engine: options.engine.clone(),
            model_id: options.model_id.clone(),
            median_elapsed_ms: median_elapsed_ms(&samples),
            runs: samples,
            warmup_runs: 1,
            cpu: hardware.cpu_name,
            logical_cpus: hardware.logical_cpus,
            total_memory_bytes: hardware.total_memory_bytes,
            available_memory_bytes: hardware.available_memory_bytes,
        })
    })();
    drop(engine);
    outcome
}

fn start_engine(
    options: &BenchmarkOptions,
    model: &ModelRecord,
    host: IpAddr,
    api_key: &str,
) -> Result<ManagedEngine, String> {
    match options.engine.as_str() {
        "llama.cpp" => {
            let installation = LlamaCppAdapter::inspect(&options.engine_binary)
                .map_err(|error| error.to_string())?;
            let process = LlamaCppAdapter::start(&LlamaLaunchPlan {
                binary: installation.binary,
                model: model.primary_path.clone(),
                host,
                port: options.engine_port,
                api_key: api_key.to_owned(),
            })
            .map_err(|error| error.to_string())?;
            process
                .wait_until_ready(Duration::from_secs(60))
                .map_err(|error| error.to_string())?;
            Ok(ManagedEngine::LlamaCpp(process))
        }
        "rusting-strata" => {
            RustingStrataAdapter::inspect(&options.engine_binary)
                .map_err(|error| error.to_string())?;
            let process = RustingStrataAdapter::start(&RustingStrataLaunchPlan {
                binary: options.engine_binary.clone(),
                model: model.primary_path.clone(),
                host,
                port: options.engine_port,
                api_key: api_key.to_owned(),
            })
            .map_err(|error| error.to_string())?;
            process
                .wait_until_ready(Duration::from_secs(60))
                .map_err(|error| error.to_string())?;
            Ok(ManagedEngine::RustingStrata(process))
        }
        _ => Err("selected engine is not supported".to_owned()),
    }
}

fn request(
    client: &reqwest::blocking::Client,
    endpoint: &str,
    api_key: &str,
    model_id: &str,
) -> Result<(f64, usize), String> {
    let started = Instant::now();
    let response = client
        .post(endpoint)
        .bearer_auth(api_key)
        .json(&serde_json::json!({
            "model": model_id,
            "messages": [{"role": "user", "content": "Reply with exactly: benchmark complete"}],
            "temperature": 0,
            "max_tokens": 16,
        }))
        .send()
        .map_err(|error| error.to_string())?;
    let status = response.status();
    let body = response.bytes().map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "engine returned HTTP {status}: {}",
            String::from_utf8_lossy(&body)
        ));
    }
    Ok((started.elapsed().as_secs_f64() * 1_000.0, body.len()))
}

fn median_elapsed_ms(samples: &[BenchmarkSample]) -> f64 {
    let mut elapsed = samples
        .iter()
        .map(|sample| sample.elapsed_ms)
        .collect::<Vec<_>>();
    elapsed.sort_by(f64::total_cmp);
    let middle = elapsed.len() / 2;
    if elapsed.len().is_multiple_of(2) {
        f64::midpoint(elapsed[middle - 1], elapsed[middle])
    } else {
        elapsed[middle]
    }
}

#[cfg(test)]
mod tests {
    use super::{BenchmarkSample, median_elapsed_ms};

    #[test]
    fn calculates_even_sample_median() {
        assert_eq!(
            median_elapsed_ms(&[
                BenchmarkSample {
                    run: 1,
                    elapsed_ms: 4.0,
                    response_bytes: 1
                },
                BenchmarkSample {
                    run: 2,
                    elapsed_ms: 2.0,
                    response_bytes: 1
                },
            ]),
            3.0
        );
    }
}
