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
