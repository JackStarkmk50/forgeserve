# Test plan

## Milestone 1 checks

- `cargo fmt --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- CLI help, doctor, status, engine list, and model list output checks

## Vertical-slice acceptance

The first engine milestone must prove a small-model import or explicitly authorized download, interrupted-transfer recovery, GGUF validation, process readiness, authenticated model listing, authenticated chat completion, streaming correctness, rejection without credentials, graceful stop, and crash detection.

The local-import foundation is covered by unit tests for complete numbered shards and missing-shard rejection. It does not prove model loadability or inference.

## Release acceptance

Windows and Ubuntu packaging, clean installation, GUI launch, and headless CLI operation must be tested on their named platforms. A build on one platform is not evidence for another.
