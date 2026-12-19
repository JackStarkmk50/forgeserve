# ForgeServe

ForgeServe is a local-first application for managing compatible open-weight models and serving them through an authenticated OpenAI-compatible API.

## Current capabilities

ForgeServe imports existing GGUF files, inspects user-selected inference engines, and hosts an authenticated local OpenAI-compatible gateway. It never downloads a model automatically. Inference engine installation is explicit and checksum-verified.

```text
cargo run -p forgeserve-cli -- doctor
cargo run -p forgeserve-cli -- status
cargo run -p forgeserve-cli -- engine list
cargo run -p forgeserve-cli -- engine releases llama.cpp
cargo run -p forgeserve-cli -- engine install llama.cpp <binary-url> <sha256> C:\\\\tools\\\\llama-server.exe
cargo run -p forgeserve-cli -- engine install-zip llama.cpp <archive-url> <sha256> <member-path> C:\\\\tools\\\\llama-server.exe
cargo run -p forgeserve-cli -- engine inspect C:\\tools\\llama-server.exe
cargo run -p forgeserve-cli -- key generate
cargo run -p forgeserve-cli -- serve --api-key <generated-key>
cargo run -p forgeserve-cli -- serve --api-key <gateway-key> --backend http://127.0.0.1:8080 --backend-api-key <engine-key>
cargo run -p forgeserve-cli -- serve --api-key <gateway-key> --engine llama.cpp --engine-binary C:\\tools\\llama-server.exe --model <registered-model-id>
cargo run -p forgeserve-cli -- model list
cargo run -p forgeserve-cli -- model list --json
cargo run -p forgeserve-cli -- model download <direct-file-url> C:\\Models\\model.gguf
cargo run -p forgeserve-cli -- model import C:\\models\\example.gguf
```

`forgeserve doctor` reports the current state and is safe to run without a network connection. `model import` validates and registers an existing GGUF file in the per-user registry without copying or downloading it. `model download` only runs when invoked with a direct file URL and destination; it saves partial data beside the destination and uses HTTP range requests to resume when the server supports them. Desktop direct and artifact transfers can pause, resume, or cancel while retaining their partial files for a later explicit retry. A completed destination is never overwritten.

`model remove <id>` removes a registration only. It never deletes or moves the GGUF files, so the file can be re-imported later.

`model verify <id>` rechecks every registered GGUF shard and its total byte count without modifying the registry or model files.

`model delete <id> --yes` is the deliberate destructive alternative: it removes every registered GGUF shard and its registration. The desktop app requires a confirmation dialog before the same action.

The desktop can remember one existing model-storage folder. Selecting it does not create, move, download, or delete files; users can explicitly apply it as a starting destination for a direct-model or selected-artifact transfer.

`model discover <repo>` accepts a Hugging Face `owner/name` identifier or repository URL and lists available GGUF files, sizes, and direct download URLs. It reads repository metadata only; a transfer still requires the separate explicit `model download` command or desktop confirmation.

For numbered GGUF shards, discovery groups the complete shard set and reports its aggregate size. `model download-artifact <repo> <artifact> <directory>` is an explicit action that downloads every file in that set, reuses complete matching shards on retry, and preserves partial files for resume.

`hardware` reports the detected CPU, memory, mounted-disk capacity, and NVIDIA GPU/VRAM/driver data when the local NVIDIA utility is available. It does not infer acceleration support from a detected GPU.

The desktop application can run the same local benchmark as the CLI against an explicitly selected, already registered model and checked engine. It uses one warm-up request followed by the chosen number of measured streaming requests, keeps the engine loopback-only, and does not download or publish anything. Reports include end-to-end response time and time to first response byte; if an engine does not stream a body, the latter remains unavailable. When an engine reports completion-token usage, ForgeServe also reports per-run and median output throughput; otherwise that metric remains unavailable. If a managed engine exits while its gateway remains open, the desktop reports the recorded exit status; if it remains alive but its listener is unreachable, it reports that separately. Both states require a deliberate stop and restart rather than automatic recovery.

