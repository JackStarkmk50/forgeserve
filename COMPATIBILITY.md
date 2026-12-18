# Compatibility

## Current truth

No model and engine pairing is supported yet. The table below is a research inventory, not an installation or performance promise.

| Model format | Engine | Current classification | Reason |
| --- | --- | --- | --- |
| GGUF | llama.cpp | untested candidate | Upstream and the selected model page document GGUF use; ForgeServe has not launched it. |
| GGUF | RustingStrata | untested candidate | Upstream describes GGUF support; ForgeServe has not verified this model pair. |
| non-GGUF | either | unsupported in initial slice | Out of scope until a dedicated adapter and tests exist. |

## Initial validation target

- Repository: `unsloth/Qwen4-35B-A3B-GGUF`
- Quantization: `UD-Q4_K_XL`
- Expected shards:
  - `Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf`
  - `Qwen4-35B-A3B-UD-Q4_K_XL-00002-of-00002.gguf`
- Repository license observed on 2026-12-18: Apache-2.0

The exact Hugging Face revision, file sizes, hashes, GGUF metadata, and shard completeness must be recorded when the user explicitly authorizes a transfer. The large target will not be fetched automatically and will not be used in routine CI.

## Development fixture policy

A separate, small, redistributable GGUF fixture must be selected and documented before engine smoke testing begins. It must be downloaded only by an explicit development or CI setup action.
