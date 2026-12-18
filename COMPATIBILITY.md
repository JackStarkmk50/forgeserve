# Compatibility

## Current truth

Classifications reflect recorded local evidence rather than engine or model publisher claims.

| Model format | Engine | Current classification | Reason |
| --- | --- | --- | --- |
| `Qwen2.5-0.5B-Instruct-Q4_K_M.gguf` | llama.cpp 1.2.0-dev build 13408 | supported development fixture | Authenticated non-streaming and streaming completions have been verified locally through ForgeServe. |
| `Qwen2.5-0.5B-Instruct-Q4_K_M.gguf` | RustingStrata 1.8.6 | unsupported | A local `serve` attempt rejected its `qwen2` architecture. RustingStrata listed supported families do not include Qwen2. |
| Qwen4-35B-A3B `UD-Q4_K_XL` | RustingStrata 1.8.6 | untested candidate | Upstream lists Qwen4-35B-A3B among supported models, but the required 35B GGUF shards have not been explicitly provisioned for local acceptance testing. |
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

The local `Qwen2.5-0.5B-Instruct-Q4_K_M.gguf` fixture is suitable for llama.cpp smoke coverage only. A small Qwen3/Qwen4-family GGUF is still required for RustingStrata development coverage and must be explicitly authorized before transfer.
