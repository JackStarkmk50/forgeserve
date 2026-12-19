# Progress

## Milestone 1 — architecture and offline foundation

**Status: complete (2026-12-18)**

Completed:

- Researched candidate inference engines, Tauri sidecar support, Hugging Face transfer semantics, and the initial model repository.
- Recorded observed upstream revisions and documented unverified areas.
- Defined a shared Rust workspace with an offline, headless CLI baseline.
- Added a user-focused desktop UX direction for the later Tauri implementation.
- Established localhost-first and explicit-download security decisions.

Verified:

- The workspace compiles and its unit tests pass when the commands in `TEST_PLAN.md` are run for this milestone.
- `forgeserve doctor`, `status`, `engine list`, and `model list` make no network requests and do not download models.

Not implemented or verified:

- Model discovery, transfer, resume, import, GGUF parsing, or deletion.
- Engine artifact installation, llama.cpp launch, RustingStrata launch, hardware detection, API serving, desktop application, benchmarks, packaging, and cross-platform release testing.

## Milestone 2 — local GGUF registration

**Status: complete (2026-12-18)**

Completed and verified:

- Added `forgeserve model import <path>` for an existing local GGUF file.
- Validates GGUF magic bytes and versions 2–3 before registration.
- Detects numbered shard sets and rejects incomplete sets.
- Persists registered-model metadata in a per-user JSON registry without copying model data.
- Lists registered models and includes their count in `forgeserve status`.

Not implemented or verified:

- GGUF key/value metadata parsing, cryptographic integrity checks, model deletion, configurable storage, Hugging Face discovery, and download/resume.

Next milestone:

Implement a llama.cpp process adapter with explicit binary selection, version detection, safe launch configuration, readiness checks, graceful stop, and structured errors. Mark support only after the authenticated API smoke test passes.

## Milestone 3 — llama.cpp adapter foundation

**Status: implementation complete; runtime validation pending local engine and fixture**

Completed and verified:

- Added an adapter that inspects a user-selected llama.cpp executable with `--version` and `--help`.
- Requires observed `--model`, `--host`, `--port`, and `--api-key` flags before it treats a binary as launch-capable.
- Limits the launch command to the registered model, host, port, and API key; API keys are redacted from debug output.
- Adds supervised child-process start, TCP readiness wait, exit inspection, and stop behavior.
- Adds `forgeserve engine inspect <path>` for explicit local inspection.

Unverified:

- This workstation has no `llama-server` executable on its `PATH`, so no actual engine version, model load, listener, API request, or shutdown has been validated.
- No engine binary or model was downloaded to remove that uncertainty.

Next milestone:

Build the local Axum API gateway and connect it to an installed, explicitly selected llama.cpp engine for authenticated readiness and chat-completion smoke tests.

## Milestone 4 — API gateway foundation

**Status: implementation complete; real-engine proxy pending**

Completed and verified:

- Added an Axum gateway with public `/health`, unavailable-until-engine-ready `/ready`, and bearer-protected `/v1` routes.
- Added an OpenAI-shaped `GET /v1/models` response from registered local models.
- Added bounded request-body handling and constant-time API-key comparison.
- Added `POST /v1/chat/completions`, which returns a structured `503` instead of inventing a completion when no engine is ready.

Unverified:

- No listener was bound and no actual llama.cpp backend request was proxied because no explicit local engine binary or test model exists on this workstation.

Next milestone:

Add service lifecycle commands that bind localhost by default, generate/store credentials, load registered models into the gateway, and proxy requests only after a real engine reports ready.

## Milestone 5 — local service lifecycle

**Status: complete for gateway-only lifecycle**

Completed and verified:

- Added `forgeserve key generate`, backed by operating-system randomness.
- Added `forgeserve serve --api-key <key> [--listen <ip:port>]`.
- Binds `127.0.0.1:9931` by default and rejects unspecified all-interface addresses.
- Performed a loopback listener smoke test: health returned `200`, unauthenticated model listing returned `401`, and authenticated model listing returned `200`.

