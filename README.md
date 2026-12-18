# ForgeServe

ForgeServe is a local-first application for managing compatible open-weight models and serving them through an authenticated OpenAI-compatible API.

## Milestone 1

This repository currently contains the architecture foundation and an offline CLI baseline. It does not download models, install inference engines, launch a server, or claim compatibility that has not been tested.

```text
cargo run -p forgeserve-cli -- doctor
cargo run -p forgeserve-cli -- status
cargo run -p forgeserve-cli -- engine list
cargo run -p forgeserve-cli -- engine inspect C:\\tools\\llama-server.exe
cargo run -p forgeserve-cli -- key generate
cargo run -p forgeserve-cli -- serve --api-key <generated-key>
cargo run -p forgeserve-cli -- model list
cargo run -p forgeserve-cli -- model import C:\\models\\example.gguf
```

`forgeserve doctor` reports the current state and is safe to run without a network connection. `model import` validates and registers an existing GGUF file in the per-user registry without copying or downloading it. The planned model-download workflow will always require an explicit command or user action.

`engine inspect` runs only the selected executable's `--version` and `--help` commands. It does not install, start, or update an engine.

`serve` listens on `127.0.0.1:9931` by default and requires an explicit API key. It rejects all-interface binding; LAN exposure is not implemented yet. Generated keys are printed once and are not stored by this milestone.

## Workspace

- `crates/forgeserve-core`: shared domain types for the CLI, service, and desktop app.
- `crates/forgeserve-cli`: headless command-line entry point.
- `crates/forgeserve-service`: authenticated HTTP routing shared by future service and desktop hosts.

See [PROGRESS.md](PROGRESS.md) for the verified milestone state and the next implementation slice.
