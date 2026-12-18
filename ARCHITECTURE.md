# Architecture

## Intent

ForgeServe has one local application core, used by a headless CLI, a local service, and a Tauri desktop client. The desktop app is an operator interface, not a second model manager.

```text
Tauri desktop ─┐
               ├── application core ── model manager ── storage
Headless CLI ──┤          │
               │          ├── hardware manager
               │          ├── engine adapters ── child processes
               │          └── API gateway ── local clients
               └── persistent configuration and audit-safe diagnostics
```

## Boundaries

The application core owns state transitions, validation, configuration, model records, engine selection, and structured errors. The CLI and desktop client only invoke core use cases and render results.

The model manager will own repository metadata, explicit transfers, partial-file state, local imports, GGUF validation, storage accounting, and deletion. A completed model must be moved into place atomically only after shard and metadata validation.

Each engine adapter will expose detection, version inspection, compatibility assessment, launch configuration, process lifecycle, readiness, telemetry, graceful stop, and crash reporting. The first adapters are llama.cpp and RustingStrata. No adapter is considered supported until it has passed a recorded local integration test for the selected model revision.

The API gateway will own localhost-first binding, authentication, request limits, concurrency, cancellation, backpressure, health endpoints, and OpenAI-compatible translation. It will never execute client tools or local shell commands.

## User experience direction

The desktop screen is a calm operations console rather than an analytics dashboard. The default view answers four questions in order: is the server safe to use, which model is ready, where is the authenticated endpoint, and what is currently using capacity. The empty state leads with an explicit **Choose a model** action and plainly states that nothing downloads until confirmation.

The final Tauri UI will use the Astryx dashboard frame chosen during this milestone, adapted into a responsive application shell with a status strip, an endpoint copy action, model storage visibility, and progressive disclosure for engine tuning. Controls that cannot make a backend change will not be rendered as active controls.

## Security posture

The default listener is loopback only. LAN exposure, API credentials, and wider network binding require an explicit user action. API keys must be generated with a cryptographic source, stored in an OS-appropriate secret facility where available, redacted from diagnostics, and revocable. Request bodies, queue depth, timeouts, and per-client concurrency must be bounded before the server is exposed beyond localhost.

## First vertical slice

The next milestone implements one explicit local-model import path and a llama.cpp process adapter. The slice is complete only after a small GGUF fixture has been validated, loaded by an installed engine, and served through authenticated `GET /v1/models` and `POST /v1/chat/completions` tests. The 35B target is not a development or CI fixture.