Not implemented or verified:

- Persisting generated credentials through an OS secret facility, LAN allow-listing, graceful Ctrl+C shutdown orchestration, engine startup from the command line, and proxying to a live engine.

Next milestone:

Connect the selected llama.cpp child process to the gateway lifecycle, report real readiness, and proxy authenticated chat-completion requests without logging prompt or credential content.

## Milestone 7 — cross-platform verification pipeline

**Status: workflow added; hosted execution pending first remote run**

Completed:

- Added a GitHub Actions matrix for Windows and Ubuntu Rust formatting, lint, and test checks.

Unverified:

- The workflow has not run remotely because this repository has not been pushed by request.
- The workflow does not package the desktop application; that waits for the Tauri implementation.

## Real inference evidence — 2026-12-18

- Installed llama.cpp `b13408` through WinGet and used its Vulkan Windows binary.
- Downloaded the explicitly authorized Apache-2.0 `bartowski/Qwen2.5-0.5B-Instruct-GGUF` Q4_K_M development fixture (397,808,192 bytes).
- Registered the fixture through `forgeserve model import`.
- Loaded it with llama.cpp on `127.0.0.1:9931` using an API key and context size 1024.
- Verified an authenticated `POST /v1/chat/completions` response with the expected text, then stopped the engine process.

This is one Windows CPU smoke test, not a benchmark or a claim of support for the 35B target or RustingStrata.

## Milestone 8 — authenticated engine proxy

**Status: complete for the local llama.cpp smoke path**

Completed and verified:

- Added an optional, redacted backend API key to the gateway configuration.
- Added `serve --backend-api-key <key>`; it is rejected unless a backend URL is also supplied.
- Verified the full local chain with the registered development fixture: a client authenticated to ForgeServe on `127.0.0.1:9932`, ForgeServe authenticated to llama.cpp on `127.0.0.1:9931`, and the chat-completions endpoint returned `200` with the expected `routed` response.
- Stopped both local processes after the check.

This verifies credential separation and proxy behavior for one local llama.cpp version. It does not add automatic engine installation or model downloads.

## Milestone 9 — desktop overview

**Status: complete for the read-only desktop slice**

Completed and verified:

- Replaced the starter Tauri screen with a responsive ForgeServe overview built from the shared Astryx design system.
- Added a Tauri status command that reads the local model registry and drives the installed-model count in the application.
- Added a functional status refresh action and clear stopped-service messaging instead of a non-functional start control.
- Removed unused React and Vite starter assets.

Not implemented in this slice:

- Desktop model import, engine selection, and service controls. These require corresponding Tauri commands and lifecycle ownership before controls can be exposed.

## Milestone 10 — managed llama.cpp lifecycle

**Status: complete for the CLI llama.cpp path**

Completed and verified:

- Added managed `serve` mode for an explicitly selected llama.cpp executable and a registered model ID.
- The CLI validates the executable, creates a private upstream key, waits for loopback readiness, and retains the child process for the gateway lifetime.
- Added automatic child cleanup when the managed process leaves scope.
- Verified the managed gateway on `127.0.0.1:9933` with the development fixture and llama.cpp on `127.0.0.1:9932`; authenticated chat completion returned `200` with the expected `managed` response. The engine port no longer accepted connections after stopping the gateway.

This remains a one-model Windows smoke path. It does not provide concurrent process management, service restart, or automatic engine/model installation.

## Milestone 11 — desktop release pipeline

**Status: workflow added; hosted execution pending a tagged release**

Completed:

- Replaced the remaining desktop product metadata with ForgeServe values.
- Added a Windows and macOS Tauri packaging workflow for version tags.
- The workflow creates a draft release, leaving publication and review as an explicit human step.

Unverified:

- The workflow has not run on GitHub because no branch or tag has been pushed by request.

## Milestone 12 — desktop model inventory

