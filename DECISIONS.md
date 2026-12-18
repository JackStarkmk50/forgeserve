# Decisions

## ADR-001: one Rust core, thin clients

**Decision:** Keep CLI, service, and Tauri command handlers thin and put shared behavior in `forgeserve-core`.

**Evidence:** The product needs equivalent model-management behavior in GUI and headless mode. A single core prevents divergent state handling and makes the CLI independently testable.

**Trade-off:** The core must remain free of UI-specific concepts. Desktop-only conveniences belong in the Tauri layer.

## ADR-002: llama.cpp is the initial engine integration

**Decision:** Start the real vertical slice with llama.cpp, then integrate RustingStrata through the same adapter contract.

**Evidence:** llama.cpp is MIT-licensed and its upstream project describes it as LLM inference in C/C++. The selected Unsloth GGUF page documents a llama.cpp serving route. RustingStrata advertises GGUF, CUDA/Vulkan, and OpenAI/Anthropic serving, but its published throughput comparisons are not independent local measurements.

**Trade-off:** RustingStrata remains selectable only after its exact version, model pairing, and command options are verified locally. ForgeServe will not make an automatic speed recommendation before benchmark evidence exists.

## ADR-003: sidecar engine processes, not embedded kernels

**Decision:** Treat inference engines as supervised external processes.

**Evidence:** Tauri supports bundled external sidecars, and upstream inference engines already own their optimized kernels, hardware backends, and model parsing.

**Trade-off:** Process lifecycle, version matching, and health checks become first-class product work. This is preferable to reimplementing inference internals.

## ADR-004: explicit transfer authorization

**Decision:** Model download and engine installation never begin during discovery, probing, or application startup.

**Evidence:** Model files are large, user storage locations differ, and interrupted transfers must be recoverable.

**Trade-off:** The user makes one deliberate confirmation before transfer. This protects storage and bandwidth and keeps the initial state predictable.

## ADR-005: RustingStrata model-family gating

**Decision:** Treat RustingStrata support as model-family-specific and reject unverified pairings before presenting them as runnable.

**Evidence:** The verified Windows `v1.8.6` binary advertises `serve --model`, `--addr`, `--api-key`, `--parallel`, and OpenAI-compatible endpoints. The local Qwen2.5 development fixture was rejected at load time with `unsupported architecture 'qwen2'`; RustingStrata's supported list does not include that architecture.

**Trade-off:** A separate Qwen3/Qwen4-compatible development fixture must be explicitly provisioned before a RustingStrata ForgeServe adapter can be marked supported. The 35B target remains an explicit large-model acceptance fixture.

## Research snapshot — 2026-12-18

| Component | Observed revision | Status |
| --- | --- | --- |
| llama.cpp | `28c8a81a98cf68ddd47af5d12aa1aacdd1ca6d34` | candidate |
| RustingStrata | 1.8.6 / `5590588` | Windows binary inspected; Qwen2 fixture rejected |
| mistral.rs | `3de766de0d2742f8362eef532d76f2be354bf9aa` | research-only alternative |
| Tauri | `tauri-v2.10.3` / `9b17a7aeae9a83222ffe829aa4e2d8a5ba6bed8c` | selected desktop shell |

The runtime OS, driver, compiler flags, engine binary hashes, and model revision have not yet been captured because no engine or model was installed in this milestone. They are mandatory benchmark-report fields before any performance claim.

Sources: [llama.cpp](https://github.com/ggml-org/llama.cpp), [RustingStrata](https://github.com/RustingStudio/RustingStrata), [Tauri sidecars](https://v2.tauri.app/develop/sidecar/), [Hugging Face download guide](https://huggingface.co/docs/huggingface_hub/en/guides/download).
