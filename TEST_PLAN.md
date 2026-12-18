# Test plan

## Milestone 1 checks

- `cargo fmt --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- CLI help, doctor, status, engine list, and model list output checks

## Vertical-slice acceptance

The first engine milestone must prove a small-model import or explicitly authorized download, interrupted-transfer recovery, GGUF validation, process readiness, authenticated model listing, authenticated chat completion, streaming correctness, rejection without credentials, graceful stop, and crash detection.

The local-import foundation is covered by unit tests for complete numbered shards and missing-shard rejection. It does not prove model loadability or inference.

The llama.cpp adapter foundation is covered by launch-plan validation and API-key redaction tests. It does not prove compatibility with a real llama.cpp release until `engine inspect`, process readiness, and authenticated API tests run against an explicitly supplied binary and small GGUF fixture.

The gateway foundation is covered by in-process tests for public health, protected model listing, OpenAI response shape, and unavailable chat behavior. A network-bound listener and inference proxy remain required for end-to-end acceptance.

The gateway-only service lifecycle has a loopback smoke test for health (`200`), rejected unauthenticated model listing (`401`), and accepted authenticated model listing (`200`). It does not test a live inference engine.

## Release acceptance

Windows and Ubuntu packaging, clean installation, GUI launch, and headless CLI operation must be tested on their named platforms. A build on one platform is not evidence for another.
