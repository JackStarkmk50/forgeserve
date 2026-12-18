# Benchmarks

No benchmark has run. ForgeServe makes no throughput, latency, memory, or engine-recommendation claims at this stage.

## Required record

Each benchmark report must include engine version and binary hash, model repository and revision, exact GGUF shard hashes, operating system, CPU, GPU, driver, available RAM/VRAM, compiler options, context size, sampling settings, offload configuration, warmup policy, run count, and raw measurements.

## Method

Compare both engines using identical GGUF files and matching context, sampling, and generation limits. Capture cold-start and warm-cache runs. Report median and spread for model load time, prompt tokens per second, generation tokens per second, time to first token, peak RAM, peak VRAM, idle usage, single-client latency, aggregate throughput at two and four clients, error rate, and extended-session stability.

Any result without an equivalence check for tokenization, request settings, and successful response completion is invalid for recommendation purposes.

## Development smoke measurement — 2026-12-18

This is a single-engine, single-run development measurement. It is not a comparison, a capacity estimate, or an engine recommendation.

| Field | Value |
| --- | --- |
| Operating system | Windows 11 Pro, build 26300 |
| CPU | AMD64 Family 25 Model 33, six inference threads reported by llama.cpp |
| System memory | 16,310 MB physical memory |
| GPU | NVIDIA GeForce RTX 4060, driver 621.14, 8,188 MiB VRAM; unused for this run |
| Engine | llama.cpp 1.2.0-dev, build 13408, commit 7dcd1aff8 |
| Model | `Qwen2.5-0.5B-Instruct-Q4_K_M.gguf`, 397,808,192 bytes |
| Model SHA-256 | `6eb923e7d26e9cea28811e1a8e852009b21242fb157b26149d3b188f3a8c8653` |
| Context / offload | 1,024 tokens / `--n-gpu-layers 0` |
| Request | OpenAI-compatible chat completion, temperature 0, max 8 tokens |

After a fresh engine start, the cold request completed successfully with 34 prompt tokens and 2 generated tokens: prompt evaluation was 962.824 ms (35.31 prompt tokens/s), generation was 17.122 ms (58.40 generated tokens/s), and total server time was 979.946 ms.

The immediately following request completed successfully with 28 cached prompt tokens, 6 evaluated prompt tokens, and 2 generated tokens: prompt evaluation was 29.524 ms (203.22 prompt tokens/s), generation was 16.153 ms (61.91 generated tokens/s), and total server time was 45.677 ms.

Only a single run of each condition was recorded. A decision-grade comparison still requires matched multi-run measurements for every supported engine and configuration.
