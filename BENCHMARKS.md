# Benchmarks

No benchmark has run. ForgeServe makes no throughput, latency, memory, or engine-recommendation claims at this stage.

## Required record

Each benchmark report must include engine version and binary hash, model repository and revision, exact GGUF shard hashes, operating system, CPU, GPU, driver, available RAM/VRAM, compiler options, context size, sampling settings, offload configuration, warmup policy, run count, and raw measurements.

## Method

Compare both engines using identical GGUF files and matching context, sampling, and generation limits. Capture cold-start and warm-cache runs. Report median and spread for model load time, prompt tokens per second, generation tokens per second, time to first token, peak RAM, peak VRAM, idle usage, single-client latency, aggregate throughput at two and four clients, error rate, and extended-session stability.

Any result without an equivalence check for tokenization, request settings, and successful response completion is invalid for recommendation purposes.