**Status: complete for read-only model visibility**

Completed and verified:

- Extended the desktop status bridge with the registered model ID, display name, and byte count.
- Replaced the count-only desktop state with responsive model rows backed by the local registry.
- Kept the empty state explicit: models must be imported from existing local GGUF files.

## Milestone 13 — desktop local import

**Status: complete for typed-path import**

Completed and verified:

- Added a desktop GGUF-path form backed by the same registry validation and persistence as the CLI.
- Importing only registers the selected existing file; it does not copy, move, or download model data.
- Refreshes the desktop inventory after a successful import and surfaces registration errors in the application.

Deferred:

- Native file-picker integration. The typed path keeps the operation explicit while avoiding a new desktop dependency in this slice.

## Milestone 14 — desktop engine inspection

**Status: complete for llama.cpp inspection**

Completed and verified:

- Added a desktop llama.cpp server path check backed by the core engine adapter.
- Shows the reported version and whether the binary advertises all required launch flags.
- Inspection runs only `--version` and `--help`; it does not install, start, or modify the selected engine.

## Milestone 15 — desktop local service control

**Status: implementation complete; desktop interaction smoke pending**

Completed and verified:

- Added a graceful gateway shutdown primitive shared by desktop hosts.
- Added desktop-managed llama.cpp start and stop commands for a selected registered model and inspected executable.
- The desktop service uses loopback gateway port `9931` and private engine port `9932`, with separate generated gateway and engine credentials.
- The UI exposes active start/stop controls only after engine inspection, shows the endpoint state, and displays the generated gateway key only for that session.

Unverified:

- The desktop controls have passed build, lint, and test checks but have not yet been operated through a live Tauri window. The equivalent managed CLI route has a recorded real-engine smoke test.

## Milestone 16 — explicit resumable model transfer

**Status: complete for direct-file URL transfers**

Completed and verified:

- Added `forgeserve model download <url> <path>` as an explicit user action; no model transfer starts automatically.
- Stores incomplete data in a sibling `.partial` file and resumes with an HTTP `Range` request when available.
- Refuses to silently restart a partial transfer if the server ignores the range, and never overwrites a completed destination.
- Added local HTTP fixture tests for both new and resumed transfers.

Deferred:

- Hugging Face repository discovery, quantization browsing, shard manifest resolution, checksum metadata, pause/cancel UI, and desktop transfer controls.

## Milestone 17 — streaming chat proxy

**Status: complete for the llama.cpp streaming smoke path**

Completed and verified:

- Added pass-through handling for successful `stream: true` chat-completion requests.
- Verified authenticated Server-Sent Event chunks and the final `[DONE]` marker through ForgeServe to a local llama.cpp engine.
- Preserved JSON response and structured-error handling for non-streaming requests and upstream failures.

Unverified:

- Tool-call response semantics, cancellation propagation, queueing, and multi-client streaming behavior.

## RustingStrata compatibility evidence — 2026-12-18

- Installed the upstream Windows x86_64 RustingStrata 1.8.6 release after verifying its published SHA-256: `2ed49e441aeed999c271dca9965a2b1fbd9d42d1b5c5baf93f7d12d78ccf3b62`.
- Inspected its actual `serve` interface: explicit model path, loopback address, API key, streaming OpenAI-compatible endpoint, and parallel request options are available.
- Attempted the installed Qwen2.5 development fixture with explicit `--fast-cpu`, loopback address, API key, and no web UI.
- RustingStrata rejected the model as `unsupported architecture 'qwen2'` and exited. The pairing is recorded as unsupported rather than exposed as a working engine option.

Next requirement for this engine: explicitly provision a small Qwen3/Qwen4-family GGUF fixture, then implement and verify the ForgeServe adapter against the observed 1.8.6 flags.

## RustingStrata adapter foundation — 2026-12-18