Pull requests and updates to `master` verify Rust formatting, linting, tests, and the production desktop frontend on Windows and Linux. Version tags create draft desktop releases for Windows, Linux, and macOS (Apple Silicon and Intel); publishing remains a deliberate review step.

`engine releases <engine>` explicitly reads the latest public GitHub release metadata for a supported engine. It lists published artifact URLs and SHA-256 values when upstream provides them, but does not download, install, replace, or run an engine. Engine inspection runs only the selected executable's version and help commands. Engine installation runs only when the user supplies a supported engine, direct binary URL or ZIP archive URL, SHA-256, and new destination. ZIP installs also require the exact executable member path. ForgeServe verifies the archive before extraction, rejects unsafe member paths, checks required launch flags, and atomically installs without overwriting an existing executable. Automatic engine updates are not implemented.

`serve` listens on `127.0.0.1:9931` by default and requires an explicit API key. Non-loopback listeners require `--allow-lan true`; use them only on a trusted network. When an engine has its own key, `--backend-api-key` forwards it only to the configured backend; callers still use the gateway key. `--max-concurrent` and `--timeout-seconds` tune the default one-request admission limit and 120-second upstream timeout; both values must be positive. Generated keys are printed once and are not stored.

When desktop LAN access is enabled, it shows and can copy a best-effort endpoint for the default local IPv4 route. If a usable route cannot be identified, use the computer’s trusted-network IPv4 address with port `9931`; clients still need the session API key.

The CLI handles Ctrl+C through graceful gateway shutdown; managed engine processes remain owned for that lifetime and are released when the server returns.

`POST /v1/chat/completions` forwards ordinary JSON responses and, when the request includes `"stream": true`, forwards successful upstream Server-Sent Events without buffering the completion. The local gateway admits one chat request at a time by default and returns `429` when that limit is occupied, keeping small local engines responsive.

Use `--max-queued <count>` to allow a bounded number of excess requests to wait for an inference slot; the default is zero, which retains immediate `429` responses.

Authenticated callers can read `GET /v1/metrics` for the current active clients, active and queued requests, completed requests, and concurrency-rejected request counts. Active clients means distinct client IP addresses with an admitted chat request in progress; it is not a persistent-session count. The desktop shows the same in-memory counters while its local service is running; no request content, prompt data, or credentials are recorded.

Use managed mode only with a local, explicitly selected llama.cpp binary and a model already registered by ForgeServe. It starts the engine on loopback port `9932` by default with a private generated upstream key; no engine or model is downloaded. External-backend and managed-engine options are intentionally mutually exclusive.

`serve --api-key <key> --ollama-model <name>` is an explicit alternative for a model that is already installed and running through Ollama. ForgeServe keeps its own gateway key and forwards requests to Ollama's local OpenAI-compatible endpoint; it does not start, stop, modify, or download through Ollama. In the desktop app, scan local Ollama models and choose **Use through Ollama**, then start the selected service route.

The desktop app can inspect an installed inference engine, explicitly look up current upstream release metadata, prefill an artifact URL and published checksum, and download and SHA-256 verify a user-selected engine binary. Release lookup does not start a download or installation. It can show detected NVIDIA GPU capacity, import an existing GGUF file, and start or stop a loopback-only local endpoint. Before starting, its Run locally panel lets the user set a positive concurrent-request limit and upstream timeout; the defaults remain one request and 120 seconds. Its generated gateway key is shown only for the active desktop session, is not written to disk, and can be copied only through an explicit action.

Copyable curl, Python, and JavaScript client examples are in [CLIENTS.md](CLIENTS.md).

## Workspace

- `crates/forgeserve-core`: shared domain types for the CLI, service, and desktop app.
- `crates/forgeserve-cli`: headless command-line entry point.
- `crates/forgeserve-service`: authenticated HTTP routing shared by future service and desktop hosts.
- `desktop`: responsive Tauri application shell backed by local registry state.

See [PROGRESS.md](PROGRESS.md) for the verified milestone state and the next implementation slice.