- Added a managed-engine adapter that uses only `serve --model`, `--addr`, `--api-key`, and `--no-webui`; it never invokes the engine without a model path or requests a web UI.
- Added explicit CLI selection and inspection for `rusting-strata` alongside `llama.cpp`.
- Verified `engine inspect rusting-strata engines/rustingstrata.exe` against the installed 1.8.6 binary and passed workspace formatting, tests, and strict linting.

Unverified: a managed RustingStrata launch and gateway completion require a separately authorized Qwen3/Qwen4-compatible GGUF fixture. The installed Qwen2.5 fixture remains unsupported by this engine.

## Desktop engine selection — 2026-12-18

- Added explicit llama.cpp and RustingStrata selection to the desktop service setup.
- The desktop app now inspects the selected engine before enabling local service startup and passes that selection to the Tauri-managed process lifecycle.
- Verified workspace formatting, tests, strict linting, desktop production build, and Astryx source/build checks.

The RustingStrata desktop launch path remains pending a compatible model fixture; the existing Qwen2.5 development fixture is not offered as compatible.

## Explicit desktop model transfers — 2026-12-18

- Added a desktop action that downloads only the URL and destination path the user supplies, then imports the completed GGUF into the local registry.
- Transfers retain the existing resumable partial-file behavior and run outside the desktop command thread.
- No model discovery, recommendation, or automatic download was added.
- Verified workspace formatting, tests, strict linting, production build, and Astryx source/build checks.

## Artifact storage guard — 2026-12-18

- The desktop compares a selected artifact’s aggregate size against the latest measured free storage before enabling its download action.
- When capacity is insufficient, the action remains disabled and explains the constraint; the user can choose a smaller artifact or free storage first.
- Verified the production desktop build and Astryx source/build checks.

## CLI graceful shutdown — 2026-12-19

- Routed CLI serving through the shared graceful-shutdown primitive and enabled Tokio console-signal support.
- A live gateway-only listener started successfully on loopback and the workspace passed formatting, tests, and strict linting.
- The automated session transport could not inject an operating-system Ctrl+C event, so interactive console-signal behavior remains unverified rather than claimed.

## Explicit GGUF shard-set transfers — 2026-12-18

- Discovery now groups numbered GGUF shards into complete artifacts with aggregate size instead of presenting a shard as a standalone model.
- Added `forgeserve model download-artifact <repo> <artifact> <directory>` for an explicit user-confirmed transfer of every artifact file.
- A retry reuses completed shards only when their length matches repository metadata and keeps partial shards resumable.
- Verified the Qwen4 target metadata: `UD-Q4_K_XL` is a two-file artifact totaling 36,239,364,384 bytes. No model artifact was transferred during verification.

## Desktop GGUF artifact transfers — 2026-12-18

- The desktop repository browser now presents complete GGUF artifacts with their shard count and aggregate size.
- A user must select an artifact, choose its destination directory, and explicitly start the transfer; completion imports the validated artifact into the local registry.
- The desktop no longer presents a numbered shard as if it were a standalone model.
- Verified workspace formatting, tests, strict linting, production build, and Astryx source/build checks.

## Hardware capacity baseline — 2026-12-18

- Added a cross-platform hardware snapshot for CPU architecture and core count, total and available RAM, and mounted-disk available capacity.
- Added `forgeserve hardware` and verified it against this workstation.
- Hardware probes degrade to partial data instead of crashing when an OS facility is unavailable.
- GPU, VRAM, acceleration support, and runtime engine telemetry remain unimplemented and are not inferred from this baseline.

## Desktop capacity visibility — 2026-12-18

- Added measured available RAM, total RAM, and largest mounted free-storage capacity to the desktop dashboard.
- The dashboard reads the shared hardware snapshot on refresh and does not fabricate GPU, VRAM, or runtime engine metrics.
- Verified workspace formatting, tests, strict linting, production build, and Astryx source/build checks.

## Hugging Face GGUF discovery — 2026-12-18

- Added read-only discovery for a user-supplied public Hugging Face repository identifier or URL.
- `forgeserve model discover <repo>` lists GGUF paths, exact advertised sizes, and safely constructed direct download URLs without transferring model data.
- Verified the target `unsloth/Qwen4-35B-A3B-GGUF` metadata tree live and covered identifier normalization and GGUF filtering with unit tests.
- The user must still choose a file and explicitly start a transfer; no discovery action downloads a model.

## Desktop GGUF discovery — 2026-12-18

- Added a desktop Hugging Face repository field that lists discovered GGUF paths and advertised sizes.
- Selecting `Use for download` only fills the URL in the separate confirmation form; it does not begin a transfer.
- Verified workspace formatting, tests, strict linting, production build, and Astryx source/build checks.

## Gateway request safeguards — 2026-12-18

- Added a one-request default concurrency limit for chat completions, with validated configuration for higher limits and upstream timeouts.
- Holds the admission permit through a streamed completion so concurrent callers receive a structured `429` instead of overloading a local engine.
- `/ready` now returns `200` only when the gateway has a configured inference backend; an engine-less gateway remains unavailable.
- Added focused readiness and configuration tests, then verified formatting and strict workspace linting.

## Safe model deregistration — 2026-12-18

- Added `forgeserve model remove <id>` to remove a local registry entry.
- The command and shared registry implementation never delete, move, or alter the GGUF files.
- Added a regression test proving a removed registration leaves its source file intact, then verified formatting and strict workspace linting.

## Desktop model deregistration — 2026-12-18

- Added a `Remove registration` action to each desktop model row.
- The action is disabled while the local service runs, and the Tauri command also rejects removal during service operation.
- It removes only the registry record; the GGUF files remain on disk.
- Verified workspace formatting, tests, strict linting, production build, and Astryx source/build checks.

## Configurable gateway capacity — 2026-12-19

- Added `serve --max-concurrent <count>` and `--timeout-seconds <seconds>` for explicit local gateway tuning.
- Both options retain the existing safe defaults when omitted and reject zero values through the shared validated gateway configuration.

## Local client setup — 2026-12-19

- Added copyable curl, Python, and JavaScript examples for the authenticated local chat-completions endpoint.
- Examples use the registered model identifier and loopback-only gateway URL; they do not provision or download a model.

## Desktop gateway capacity — 2026-12-19

- Added desktop controls for the local service's concurrent-request limit and upstream timeout.
- The form defaults to one request and 120 seconds, and the Tauri command validates both values through the shared gateway configuration before the service starts.

## Verified RustingStrata service — 2026-12-19

- With explicit user approval, downloaded and registered Qwen3-0.6B-Q4_0.gguf from ggml-org/Qwen3-0.6B-GGUF (428,970,080 bytes) through ForgeServe's artifact transfer.
- RustingStrata 1.8.6 loaded the fixture through the managed adapter; ForgeServe returned authenticated 200 responses from /ready, /v1/models, and /v1/chat/completions.
- The observed completion returned 16 tokens at 3.8 tokens/second decode on this workstation. It is development evidence, not a release benchmark.

## Explicit verified engine installation — 2026-12-19

- Added forgeserve engine install <engine> <url> <sha256> <path> for a user-selected direct engine binary.
- Installation stages the download, verifies SHA-256, checks the engine's required launch interface, and atomically places a new executable without overwriting an existing one.
- No engine installation or update starts automatically; managed update discovery remains pending.

## Desktop engine installation — 2026-12-19

- Added a desktop action for a user-selected direct engine executable URL, SHA-256, and new destination path.

## Verified ZIP engine installation — 2026-12-19

- CLI and desktop accept an explicit ZIP URL, published SHA-256, exact executable member, and new destination.
- ForgeServe verifies the complete archive before extracting one safe relative member and validates the extracted engine before atomic installation.
- The app delegates to the shared staged, checksum-verified installer and immediately inspects a successful installation before marking it launch-ready.

## Explicit engine release discovery — 2026-12-19

- Added an on-demand CLI release lookup for llama.cpp and RustingStrata using their public GitHub release metadata.
- It shows a release page, artifact URL, size, and published SHA-256 when available, but it never downloads, installs, replaces, or executes an engine artifact.
- The desktop presents the same lookup in its engine setup panel and only pre-fills an artifact with a published SHA-256; installation remains a separate explicit action.

## Tool-call proxy coverage — 2026-12-19

- Added an end-to-end local backend test proving tool definitions reach the inference engine unchanged and tool-call responses return through the authenticated gateway intact.
- ForgeServe remains a proxy only: it does not execute client-requested tools locally.

## Repeatable local benchmark runner — 2026-12-19

- Added an explicit CLI benchmark command for a registered model and selected managed engine.
- It performs one warm-up plus configurable measured runs and emits JSON with per-run end-to-end latency, response size, median latency, and CPU/RAM metadata.
- The runner starts no downloads and does not make recommendation claims.

## Streaming benchmark timing — 2026-12-19

- Benchmark requests now explicitly stream and record total response time alongside time to first response byte.
- Completion-token throughput remains available only when the selected engine returns usage information in its stream; unavailable metrics are reported as such rather than estimated.
- Verified the path against the explicitly registered Qwen3-0.6B fixture and RustingStrata 1.8.6: one measured run produced a 1,509.7 ms first response byte, 3,943.3 ms total response, and 4.06 tokens/second. This is one local development observation only.

## Managed engine exit diagnostics — 2026-12-19

- The desktop now retains the supervised child handle and distinguishes an exited engine process from an engine that is still alive but has an unreachable listener.
- A degraded service presents the exit status or listener diagnostic and still requires a deliberate stop and restart; ForgeServe does not restart engines automatically.

## NVIDIA hardware capacity — 2026-12-19

- Added best-effort NVIDIA GPU, VRAM, and driver detection through the local nvidia-smi utility.
- Systems without the utility continue to return a complete CPU/RAM/storage snapshot with an empty GPU list.
- Acceleration compatibility remains an engine-specific runtime check rather than an inference from detected hardware.

## Desktop GPU capacity — 2026-12-19

- Added responsive dashboard visibility for each detected NVIDIA GPU, its VRAM, and reported driver version.
- The desktop remains explicit that GPU detection does not prove an engine's acceleration compatibility.

## Cooperative model transfer cancellation — 2026-12-19

- Added a shared cooperative cancellation control for explicit model and GGUF artifact transfers.
- Cancellation flushes and retains the partial file so a later explicit retry can resume instead of restarting.

## Desktop transfer cancellation — 2026-12-19

- Added a cancel action for active direct-model and selected-artifact transfers in the desktop application.
- The desktop tracks each explicit transfer independently, requests cooperative cancellation, and keeps partial data available for a later retry.

## Shared desktop benchmark runner — 2026-12-19

- Moved the benchmark lifecycle into a shared crate so desktop and CLI use identical engine startup, warm-up, measured request, shutdown, and report behavior.
- Added responsive desktop controls for measured runs and per-run results. Benchmarking remains an explicit local action and is disabled while the local service is running.

## Cross-platform desktop automation — 2026-12-19

- CI now verifies the production frontend build and Astryx component checks alongside Rust formatting, linting, and tests on Windows and Linux.
- Draft release automation now includes Windows, Linux, and native Apple Silicon and Intel macOS bundles. Hosted execution remains pending a pull request or version tag.

## Desktop API detail copying — 2026-12-19

- Added explicit copy actions for the running local API endpoint and session-only gateway key.
- Clipboard access is limited to user-initiated plain-text writes; the application does not read the clipboard or persist the generated key.

## Explicit LAN gateway access — 2026-12-19

- The gateway remains loopback-only by default; CLI non-loopback listeners and desktop all-interface binding now require a separate explicit LAN choice.
- LAN mode retains API-key authentication and is described as suitable only for trusted networks.

## Cooperative transfer pausing — 2026-12-19

- Added shared pause and resume controls that stop direct and artifact transfers at a completed response chunk without discarding partial data.
- Desktop transfers expose pause, resume, and cancel actions while a user-confirmed transfer is active.

## Explicit local model deletion — 2026-12-19

- Kept registration removal non-destructive and added a separate deletion path for every registered GGUF shard.
- File deletion stages shards beside their original paths before persisting the changed registry, so a missing or locked shard leaves the original registration intact.
- Desktop deletion requires an explicit destructive confirmation; CLI deletion requires `model delete <id> --yes`.

## Persistent model storage preference — 2026-12-19

- Added an atomic, per-user settings store for an existing model-storage directory without storing credentials or model data.
- The desktop validates and saves the chosen directory, allows it to be cleared, and offers it as an explicit destination for direct or artifact transfers.

## Gateway request admission metrics — 2026-12-19

- Added authenticated `GET /v1/metrics` counters for active, queued, completed, and concurrency-rejected chat requests.
- The desktop reads the same in-memory counters from its managed gateway; metrics contain no request content, credentials, or model data.
- Metrics now also show distinct active client IP addresses for admitted chat requests, which the desktop presents as active clients rather than a persistent connection count.

## Desktop LAN endpoint discovery — 2026-12-19

- LAN access now retains loopback as the default but shows a best-effort default-route IPv4 endpoint once a user explicitly enables all-interface binding.
- The displayed endpoint is copyable and remains protected by the session API key; unavailable route discovery never fabricates an address.

## Explicit model verification — 2026-12-19

- Added a shared verification path that rechecks every registered GGUF shard, its header, and aggregate byte count without modifying files or registrations.
- CLI and desktop expose the same explicit action and report clear missing, malformed, or changed-file errors.

## Bounded request queuing — 2026-12-19

- Added an optional bounded queue for excess inference requests; its default remains zero for immediate overload rejection.
- CLI and desktop expose the queue limit, and metrics now distinguish queued requests from active, completed, and rejected work.

## Managed engine health visibility — 2026-12-19

- The desktop checks its managed engine socket when reporting service state and marks an unreachable engine as degraded while retaining the gateway metrics and endpoint context.
- A degraded service must be stopped before it can be started again; ForgeServe does not automatically restart engines or download models.

## Benchmark output throughput — 2026-12-19

- Benchmarks now capture completion-token counts and output tokens per second when an engine includes OpenAI-style usage data in its response.
- Missing usage data remains explicitly unavailable rather than being inferred from response bytes or text.

## Local Ollama model discovery — 2026-12-19

- The desktop can explicitly scan the local Ollama catalog and identify entries that expose a direct GGUF source file.
- A selected source can be registered for ForgeServe's own local engines without copying, downloading, starting, or deleting the Ollama-managed file.
- Externally managed registrations remain removable from ForgeServe but cannot be deleted through ForgeServe.

## Per-model capacity assessment — 2026-12-19

- Registered models now show conservative minimum and recommended RAM estimates derived from their quantized file size, plus GPU-memory fit when a GPU is detected.
- The assessment distinguishes available-now memory, constrained capacity, and insufficient total capacity.
- It is deliberately not a speed prediction; measured latency and output throughput remain available only after an explicit local benchmark.

## Optional Ollama gateway route — 2026-12-19

- Added an explicit `--ollama-model <name>` gateway mode and a matching desktop service route for models already installed in local Ollama.
- The gateway exposes only the selected model and replaces the client-facing model identifier before forwarding to Ollama, while retaining ForgeServe API-key authentication.
- Verified an authenticated live request against the existing `gemma3:4b` installation; the request returned the expected `proxy ready` response.
- ForgeServe checks that the selected local Ollama model and listener are available, but never starts, stops, modifies, or downloads through Ollama.
